// Puente con el backend de Rust. Sin Tauri (npm run dev en un navegador) usa devmock.

export interface Profile {
  id: string;
  name: string;
  mcVersion: string;
  loader: string;
  loaderVersion: string | null;
  hue: number;
  /** `mc:<textura>`, `custom:<n>` o null (inicial). */
  icon: string | null;
  /** Modpack del que salió el perfil. */
  pack?: { source: string; projectId: string | null; versionId: string | null } | null;
  ramMb: number;
  /** Usa la memoria de los ajustes generales. */
  memGlobal?: boolean;
  /** Usa el Java de los ajustes generales (distribución, arranque y argumentos). */
  javaGlobal?: boolean;
  /** Arranque de Java: basic · balanced (por defecto) · optimized. */
  javaPreset?: JavaPreset;
  /** Argumentos de Java propios, en una línea. */
  javaArgs?: string;
  /** De dónde sale Java: mojang (por defecto) · temurin · zulu · graalvm · path. */
  javaSource?: JavaSource;
  /** Versión grande elegida; null = la que pide Minecraft. */
  javaMajor?: number | null;
  /** java.exe propio (javaSource = "path"). */
  javaPath?: string | null;
  createdAt: number;
  lastPlayed: number | null;
  playedSecs: number;
  installed: boolean;
}

export type JavaPreset = "basic" | "balanced" | "optimized";

/** Ajustes generales de Quark (`settings.json`). */
export interface Settings {
  ramMb: number;
  javaSource: JavaSource;
  javaPreset: JavaPreset;
  javaArgs: string;
  onLaunch: "stay" | "minimize" | "close";
  openLogOnCrash: boolean;
  /** Color fijo de la app; null = el del perfil elegido. */
  accentHue: number | null;
  reduceMotion: boolean;
  language: "es" | "en" | null;
}

export interface StorageUsage {
  instances: number;
  libraries: number;
  assets: number;
  runtimes: number;
  caches: number;
}
export type JavaSource = "mojang" | "temurin" | "zulu" | "graalvm" | "path";

export interface JavaFound {
  path: string;
  version: string;
  major: number;
  vendor: string;
}

export interface JavaOptions {
  /** Versión grande que pide esta versión de Minecraft. */
  required: number;
  sources: { source: JavaSource; label: string; majors: { major: number; downloaded: string | null }[] }[];
  detected: JavaFound[];
}

export interface PackHit {
  projectId: string;
  slug: string;
  title: string;
  author: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  loaders: string[];
  mcVersions: string[];
  supported: boolean;
}

export interface PackPage {
  hits: PackHit[];
  total: number;
  offset: number;
}

export interface PackVersion {
  id: string;
  name: string;
  number: string;
  date: string;
  mcVersions: string[];
  loaders: string[];
  stable: boolean;
}

export interface GalleryImage {
  url: string;
  rawUrl: string;
  title: string | null;
}

export interface PackDetail {
  projectId: string;
  slug: string;
  title: string;
  author: string;
  updated: string;
  downloads: number;
  iconUrl: string | null;
  categories: string[];
  bodyHtml: string;
  gallery: GalleryImage[];
  versions: PackVersion[];
}

export interface PackSummary {
  name: string;
  minecraft: string;
  loader: string;
  loaderVersion: string | null;
  supported: boolean;
  mods: string[];
  files: number;
  downloadBytes: number;
  ramMb: number;
}

export type PackSource = { kind: "modrinth"; projectId: string; versionId: string } | { kind: "file"; token: string };

export interface Session {
  start: number;
  secs: number;
}

export interface ProfileStats {
  worlds: number;
  mods: number;
  resourcePacks: number;
  shaderPacks: number;
  screenshots: number;
  diskBytes: number;
  sessions: Session[];
}

export interface VersionEntry {
  id: string;
  kind: "release" | "snapshot" | "old_beta" | "old_alpha" | string;
  release_time: string;
}

export interface Manifest {
  latest_release: string;
  latest_snapshot: string;
  versions: VersionEntry[];
}

export interface Progress {
  bytes_done: number;
  bytes_total: number;
  files_done: number;
  files_total: number;
}

export interface InstallEvent {
  id: string;
  stage: "meta" | "download" | "loader" | "extract" | "done";
  progress: Progress;
}

export type GameStateName = "installing" | "launching" | "running" | "stopped";

