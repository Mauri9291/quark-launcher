// Estado de la app (Svelte 5 runes): perfiles, juego en curso, descargas y registros.

import { i18n, plural, t } from "./i18n.svelte";
import { api, type Account, type AccountsView, type Settings, type AuthStep, type AuthStepName, type AppInfo, type ContentKind, type GameState, type Manifest, type Profile, type Progress } from "./api";
import { accentFromHex, applyAccent, BRAND } from "./accent";

export type View =
  | { name: "library" }
  | { name: "profile"; id: string }
  | { name: "player" }
  | { name: "settings"; section?: string }
  | { name: "explore"; profileId?: string; kind?: ContentKind };

interface Task {
  state: GameState["state"];
  stage?: string;
  progress?: Progress;
  /** Bytes por segundo de la descarga en curso (promedio suave), si se sabe. */
  speed?: number;
  /** Última muestra para calcular `speed`: [ms, bytes]. */
  sample?: [number, number];
  error?: string;
  startedMs?: number;
}

class Store {
  info = $state<AppInfo | null>(null);
  profiles = $state<Profile[]>([]);
  tasks = $state<Record<string, Task>>({});
  logs = $state<Record<string, string[]>>({});
  view = $state<View>({ name: "library" });
  /** Esta versión tiene key de CurseForge (si no, solo Modrinth). */
  curseforge = $state(false);
  manifest = $state<Manifest | null>(null);
  manifestError = $state<string | null>(null);
  /** Aviso flotante (.h-banner) */
  banner = $state<{ kind: "warn" | "danger"; text: string; action?: { label: string; run: () => void | Promise<void> } } | null>(null);
  newProfileOpen = $state(false);
  accounts = $state<AccountsView>({ active: null, accounts: [] });
  settings = $state<Settings | null>(null);
  /** Pestaña con la que se abre la vista de un perfil (por ejemplo, el registro tras un error). */
  profileTab = $state<"worlds" | "content" | "logs" | "settings">("worlds");
  /** Sube con cada pedido de pestaña: la vista del perfil cambia aunque ya esté abierta. */
  profileTabSeq = $state(0);
  /** Animaciones reducidas: por el ajuste de Quark o por el de Windows. */
  get reduceMotion(): boolean {
    return !!this.settings?.reduceMotion || (typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches);
  }
  /** La cuenta activa (la que juega). */
  get account(): Account | null {
    return this.accounts.accounts.find((a) => a.id === this.accounts.active) ?? null;
  }
  /** Login en curso: luces de cada paso. null = cerrado. */
  login = $state<{ steps: Partial<Record<AuthStepName, AuthStep["state"]>>; error: string | null; busy: boolean } | null>(null);
  /** Perfil elegido en la biblioteca (null = el último jugado). */
  selectedId = $state<string | null>(null);
  /** Perfil cuyo color tiñe la app ahora (hover de la grilla). */
  hoverId = $state<string | null>(null);
  /** Sube al terminar una instalación: los íconos que fallaron (todavía no había ningún
   *  client.jar del que sacar texturas) se vuelven a intentar. */
  iconEpoch = $state(0);

  get current(): Profile | null {
    if (this.view.name === "profile") {
      const id = this.view.id;
      return this.profiles.find((p) => p.id === id) ?? null;
    }
    return this.selected;
  }

  get selected(): Profile | null {
    return this.profiles.find((p) => p.id === this.selectedId) ?? this.profiles[0] ?? null;
  }

  get playingId(): string | null {
    for (const [id, t] of Object.entries(this.tasks)) if (t.state === "running") return id;
    return null;
  }

  task(id: string): Task {
    return this.tasks[id] ?? { state: "stopped" };
  }

  async init() {
    api.curseforgeAvailable().then((v) => (this.curseforge = v), () => {});
    this.info = await api.appInfo();
    await this.refresh();
    // Perfiles de modpack de antes: completar el número de versión del pack (para su etiqueta).
    api.packsBackfill().then((n) => { if (n) this.refresh(); }, () => {});
    this.accounts = await api.accountsGet();
    this.settings = await api.settingsGet();
    i18n.lang = this.settings.language ?? "es";
    // Primera vez (sin cuentas): arranca en "Tu personaje", que ofrece iniciar sesión.
    if (!this.accounts.accounts.length) this.view = { name: "player" };
    for (const r of await api.runningProfiles()) this.tasks[r.id] = { state: "running", startedMs: r.startedMs };

    // Volver a Quark: releer los perfiles por si cambiaron afuera (carpeta borrada a mano, etc.).
    if (typeof window !== "undefined") window.addEventListener("focus", () => this.refresh());
    api.on<GameState>("game-state", (s) => {
      const prev = this.tasks[s.id];
      this.tasks[s.id] = {
        state: s.state,
        startedMs: s.startedMs,
        error: s.error,
        progress: s.state === "installing" ? prev?.progress : undefined,
        stage: s.state === "installing" ? prev?.stage : undefined,
      };
      if (s.error) this.banner = { kind: "danger", text: s.error };
      if (s.state === "stopped" || s.state === "running") this.refresh();
    });
    api.on<{ id: string; stage: string; progress: Progress }>("install-progress", (e) => {
      const t = this.tasks[e.id] ?? { state: "installing" };
      const bytesStage = e.stage === "download" || e.stage === "pack" || e.stage === "import";
      // Velocidad: promedio suave entre avisos (llegan cada ~150 ms); se reinicia al cambiar de etapa.
      let { speed, sample } = t.stage === e.stage ? t : { speed: undefined, sample: undefined };
      if (bytesStage) {
        const now = performance.now();
        const bytes = e.progress.bytes_done;
        if (sample && now - sample[0] >= 400) {
          const inst = Math.max(0, ((bytes - sample[1]) * 1000) / (now - sample[0]));
          speed = speed === undefined ? inst : speed * 0.7 + inst * 0.3;
          sample = [now, bytes];
        } else if (!sample) sample = [now, bytes];
      }
      this.tasks[e.id] = { ...t, stage: e.stage, speed, sample, progress: bytesStage || e.stage === "loader" || e.stage.startsWith("v") ? e.progress : t.progress };
      if (e.stage === "done") this.iconEpoch++;
    });
    // El juego se cerró con error y el ajuste lo pide: abrir su registro.
    api.on<string>("open-log", (id) => this.open(id, "logs"));
    // Las cuentas cambiaron en el backend (renovación al lanzar o en Tu personaje: id nuevo, skin…).
    api.on<AccountsView>("accounts-changed", (v) => {
      this.accounts = v;
      if (!v.accounts.length && this.view.name !== "settings") this.view = { name: "player" };
    });
    api.on<AuthStep>("auth-step", (s) => {
      if (this.login) this.login.steps[s.step] = s.state;
    });
    api.on<{ id: string; line: string }>("game-log", (e) => {
      const l = this.logs[e.id] ?? [];
      l.push(e.line);
      if (l.length > 4000) l.splice(0, l.length - 4000);
      this.logs[e.id] = l;
    });
  }

  async refresh() {
    this.profiles = await api.listProfiles();
  }

  async loadManifest() {
    if (this.manifest) return;
    try {
      this.manifestError = null;
      this.manifest = await api.listVersions();
    } catch (e) {
      this.manifestError = String(e);
    }
  }

  async loadLogs(id: string) {
    this.logs[id] = await api.getLogs(id);
  }

  /** `world`: carpeta de saves/ para entrar directo a ese mundo (Quick Play, 1.20+).
   *  `server`: dirección de un servidor para entrar directo. */
  async play(id: string, world?: string, server?: string) {
    this.banner = null;
    this.logs[id] = [];
    try {
      await api.launchProfile(id, world, server);
    } catch (e) {
      this.banner = { kind: "warn", text: String(e) };
    }
  }

  async install(id: string) {
    this.banner = null;
    try {
      await api.installProfile(id);
    } catch {
      /* el error llega por game-state */
    }
  }

  async stop(id: string) {
    try {
      await api.stopProfile(id);
    } catch (e) {
      this.banner = { kind: "warn", text: String(e) };
    }
  }

  async startLogin() {
    this.login = { steps: {}, error: null, busy: true };
    try {
      this.accounts = await api.accountLogin();
      if (this.login) this.login.busy = false;
    } catch (e) {
      if (this.login) {
        this.login.busy = false;
        this.login.error = String(e);
      }
    }
  }

  async cancelLogin() {
    if (this.login?.busy) await api.accountCancel();
    this.login = null;
  }

  async refreshAccount(id = this.accounts.active) {
    if (!id) return;
    try {
      this.accounts = await api.accountRefresh(id);
    } catch (e) {
      this.banner = { kind: "warn", text: String(e) };
    }
  }