export interface GameState {
  id: string;
  state: GameStateName;
  code?: number;
  error?: string;
  startedMs?: number;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  devOffline: boolean;
}

export type AccountStatus = "ready" | "pending_mojang" | "no_game";

export interface Account {
  /** UUID de Minecraft, o XUID si todavía no tiene juego. */
  id: string;
  gamertag: string;
  xuid: string;
  status: AccountStatus;
  mcUuid: string | null;
  mcName: string | null;
  skinUrl: string | null;
  updatedAt: number;
}

export interface AccountsView {
  active: string | null;
  accounts: Account[];
}

export type AuthStepName = "browser" | "microsoft" | "xbox" | "minecraft" | "profile";
export interface AuthStep {
  step: AuthStepName;
  state: "active" | "done" | "error" | "waiting";
}

export type ContentKind = "mod" | "resourcepack" | "shader";

export interface Hit {
  projectId: string;
  slug: string;
  title: string;
  author: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  categories: string[];
  kind: string;
}

export interface SearchPage {
  hits: Hit[];
  total: number;
  offset: number;
}

export interface ContentItem {
  projectId: string;
  versionId: string;
  title: string;
  versionNumber: string;
  kind: ContentKind;
  file: string;
  iconUrl: string | null;
  enabled: boolean;
  dependency: boolean;
  author: string | null;
  published: string | null;
}

export interface VersionOpt {
  id: string;
  versionNumber: string;
  channel: "release" | "beta" | "alpha" | string;
  date: string;
  gameVersions: string[];
  compatible: boolean;
}

export interface ContentUpdate {
  projectId: string;
  versionId: string;
  versionNumber: string;
  channel: string;
  /** Se salteó una más nueva porque chocaba con otro mod. */
  skipped: string | null;
  /** Ninguna más nueva anda con los demás mods: no se ofrece. */
  blocked: string | null;
}

export interface UpdateCheck {
  checkedAt: number;
  updates: ContentUpdate[];
  /** Salió de lo guardado (no se consultó Modrinth). */
  cached: boolean;
}

export interface SetResult {
  added: string[];
  warning: string | null;
}