  async switchAccount(id: string) {
    try {
      this.accounts = await api.accountSwitch(id);
    } catch (e) {
      this.banner = { kind: "warn", text: String(e) };
    }
  }

  async logout(id = this.accounts.active) {
    if (!id) return;
    try {
      this.accounts = await api.accountLogout(id);
      // Sin cuentas: de vuelta al lugar para iniciar sesión (la cabeza del riel, marcada).
      if (!this.accounts.accounts.length) this.view = { name: "player" };
    } catch (e) {
      this.banner = { kind: "danger", text: String(e) };
    }
  }

  open(id: string, tab: "worlds" | "content" | "logs" | "settings" = "worlds") {
    this.profileTab = tab;
    this.profileTabSeq++;
    this.view = { name: "profile", id };
  }

  async saveSettings(patch: Partial<Settings>) {
    try {
      this.settings = await api.settingsSet(patch);
      i18n.lang = this.settings.language ?? "es";
    } catch (e) {
      this.banner = { kind: "warn", text: String(e) };
      throw e;
    }
  }
}

export const store = new Store();

// Solo en desarrollo: si este archivo cambia, recargar la ventana entera. Con la recarga en
// caliente quedaban dos stores: los eventos del backend (juego abierto/cerrado, progreso) iban al
// viejo y la pantalla dibujaba el nuevo, que no se actualizaba más (la barra lateral, por ejemplo).
if (import.meta.hot) import.meta.hot.accept(() => location.reload());

/** Mismo tono para el acento que para el logo del perfil. */
export function hueHex(h: number, s = 72, l = 58): string {
  s /= 100;
  l /= 100;
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return "#" + [f(0), f(8), f(4)].map((x) => Math.round(x * 255).toString(16).padStart(2, "0")).join("");
}

/** Regla 8: el acento sigue al perfil activo; sin perfil, el de la marca. */
export function tintFor(p: Profile | null) {
  // Un color fijo elegido en Ajustes → Apariencia manda sobre el del perfil.
  const fixed = store.settings?.accentHue;
  applyAccent(accentFromHex(fixed != null ? hueHex(fixed) : p ? hueHex(p.hue) : BRAND.quark));
}

export function ago(ms: number | null): string {
  if (!ms) return t("Nunca jugado", "Never played");
  const s = (Date.now() - ms) / 1000;
  if (s < 90) return t("Jugaste recién", "Played just now");
  if (s < 3600) return t(`Jugaste hace ${Math.round(s / 60)} min`, `Played ${Math.round(s / 60)} min ago`);
  if (s < 86400) {
    const h = Math.round(s / 3600);
    return t(`Jugaste hace ${h} ${plural(h, ["hora", "horas"], ["hour", "hours"])}`, `Played ${h} ${plural(h, ["hora", "horas"], ["hour", "hours"])} ago`);
  }
  const d = Math.round(s / 86400);
  return t(`Jugaste hace ${d} ${plural(d, ["día", "días"], ["day", "days"])}`, `Played ${d} ${plural(d, ["día", "días"], ["day", "days"])} ago`);
}

export function playedLabel(secs: number): string {
  if (secs < 60) return "0 H";
  if (secs < 3600) return `${Math.round(secs / 60)} MIN`;
  return `${Math.round(secs / 3600)} H`;
}

export function mb(bytes: number): string {
  return (bytes / 1048576).toFixed(bytes > 1e9 ? 0 : 1);
}

export function clock(startMs: number, now: number): string {
  const s = Math.max(0, Math.floor((now - startMs) / 1000));
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(Math.floor(s / 3600))}:${p(Math.floor((s % 3600) / 60))}:${p(s % 60)}`;
}

export const LOADER_NAMES: Record<string, string> = { vanilla: "Vanilla", fabric: "Fabric", neoforge: "NeoForge", forge: "Forge", quilt: "Quilt" };

export function loaderLabel(p: Profile): string {
  return LOADER_NAMES[p.loader] ?? p.loader;
}

/** 68.200.000 → "68,2 M" */
export function compact(n: number): string {
  if (n >= 1e6) return `${(n / 1e6).toFixed(1).replace(".", ",").replace(",0", "")} M`;
  if (n >= 1e3) return `${Math.round(n / 1e3)} K`;
  return String(n);
}