export interface Shot {
  name: string;
  /** ms desde 1970 */
  taken: number;
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Unlisten = () => void;

async function backend() {
  if (inTauri) {
    const core = await import("@tauri-apps/api/core");
    const event = await import("@tauri-apps/api/event");
    return {
      invoke: core.invoke as <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>,
      listen: async <T>(name: string, cb: (p: T) => void): Promise<Unlisten> =>
        event.listen<T>(name, (e) => cb(e.payload)),
    };
  }
  if (!import.meta.env.DEV) throw new Error("Quark necesita correr dentro de la app");
  const mock = await import("./devmock");
  return { invoke: mock.invoke, listen: mock.listen };
}

const b = backend();

export const api = {
  appInfo: async () => (await b).invoke<AppInfo>("app_info"),
  listVersions: async () => (await b).invoke<Manifest>("list_versions"),
  /** Versiones de Minecraft que tiene el cargador; null = todas. */
  loaderMcVersions: async (loader: string) => (await b).invoke<string[] | null>("loader_mc_versions", { loader }),
  listProfiles: async () => (await b).invoke<Profile[]>("list_profiles"),
  createProfile: async (name: string, mcVersion: string, loader: string) =>
    (await b).invoke<Profile>("create_profile", { name, mcVersion, loader }),
  updateProfile: async (
    id: string,
    patch: { name?: string; ramMb?: number; hue?: number; javaPreset?: JavaPreset; javaArgs?: string; javaSource?: JavaSource; javaMajor?: number; javaPath?: string; memGlobal?: boolean; javaGlobal?: boolean },
  ) =>
    (await b).invoke<Profile>("update_profile", { id, ...patch }),
  settingsGet: async () => (await b).invoke<Settings>("settings_get"),
  settingsSet: async (patch: Partial<Settings>) => (await b).invoke<Settings>("settings_set", { patch }),
  storageUsage: async () => (await b).invoke<StorageUsage>("storage_usage"),
  storageClearCache: async () => (await b).invoke<number>("storage_clear_cache"),
  openDataDir: async () => (await b).invoke<void>("open_data_dir"),
  listMcIcons: async () => (await b).invoke<string[]>("list_mc_icons"),
  setProfileIcon: async (id: string, icon: string | null) => (await b).invoke<Profile>("set_profile_icon", { id, icon }),
  uploadProfileIcon: async (id: string, data: string) => (await b).invoke<Profile>("upload_profile_icon", { id, data }),
  deleteProfile: async (id: string) => (await b).invoke<void>("delete_profile", { id }),
  installProfile: async (id: string) => (await b).invoke<void>("install_profile", { id }),
  launchProfile: async (id: string) => (await b).invoke<void>("launch_profile", { id }),
  stopProfile: async (id: string) => (await b).invoke<void>("stop_profile", { id }),
  getLogs: async (id: string) => (await b).invoke<string[]>("get_logs", { id }),
  runningProfiles: async () => (await b).invoke<GameState[]>("running_profiles"),
  openGameDir: async (id: string) => (await b).invoke<void>("open_game_dir", { id }),
  accountsGet: async () => (await b).invoke<AccountsView>("accounts_get"),
  accountLogin: async () => (await b).invoke<AccountsView>("account_login"),
  accountCancel: async () => (await b).invoke<void>("account_cancel"),
  accountSwitch: async (id: string) => (await b).invoke<AccountsView>("account_switch", { id }),
  accountRefresh: async (id: string) => (await b).invoke<AccountsView>("account_refresh", { id }),
  accountLogout: async (id: string) => (await b).invoke<AccountsView>("account_logout", { id }),
  modrinthSearch: async (profileId: string, query: string, kind: ContentKind, offset = 0) =>
    (await b).invoke<SearchPage>("modrinth_search", { profileId, query, kind, offset }),
  modrinthInstall: async (profileId: string, projectId: string) =>
    (await b).invoke<string[]>("modrinth_install", { profileId, projectId }),
  contentList: async (profileId: string) => (await b).invoke<ContentItem[]>("content_list", { profileId }),
  contentRemove: async (profileId: string, projectId: string) =>
    (await b).invoke<void>("content_remove", { profileId, projectId }),
  contentToggle: async (profileId: string, projectId: string, enabled: boolean) =>
    (await b).invoke<void>("content_toggle", { profileId, projectId, enabled }),
  contentVersions: async (profileId: string, projectId: string, all = false) =>
    (await b).invoke<VersionOpt[]>("content_versions", { profileId, projectId, all }),
  /** `strict`: si choca con lo instalado ahora, no se aplica y tira el motivo (actualizaciones).
   *  Sin `strict` (elegir a mano) se aplica igual y vuelve `warning`. */
  contentSetVersion: async (profileId: string, projectId: string, versionId: string, strict = false) =>
    (await b).invoke<SetResult>("content_set_version", { profileId, projectId, versionId, strict }),
  contentEnrich: async (profileId: string) => (await b).invoke<ContentItem[]>("content_enrich", { profileId }),
  /** Con caché en disco (6 h); `force` consulta Modrinth igual. */
  contentCheckUpdates: async (profileId: string, force = false) =>
    (await b).invoke<UpdateCheck>("content_check_updates", { profileId, force }),
  javaOptions: async (profileId: string) => (await b).invoke<JavaOptions>("java_options", { profileId }),
  openModrinth: async (projectId: string) => (await b).invoke<void>("open_modrinth", { projectId }),
  profileStats: async (profileId: string) => (await b).invoke<ProfileStats>("profile_stats", { profileId }),
  modpackSearch: async (query: string, offset = 0) => (await b).invoke<PackPage>("modpack_search", { query, offset }),
  modpackDetail: async (projectId: string) => (await b).invoke<PackDetail>("modpack_detail", { projectId }),
  modpackSummary: async (versionId: string) => (await b).invoke<PackSummary>("modpack_summary", { versionId }),
  modpackFileSummary: async (data: string) => (await b).invoke<{ token: string; summary: PackSummary }>("modpack_file_summary", { data }),
  modpackInstall: async (source: PackSource) => (await b).invoke<Profile>("modpack_install", { source }),
  openUrl: async (url: string) => (await b).invoke<void>("open_url", { url }),
  listScreenshots: async (profileId: string) => (await b).invoke<Shot[]>("list_screenshots", { profileId }),
  openScreenshotsDir: async (profileId: string) => (await b).invoke<void>("open_screenshots_dir", { profileId }),
  on: async <T>(name: "install-progress" | "game-state" | "game-log" | "auth-step" | "open-log", cb: (p: T) => void) =>
    (await b).listen<T>(name, cb),
};

/** Iris (Modrinth): sin él, los shaders quedan instalados pero el juego no los usa. */
export const IRIS_ID = "YL57xq9U";

/** "ok" si Iris está activo, "off" si está instalado pero desactivado, "missing" si no está.
 *  Solo ve lo instalado desde Quark (un jar copiado a mano en `mods/` no figura). */
export function irisState(items: Pick<ContentItem, "projectId" | "enabled">[]): "ok" | "off" | "missing" {
  const it = items.find((i) => i.projectId === IRIS_ID);
  return !it ? "missing" : it.enabled ? "ok" : "off";
}

export async function windowControl(action: "minimize" | "maximize" | "close") {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  if (action === "minimize") await w.minimize();
  else if (action === "maximize") await w.toggleMaximize();
  else await w.close();
}

/** Imagen del icono del perfil (null = inicial del nombre). Ver icons.rs. */
export function iconUrl(p: Pick<Profile, "id" | "icon">): string | null {
  if (!p.icon) return null;
  if (p.icon.startsWith("mc:")) return mcIconUrl(p.icon.slice(3));
  if (p.icon.startsWith("custom:")) {
    if (!inTauri) return customMock.get(p.id) ?? null;
    return `http://quark.localhost/icon/${encodeURIComponent(p.id)}?v=${p.icon.slice(7)}`;
  }
  return null;
}

export function mcIconUrl(name: string): string {
  if (!inTauri) return mockIcon(name);
  return `http://quark.localhost/mcicon/${encodeURIComponent(name)}`;
}

/** Ícono de un mod instalado: guardado en disco por Quark (se ve sin conexión). Si todavía no
 *  está, el backend lo baja de `src` (CDN de Modrinth) la primera vez. */
export function modIconUrl(projectId: string, src: string): string {
  if (!inTauri) return src;
  return `http://quark.localhost/modicon/${encodeURIComponent(projectId)}?src=${encodeURIComponent(src)}`;
}

/** Solo para npm run dev: imágenes propias subidas en el navegador. */
export const customMock = new Map<string, string>();

/** Solo para npm run dev: un "ítem" de 8×8 píxeles generado desde el nombre. */
function mockIcon(name: string): string {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const hue = h % 360;
  let rects = "";
  for (let y = 0; y < 8; y++)
    for (let x = 0; x < 4; x++) {
      h = (h * 1103515245 + 12345) >>> 0;
      if ((h >> 16) % 3 === 0) continue;
      const l = 35 + ((h >> 8) % 40);
      const f = `hsl(${hue} 70% ${l}%)`;
      rects += `<rect x="${x}" y="${y}" width="1" height="1" fill="${f}"/><rect x="${7 - x}" y="${y}" width="1" height="1" fill="${f}"/>`;
    }
  return "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8" shape-rendering="crispEdges">${rects}</svg>`);
}

/** URL de una captura: miniatura o la original. En Windows el protocolo propio `quark://`
 *  de Tauri se sirve como http://quark.localhost (ver serve_screenshot en lib.rs). */
export function shotUrl(kind: "thumb" | "full", profileId: string, name: string): string {
  if (!inTauri) return mockShot(name, kind);
  return `http://quark.localhost/${kind}/${encodeURIComponent(profileId)}/${encodeURIComponent(name)}`;
}

/** Solo para npm run dev en navegador: un paisaje dibujado en SVG. */
function mockShot(name: string, kind: string): string {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  const w = kind === "full" ? 1600 : 480, hh = kind === "full" ? 900 : 270;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${hh}" viewBox="0 0 160 90"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="hsl(${h},55%,62%)"/><stop offset="1" stop-color="hsl(${(h + 40) % 360},45%,82%)"/></linearGradient></defs><rect width="160" height="90" fill="url(#s)"/><path d="M0 60 L30 48 L55 56 L85 40 L120 52 L160 44 L160 90 L0 90Z" fill="hsl(${(h + 120) % 360},35%,32%)"/><path d="M0 72 L40 64 L80 70 L120 62 L160 68 L160 90 L0 90Z" fill="hsl(${(h + 110) % 360},30%,22%)"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}
