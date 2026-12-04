// Backend simulado SOLO para `npm run dev` en un navegador común (sin Tauri).
// Sirve para ver y probar la interfaz; no entra en el build de la app.

import type { Account, ContentItem, ContentUpdate, GameState, Hit, InstallEvent, Manifest, Profile, Settings, Aspect, Cape, Backup } from "./api";
import { skinMock } from "./api";

const listeners = new Map<string, Set<(p: unknown) => void>>();
function emit(name: string, payload: unknown) {
  listeners.get(name)?.forEach((cb) => cb(payload));
}

const MOCK_ICONS = ["diamond", "apple", "ender_pearl", "tnt_side", "bookshelf", "golden_apple", "nether_star", "oak_log", "cake", "bow", "emerald", "glowstone", "elytra", "cookie", "redstone", "obsidian"];
function pickHue(used: number[]): number {
  if (!used.length) return Math.floor(Math.random() * 360);
  const dist = (a: number, b: number) => { const d = (((a - b) % 360) + 360) % 360; return Math.min(d, 360 - d); };
  const scored = Array.from({ length: 72 }, (_, i) => i * 5).map((h) => [h, Math.min(...used.map((u) => dist(h, u)))]);
  const best = Math.max(...scored.map((s) => s[1]));
  const good = scored.filter((s) => s[1] >= best - 4);
  return good[Math.floor(Math.random() * good.length)][0];
}
const extra = (name: string, hue: number, mc: string, loader: string, h: number): Profile => ({ id: name.toLowerCase().replace(/[^a-z0-9]+/g, "-"), name, mcVersion: mc, loader, loaderVersion: loader === "fabric" ? "0.17.3" : null, hue, icon: "mc:" + MOCK_ICONS[h % MOCK_ICONS.length], ramMb: 4096, createdAt: Date.now() - 1e8 * h, lastPlayed: Date.now() - 3.6e6 * h * 9, playedSecs: h * 3600, installed: true });
let profiles: Profile[] = [
  { id: "survival", name: "Survival", mcVersion: "1.21.10", loader: "fabric", loaderVersion: "0.17.3", hue: 142, icon: "mc:diamond_sword", ramMb: 4096, memGlobal: true, javaGlobal: true, createdAt: Date.now() - 9e8, lastPlayed: Date.now() - 7.2e6, playedSecs: 38 * 3600, installed: true },
  { id: "creativo", name: "Creativo", mcVersion: "1.20.1", loader: "vanilla", loaderVersion: null, hue: 205, icon: null, ramMb: 4096, createdAt: Date.now() - 5e8, lastPlayed: null, playedSecs: 0, installed: false },
  { ...extra("Skyblock", 48, "1.21.10", "fabric", 3), pack: { source: "modrinth", projectId: "skyblock-pack", versionId: "x", versionNumber: "3.4.1" } },
  extra("Server de los pibes", 275, "1.21.10", "fabric", 4),
  extra("Hardcore", 0, "26.3", "vanilla", 5),
  extra("Shaders", 190, "26.3", "fabric", 6),
  extra("Parkour", 320, "1.20.1", "vanilla", 7),
];
const SAMPLE: Hit[] = [
  { projectId: "AANobbMI", slug: "sodium", title: "Sodium", author: "jellysquid3", description: "El motor de renderizado más rápido para Minecraft.", iconUrl: null, downloads: 68_200_000, categories: ["optimization", "fabric"], kind: "mod" },
  { projectId: "gvQqBUqZ", slug: "lithium", title: "Lithium", author: "jellysquid3", description: "Optimiza la física, la IA de los mobs y el tick del mundo.", iconUrl: null, downloads: 41_000_000, categories: ["optimization"], kind: "mod" },
  { projectId: "mOgUt4GM", slug: "modmenu", title: "Mod Menu", author: "Prospector", description: "Agrega un menú para ver los mods instalados.", iconUrl: null, downloads: 30_100_000, categories: ["utility"], kind: "mod" },
  { projectId: "YL57xq9U", slug: "iris", title: "Iris Shaders", author: "coderbot", description: "Shaders compatibles con OptiFine, sobre Sodium.", iconUrl: null, downloads: 25_000_000, categories: ["decoration"], kind: "mod" },
  { projectId: "P7dR8mSH", slug: "fabric-api", title: "Fabric API", author: "modmuss50", description: "Librería base que usan casi todos los mods de Fabric.", iconUrl: null, downloads: 90_000_000, categories: ["library"], kind: "mod" },
];
const content = new Map<string, ContentItem[]>();
const mockChecks = new Map<string, { checkedAt: number; updates: ContentUpdate[] }>();
function mockUpdates(pid: string): ContentUpdate[] {
  return (content.get(pid) ?? [])
    .filter((i) => i.versionId !== "v3" && !i.projectId.startsWith("local:"))
    .map((i, n) => ({ projectId: i.projectId, versionId: n % 3 === 1 ? "v2b" : "v3", versionNumber: n % 3 === 1 ? "0.7.3-beta.1" : "0.7.3", channel: n % 3 === 1 ? "beta" : "release", skipped: n % 3 === 2 ? "0.7.4 no anda con Iris 1.11.7" : null, blocked: n % 3 === 1 ? "0.7.3-beta.1 no anda con Iris 1.11.7" : null }));
}
// Contenido de ejemplo del perfil "survival": mods, resource packs y shaders (para ver las pestañas).
{
  const it = (projectId: string, title: string, kind: string, versionId: string, author: string): ContentItem =>
    ({ projectId, versionId, title, versionNumber: versionId === "v3" ? "3.0.0" : "1.0.0", kind, file: `${projectId}.jar`, iconUrl: null, enabled: true, dependency: false, author, published: "2026-11-20" }) as ContentItem;
  content.set("survival", [
    it("AANobbMI", "Sodium", "mod", "v1", "jellysquid3"),
    it("gvQqBUqZ", "Lithium", "mod", "v3", "jellysquid3"),
    it("P7dR8mSH", "Fabric API", "mod", "v1", "modmuss50"),
    it("rp1", "Fresh Animations", "resourcepack", "v1", "FreshLX"),
    it("rp2", "Stay True", "resourcepack", "v3", "haighyorkie"),
    it("sh1", "Complementary Reimagined", "shader", "v1", "EminGT"),
    it("sh2", "BSL Shaders", "shader", "v3", "capttatsu"),
    // Sueltos (copiados a mano): uno que el jar identifica y uno que no.
    { projectId: "local:mod:mi-mod-1.2.jar", versionId: "", title: "Mi Mod", versionNumber: "1.2", kind: "mod", file: "mi-mod-1.2.jar", iconUrl: null, enabled: true, dependency: false, author: "Mauri", published: null },
    { projectId: "local:mod:cosa-rara.jar", versionId: "", title: "cosa-rara", versionNumber: "", kind: "mod", file: "cosa-rara.jar", iconUrl: null, enabled: false, dependency: false, author: null, published: null },
  ]);
  // Dos marcas de cambio de versión (Lithium apagado por versión, Fabric API actualizado y apagado).
  const sv = content.get("survival")!;
  sv[1] = { ...sv[1], enabled: false, offByVersion: "1.21.1" };
  sv[2] = { ...sv[2], enabled: false, updatedOff: true };
}

// Modpacks de ejemplo (íconos y galería en SVG generado)
const svgImg = (hue: number, w = 640, h = 360, label = "") =>
  "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 60% 45%)"/><stop offset="1" stop-color="hsl(${(hue + 60) % 360} 55% 18%)"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#g)"/><path d="M0 ${h * 0.7} L${w * 0.3} ${h * 0.5} L${w * 0.55} ${h * 0.65} L${w * 0.8} ${h * 0.45} L${w} ${h * 0.6} V${h} H0Z" fill="rgba(0,0,0,.35)"/><text x="50%" y="50%" fill="rgba(255,255,255,.8)" font-family="sans-serif" font-size="${h / 10}" text-anchor="middle">${label}</text></svg>`);
const PACKS = [
  ["fabulously-optimized", "Fabulously Optimized", "robotkoer", 8_100_000, ["fabric"], ["1.21.10", "1.21.8"], 210],
  ["cobblemon-fabric", "Cobblemon Official", "Cobblemon", 3_400_000, ["fabric"], ["1.21.1"], 0],
  ["better-mc-fabric", "Better MC", "SharkieFPS", 2_900_000, ["fabric"], ["1.21.1", "1.20.1"], 30],
  ["simply-optimized", "Simply Optimized", "Jayson", 1_200_000, ["fabric", "quilt"], ["1.21.10"], 120],
  ["prominence-2", "Prominence II", "Elocin", 700_000, ["forge"], ["1.20.1"], 280],
  ["additive", "Additive", "Mr. Kayjay", 900_000, ["fabric"], ["1.21.1"], 160],
  ["fresh-smooth", "Fresh & Smooth", "Smooth", 700_000, ["fabric", "neoforge"], ["26.3"], 20],
  ["create-arcane", "Create: Arcane Engineering", "Tiny", 400_000, ["neoforge"], ["1.21.1"], 50],
  ["skyblock-builders", "Skyblock Builders", "Patrick", 150_000, ["fabric"], ["1.20.1"], 330],
] as const;
const packHit = ([slug, title, author, downloads, loaders, mc, hue]: (typeof PACKS)[number]) => ({
  projectId: slug, slug, title, author, description: `${title}: un modpack de ejemplo para probar la ficha.`,
  iconUrl: svgImg(hue, 96, 96), downloads, loaders: [...loaders], mcVersions: [...mc], supported: true,
});

// `?cuentas=0` arranca sin cuentas (primera vez).
const startEmpty = typeof location !== "undefined" && new URLSearchParams(location.search).get("cuentas") === "0";
const MAURI: Account = { id: "4f3c9d0e", gamertag: "Mauri9291", xuid: "2535400000000001", status: "ready", mcUuid: "4f3c9d0e", mcName: "Mauri9291", skinUrl: null, updatedAt: Date.now() };
let accounts: { active: string | null; accounts: Account[] } = startEmpty ? { active: null, accounts: [] } : { active: MAURI.id, accounts: [MAURI] };
let loginAbort: (() => void) | null = null;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function fakeLogin(): Promise<Account> {
  const step = (step: string, state: string) => emit("auth-step", { step, state });
  let cancelled = false;
  loginAbort = () => (cancelled = true);
  step("browser", "active");
  for (let i = 0; i < 25 && !cancelled; i++) await wait(100);
  if (cancelled) throw "Inicio de sesión cancelado";
  step("browser", "done");
  for (const s of ["microsoft", "xbox"]) {
    step(s, "active");
    await wait(500);
    step(s, "done");
  }
  step("minecraft", "active");
  await wait(500);
  step("minecraft", "waiting");
  const n = accounts.accounts.length;
  const acc: Account = n === 0 ? { ...MAURI, updatedAt: Date.now() } : { id: `25354${n}`, gamertag: `Cuenta ${n + 1}`, xuid: `25354${n}`, status: "pending_mojang", mcUuid: null, mcName: null, skinUrl: null, updatedAt: Date.now() };
  accounts = { active: acc.id, accounts: [...accounts.accounts.filter((a) => a.id !== acc.id), acc] };
  return acc;
}
const aspects = new Map<string, Aspect[]>();
let inUse: string | null = "a1";
const MOCK_CAPES: Cape[] = [{ id: "hero", alias: "Hero" }, { id: "migrator", alias: "Migrator" }, { id: "15th", alias: "15th Anniversary" }];
let settings: Settings = { ramMb: 4096, javaSource: "mojang", javaPreset: "balanced", javaArgs: "", onLaunch: "stay", openLogOnCrash: true, accentHue: null, reduceMotion: false, language: "es" };
const logs = new Map<string, string[]>();
const running = new Map<string, number>();

const manifest: Manifest = {
  latest_release: "1.21.10",
  latest_snapshot: "25w45a",
  versions: [
    { id: "25w45a", kind: "snapshot", release_time: "2026-11-20T10:00:00+00:00" },
    { id: "1.21.10", kind: "release", release_time: "2026-10-07T10:00:00+00:00" },
    { id: "1.21.9", kind: "release", release_time: "2026-09-30T10:00:00+00:00" },
    { id: "1.21.8", kind: "release", release_time: "2026-07-17T10:00:00+00:00" },
    { id: "1.21.1", kind: "release", release_time: "2024-08-08T10:00:00+00:00" },
    { id: "1.20.1", kind: "release", release_time: "2023-06-12T10:00:00+00:00" },
    { id: "1.16.5", kind: "release", release_time: "2021-01-14T10:00:00+00:00" },
    { id: "1.12.2", kind: "release", release_time: "2017-09-18T10:00:00+00:00" },
    { id: "1.8.9", kind: "release", release_time: "2015-12-09T10:00:00+00:00" },
    { id: "b1.7.3", kind: "old_beta", release_time: "2011-07-08T00:00:00+00:00" },
  ],
};

function log(id: string, line: string) {
  const l = logs.get(id) ?? [];
  l.push(line);
  logs.set(id, l);
  emit("game-log", { id, line });
}

function state(s: GameState) {
  emit("game-state", s);
}

async function fakeInstall(id: string) {
  state({ id, state: "installing" });
  const total = 4200, bytes = 640e6;
  for (let i = 0; i <= 40; i++) {
    await new Promise((r) => setTimeout(r, 70));
    const f = i / 40;
    emit("install-progress", {
      id,
      stage: "download",
      progress: { bytes_done: Math.round(bytes * f), bytes_total: bytes, files_done: Math.round(total * f), files_total: total },
    } satisfies InstallEvent);
  }
  emit("install-progress", { id, stage: "done", progress: { bytes_done: 0, bytes_total: 0, files_done: 0, files_total: 0 } });
  const p = profiles.find((x) => x.id === id);
  if (p) p.installed = true;
}

let mockPicked = false;
const worldPins = new Map<string, Set<string>>();

// Copias de mundos: "Base en la montaña" con 3, "Creativo plano" con 5 (aviso) y una de un mundo borrado.
const backupMap = new Map<string, Backup[]>();
function backupsFor(pid: string): Backup[] {
  if (!backupMap.has(pid)) {
    const day = 86400000, now = Date.now();
    const mk = (world: string, worldName: string, ago: number, reason: "manual" | "auto", note: string | null, size: number): Backup =>
      ({ id: `${world}-${ago}`, world, worldName, createdMs: now - ago * day, reason, note, mcVersion: "1.21.1", size });
    backupMap.set(pid, [
      mk("New World", "Base en la montaña", 0.2, "auto", "antes de pasar a 1.21.10", 4.12e8),
      mk("New World", "Base en la montaña", 5, "manual", null, 3.98e8),
      mk("New World", "Base en la montaña", 12, "manual", null, 3.5e8),
      ...[1, 3, 6, 9, 14].map((d) => mk("Creativo plano", "Creativo plano", d, d === 1 ? "auto" : "manual", d === 1 ? "antes de pasar a 1.21.10" : null, 9e7)),
      mk("Viejo survival", "Viejo survival", 30, "manual", null, 6.4e8),
    ]);
  }
  return backupMap.get(pid)!;
}
const serverLists = new Map<string, { name: string; address: string; icon: string | null }[]>();
/** Servidores de ejemplo: Survival tiene tres (uno lejos y uno apagado). */
function p0servers(pid: string) {
  const l = pid === "survival" ? [
    { name: "Server de los pibes", address: "pibes.ddns.net", icon: null },
    { name: "Hypixel", address: "mc.hypixel.net", icon: null },
    { name: "Del primo (lejos)", address: "lejos.example:25570", icon: null },
    { name: "Viejo", address: "apagado.example", icon: null },
  ] : [];
  serverLists.set(pid, l);
  return l;
}

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await new Promise((r) => setTimeout(r, 60));
  const id = args.id as string;
  switch (cmd) {
    case "app_info":
      return { version: "0.1.0", dataDir: "C:\\Users\\demo\\AppData\\Roaming\\com.mauri.quark", devOffline: true } as T;
    case "list_versions":
      return manifest as T;
    case "list_profiles":
      return structuredClone(profiles) as T;
    case "aspects_get": {
      await wait(400);
      const list = aspects.get(String(args.accountId)) ?? [];
      if (!aspects.has(String(args.accountId))) {
        list.push({ id: "a1", name: "Actual", skin: "mauri", variant: "classic", capeId: "hero", createdAt: Date.now() - 86400000 });
        list.push({ id: "a2", name: "Verano", skin: "verano", variant: "slim", capeId: null, createdAt: Date.now() - 3600000 });
        aspects.set(String(args.accountId), list);
      }
      return { aspects: structuredClone(list), inUse: inUse, capes: MOCK_CAPES, online: !location.search.includes("sinred"), error: null } as T;
    }
    case "aspect_create": {
      const list = aspects.get(String(args.accountId)) ?? [];
      const sha = "s" + Math.random().toString(16).slice(2, 10);
      skinMock.set(sha, "data:image/png;base64," + String(args.data));
      const a: Aspect = { id: "a" + Date.now(), name: String(args.name), skin: sha, variant: args.variant as Aspect["variant"], capeId: (args.capeId as string | null) ?? null, createdAt: Date.now() };
      list.push(a);
      aspects.set(String(args.accountId), list);
      return a as T;
    }
    case "aspect_update": {
      const a = (aspects.get(String(args.accountId)) ?? []).find((x) => x.id === args.id)!;
      if (args.name) a.name = String(args.name);
      if (args.variant) a.variant = args.variant as Aspect["variant"];
      if (args.clearCape) a.capeId = null;
      else if (args.capeId) a.capeId = String(args.capeId);
      if (args.data) {
        a.skin = "s" + Math.random().toString(16).slice(2, 10);
        skinMock.set(a.skin, "data:image/png;base64," + String(args.data));
      }
      return structuredClone(a) as T;
    }
    case "aspect_duplicate": {
      const list = aspects.get(String(args.accountId)) ?? [];
      const src = list.find((x) => x.id === args.id)!;
      const a = { ...src, id: "a" + Date.now(), name: `${src.name} (copia)`, createdAt: Date.now() };
      list.push(a);
      return a as T;
    }
    case "aspect_delete":
      aspects.set(String(args.accountId), (aspects.get(String(args.accountId)) ?? []).filter((x) => x.id !== args.id));
      return undefined as T;
    case "aspect_apply":
      await wait(900);
      inUse = String(args.id);
      return { aspects: structuredClone(aspects.get(String(args.accountId)) ?? []), inUse, capes: MOCK_CAPES, online: true, error: null } as T;
    case "settings_get":
      return structuredClone(settings) as T;
    case "settings_set":
      settings = { ...settings, ...(args.patch as Partial<Settings>) };
      return structuredClone(settings) as T;
    case "storage_usage":
      await wait(300);
      return { instances: 7.3e9, libraries: 1.2e9, assets: 9.6e8, runtimes: 6.1e8, caches: 1.4e8, backups: 3.4e9, backupsOrphaned: 4.2e8 } as T;
    case "storage_clear_cache":
      await wait(500);
      return 2.1e8 as T;
    case "open_data_dir":
      return undefined as T;
    case "loader_mc_versions":
      return (["neoforge", "forge", "quilt"].includes(String(args.loader)) ? manifest.versions.filter((v) => v.kind === "release").slice(0, 6).map((v) => v.id) : null) as T;
    case "create_profile": {
      const name = String(args.name).trim();
      if (!name) throw "El perfil necesita un nombre";
      const loader = String(args.loader ?? "vanilla");
      const p: Profile = { id: name.toLowerCase().replace(/\W+/g, "-"), name, mcVersion: String(args.mcVersion), loader, loaderVersion: ({ fabric: "0.17.3", quilt: "0.30.2", forge: "47.4.28", neoforge: "21.1.268" } as Record<string, string>)[loader] ?? null, hue: pickHue(profiles.slice(0, 8).map((x) => x.hue)), icon: "mc:" + MOCK_ICONS[Math.floor(Math.random() * MOCK_ICONS.length)], ramMb: 4096, createdAt: Date.now(), lastPlayed: null, playedSecs: 0, installed: false };
      profiles = [p, ...profiles];
      return p as T;
    }
    case "update_profile": {
      const p = profiles.find((x) => x.id === id)!;
      if (args.name) p.name = String(args.name);
      if (args.ramMb) p.ramMb = Number(args.ramMb);
      if (args.hue !== undefined) p.hue = Number(args.hue);
      if (args.javaPreset) p.javaPreset = args.javaPreset as Profile["javaPreset"];
      if (args.memGlobal !== undefined) p.memGlobal = Boolean(args.memGlobal);
      if (args.javaGlobal !== undefined) p.javaGlobal = Boolean(args.javaGlobal);
      if (args.pinned !== undefined) p.pinned = Boolean(args.pinned);
      if (args.javaSource) p.javaSource = args.javaSource as Profile["javaSource"];
      if (args.javaMajor !== undefined) p.javaMajor = Number(args.javaMajor) || null;
      if (args.javaPath !== undefined) {
        if (!String(args.javaPath).toLowerCase().endsWith("java.exe")) throw `No hay un Java que funcione en «${args.javaPath}» (tiene que ser la ruta a java.exe)`;
        p.javaPath = String(args.javaPath);
      }
      if (args.javaArgs !== undefined) {
        const a = String(args.javaArgs).trim();
        const bad = (a.match(/(?:[^\s"]+|"[^"]*")+/g) ?? []).find((t) => !t.startsWith("-"));
        if (bad) throw `«${bad}» no es un argumento de Java (tienen que empezar con -)`;
        p.javaArgs = a;
      }
      return structuredClone(p) as T;
    }
    case "list_mc_icons":
      return [...MOCK_ICONS] as T;
    case "set_profile_icon": {
      const p = profiles.find((x) => x.id === id)!;
      const icon = args.icon as string | null;
      p.icon = icon === "random" ? "mc:" + MOCK_ICONS[Math.floor(Math.random() * MOCK_ICONS.length)] : icon;
      return structuredClone(p) as T;
    }
    case "upload_profile_icon": {
      const p = profiles.find((x) => x.id === id)!;
      const n = Number(p.icon?.startsWith("custom:") ? p.icon.slice(7) : 0) + 1;
      p.icon = `custom:${n}`;
      return structuredClone(p) as T;
    }
    case "delete_profile":
      profiles = profiles.filter((x) => x.id !== id);
      return undefined as T;
    case "install_profile":
      await fakeInstall(id);
      state({ id, state: "stopped" });
      return undefined as T;
    case "launch_profile":
      (async () => {
        logs.set(id, []);
        await fakeInstall(id);
        state({ id, state: "launching" });
        log(id, "[Quark] Java: runtimes\\java-runtime-delta\\bin\\java.exe");
        await new Promise((r) => setTimeout(r, 600));
        const started = Date.now();
        running.set(id, started);
        const p = profiles.find((x) => x.id === id);
        if (p) p.lastPlayed = started;
        state({ id, state: "running", startedMs: started });
        log(id, "[12:00:01] [main/INFO]: Loading Minecraft with Quark");
        log(id, "[12:00:02] [Render thread/INFO]: Setting user: Player");
        log(id, "[12:00:03] [Render thread/WARN]: Missing sound for event: minecraft:item.goat_horn.play");
      })();
      return undefined as T;
    case "stop_profile":
      running.delete(id);
      log(id, "[Quark] El juego se cerró (código 0)");
      state({ id, state: "stopped", code: 0 });
      return undefined as T;
    case "get_logs":
      return (logs.get(id) ?? []) as T;
    case "running_profiles":
      return [...running].map(([rid, s]) => ({ id: rid, state: "running", startedMs: s })) as T;
    case "open_game_dir":
      return undefined as T;
    case "curseforge_available":
      return true as T;
    case "curseforge_categories":
      await wait(200);
      return [
        { id: "1", name: "Technology", parent: null }, { id: "2", name: "Energy", parent: "1" }, { id: "3", name: "Automation", parent: "1" },
        { id: "4", name: "Magic", parent: null }, { id: "5", name: "Adventure and RPG", parent: null }, { id: "6", name: "Utility & QoL", parent: null },
      ] as T;
    case "pack_missing":
      return (args.profileId === "survival" ? [
        { title: "Entity Culling", file: "entityculling-forge-1.6.2.jar", folder: "mods", url: "https://www.curseforge.com/minecraft/mc-mods/entityculling/files/1" },
        { title: "Structory", file: "Structory_1.20.1_v1.3.5.jar", folder: "mods", url: "https://www.curseforge.com/minecraft/mc-mods/structory/files/2" },
      ] : []) as T;
    case "modrinth_browse": {
      const q = String(args.query ?? "").toLowerCase();
      const f = (args.filters ?? {}) as { categories?: string[] };
      if (args.source === "curseforge") {
        const cf = SAMPLE.map((h) => ({ ...h, projectId: `cf:${h.projectId}`, categories: ["Utility & QoL"] }));
        return { hits: cf, total: cf.length, offset: 0 } as T;
      }
      let hits = SAMPLE.filter((h) => (!q || h.title.toLowerCase().includes(q)) && (f.categories ?? []).every((c) => h.categories.includes(c)));
      // Data packs: el primero es "puro" (solo va dentro de un mundo); el resto también sale como mod.
      if (args.kind === "datapack") hits = [{ ...hits[0], projectId: "dp-pure", title: "Más aldeas", slug: "mas-aldeas" }, ...hits.slice(1)];
      return { hits, total: hits.length, offset: 0 } as T;
    }
    case "modrinth_compat":
      await wait(300);
      if (args.projectId === "dp-pure") return { datapack: ["1.21.10", "1.21.1", "1.20.1"] } as T;
      // Para probar: anda en Fabric y Quilt de 1.21.x y en NeoForge 1.21.1.
      // Como data pack, en 1.21.10, 1.21.1 y 1.20.1.
      return { fabric: ["1.21.10", "1.21.8", "1.21.1"], quilt: ["1.21.1"], neoforge: ["1.21.1"], iris: ["1.21.10", "1.21.1"], datapack: ["1.21.10", "1.21.1", "1.20.1"] } as T;
    case "modrinth_install": {
      await wait(800);
      const pid = String(args.profileId);
      const h = args.projectId === "dp-pure" ? { ...SAMPLE[0], projectId: "dp-pure", title: "Más aldeas", slug: "mas-aldeas" } : SAMPLE.find((x) => x.projectId === args.projectId)!;
      const list = content.get(pid) ?? [];
      const world = args.world ? String(args.world) : undefined;
      const add = (x: Hit, dependency: boolean) =>
        !list.some((i) => i.projectId === x.projectId) &&
        list.push({ projectId: x.projectId, versionId: "v1", title: x.title, versionNumber: "1.0.0", kind: world ? "datapack" : "mod", file: world ? `${x.slug}.zip` : `${x.slug}.jar`, iconUrl: null, enabled: true, dependency, author: x.author, published: "2026-11-20", world });
      add(h, false);
      if (h.slug === "modmenu") add(SAMPLE[4], true);
      content.set(pid, list);
      return [h.title] as T;
    }
    case "content_versions": {
      const base = [
        { id: "v3", versionNumber: "0.7.3", channel: "release", date: "2026-11-20", gameVersions: ["1.21.10"], compatible: true },
        { id: "v2b", versionNumber: "0.7.3-beta.1", channel: "beta", date: "2026-11-02", gameVersions: ["1.21.10"], compatible: true },
        { id: "v1", versionNumber: "1.0.0", channel: "release", date: "2026-10-01", gameVersions: ["1.21.10", "1.21.9"], compatible: true },
      ];
      if (!args.all) return base as T;
      const old = Array.from({ length: 30 }, (_, i) => ({ id: `o${i}`, versionNumber: `0.${6 - Math.floor(i / 6)}.${i % 6}`, channel: i % 7 === 3 ? "beta" : "release", date: `2025-${String(12 - (i % 12)).padStart(2, "0")}-01`, gameVersions: [`1.21.${8 - Math.floor(i / 4)}`], compatible: false }));
      return [...base, ...old] as T;
    }
    case "content_set_version": {
      await wait(700);
      const it = (content.get(String(args.profileId)) ?? []).find((i) => i.projectId === args.projectId);
      if (it) {
        it.versionId = String(args.versionId);
        it.versionNumber = it.versionId === "v3" ? "0.7.3" : it.versionId === "v2b" ? "0.7.3-beta.1" : "1.0.0";
      }
      return { added: [], warning: it?.versionId === "v2b" ? "Sodium 0.7.3-beta.1 no anda con Iris 1.11.7" : null } as T;
    }
    case "content_enrich":
      return (content.get(String(args.profileId)) ?? []) as T;
    case "content_check_updates": {
      const pid = String(args.profileId);
      const saved = mockChecks.get(pid);
      if (saved && !args.force && Date.now() - saved.checkedAt < 6 * 3600e3) {
        // Lo ya actualizado deja de figurar (como en el backend).
        const now = content.get(pid) ?? [];
        const updates = saved.updates.filter((u) => now.some((i) => i.projectId === u.projectId && i.versionId !== u.versionId));
        return { ...saved, updates, cached: true } as T;
      }
      await wait(600);
      const c = { checkedAt: Date.now(), cached: false, updates: mockUpdates(pid) };
      mockChecks.set(pid, c);
      return c as T;
    }
    case "java_options": {
      await wait(250);
      const p = profiles.find((x) => x.id === args.profileId)!;
      const required = p.mcVersion.startsWith("1.") && Number(p.mcVersion.split(".")[1]) < 17 ? 8 : p.mcVersion.startsWith("1.") ? 21 : 25;
      return {
        required,
        sources: [
          { source: "temurin", label: "Eclipse Temurin", majors: [8, 11, 17, 21, 25].map((m) => ({ major: m, downloaded: m === 21 ? "21.0.13.1" : null })) },
          { source: "zulu", label: "Azul Zulu", majors: [8, 11, 17, 21, 25].map((m) => ({ major: m, downloaded: m === 8 ? "1.8.0_514" : null })) },
          { source: "graalvm", label: "GraalVM Community", majors: [21, 25].map((m) => ({ major: m, downloaded: null })) },
        ],
        detected: [
          { path: "C:\\Program Files\\Java\\jdk-27\\bin\\java.exe", version: "27", major: 27, vendor: "Oracle Corporation" },
          { path: "C:\\Program Files\\Microsoft\\jdk-25.0.4.101-hotspot\\bin\\java.exe", version: "25.0.4.1", major: 25, vendor: "Microsoft" },
          { path: "C:\\Program Files\\Eclipse Adoptium\\jdk-17.0.12.7-hotspot\\bin\\java.exe", version: "17.0.12", major: 17, vendor: "Eclipse Adoptium" },
        ],
      } as T;
    }
    case "open_modrinth":
      return undefined as T;
    case "content_list":
      return (content.get(String(args.profileId)) ?? []) as T;
    case "packs_backfill":
      return 0 as T;
    case "version_change_plan": {
      await wait(900);
      const p = profiles.find((x) => x.id === args.profileId)!;
      const to = String(args.toMc);
      const c = (title: string, from: string, toV: string | null, reason: string | null = null, kind = "mod") =>
        ({ id: title.toLowerCase().replace(/\W+/g, "-"), world: null, title, kind, from, to: toV, toId: toV, reason });
      const down = to < p.mcVersion;
      return {
        profileId: p.id, fromMc: p.mcVersion, toMc: to, downgrade: down, loader: p.loader, loaderFrom: p.loaderVersion, loaderTo: p.loader === "vanilla" ? null : "0.17.2",
        javaReset: down ? null : 17, javaNeeded: 21,
        update: [c("Sodium", "0.6.13", "0.7.3"), c("Lithium", "0.15.3", "0.20.1"), c("Fabric API", "0.119.4", "0.138.4"), c("Mod Menu", "13.0.4", "16.0.1")],
        reenable: [c("Iris Shaders", "1.8.8", null)],
        updatedOff: [c("AmbientSounds", "6.3.11", "6.3.1"), c("NoisiumForked", "2.8.5", "2.8.1")],
        maybeBroken: [c("Faithful 32x", "", null, null, "resourcepack")],
        disable: [c("Iris Extension", "1.0.3", null, `sin versión para ${to}`), c("mod-viejo.jar", "", null, "no declara versión"), c("Extension Addon", "2.1", null, "necesita Iris Extension")],
        keep: [c("Cloth Config", "15", null)], worlds: 3, worldsBytes: 1.3e9, contentSig: "abc",
      } as T;
    }
    case "version_change_apply": {
      const plan = args.plan as { profileId: string; toMc: string };
      state({ id: plan.profileId, state: "installing" });
      for (const [stage, n] of [["vbackup", 3], ["vdownload", 7], ["vcommit", 1]] as const) {
        for (let i = 0; i <= n; i++) {
          await wait(250);
          emit("install-progress", { id: plan.profileId, stage, progress: { bytes_done: 0, bytes_total: 0, files_done: i, files_total: n } } as unknown as InstallEvent);
        }
      }
      const pr = profiles.find((x) => x.id === plan.profileId)!;
      pr.mcVersion = plan.toMc;
      state({ id: plan.profileId, state: "stopped" });
      return undefined as T;
    }
    case "content_remove": {
      const pid = String(args.profileId);
      content.set(pid, (content.get(pid) ?? []).filter((i) => i.projectId !== args.projectId));
      return undefined as T;
    }
    case "content_toggle": {
      const it = (content.get(String(args.profileId)) ?? []).find((i) => i.projectId === args.projectId);
      if (it) it.enabled = Boolean(args.enabled);
      return undefined as T;
    }
    case "profile_stats": {
      const pid = String(args.profileId);
      const seed = pid.length;
      const sessions = Array.from({ length: seed * 2 }, (_, i) => ({
        start: Date.now() - ((i * 37 + seed * 11) % 13) * 86400000 - 3600000 * (i % 5),
        secs: 600 + ((i * 7919 + seed * 104729) % 9000),
      })).sort((a, b) => a.start - b.start);
      return { worlds: seed % 4, mods: pid === "survival" ? 51 : seed * 3, resourcePacks: 2, shaderPacks: 1, screenshots: 8, diskBytes: seed * 3.1e8, sessions } as T;
    }
    case "import_scan": {
      await new Promise((r) => setTimeout(r, 300));
      const f = (source: string, name: string, mcVersion: string, loader: string, loaderVersion: string | null, mods: number, worlds: number, days: number) => ({
        source, name, mcVersion, loader, loaderVersion, gameDir: `C:/mock/${source}/${name}`, icon: null, iconData: null,
        lastPlayed: Date.now() - days * 86400000, mods, worlds, supported: loader !== "liteloader",
      });
      return [
        f("modrinth", "26.3", "26.3", "fabric", "0.19.5", 60, 7, 2),
        f("prism", "All the Mods 9", "1.20.1", "forge", "47.2.0", 412, 2, 9),
        f("curseforge", "Better MC", "1.20.1", "fabric", "0.15.7", 230, 1, 30),
        f("prism", "Viejo 1.12", "1.12.2", "liteloader", "1.12.2", 12, 3, 400),
        ...(mockPicked ? [f("multimc", "Pack portable", "1.21.1", "neoforge", "21.1.77", 140, 4, 5)] : []),
      ] as T;
    }
    case "import_pick_folder":
      await wait(500);
      mockPicked = true;
      return invoke("import_scan") as Promise<T>;
    case "import_sizes":
      await new Promise((r) => setTimeout(r, 400));
      return { base: 344e6, worlds: 14.6e9, backups: 1.9e9, screenshots: 318e6, skipped: 5.3e9 } as T;
    case "import_profile":
      return invoke<T>("create_profile", { name: String(args.gameDir).split("/").pop(), mcVersion: "1.20.1", loader: "fabric" });
    case "modpack_search": {
      const q = String(args.query ?? "").toLowerCase().trim();
      const f = (args.filters ?? {}) as { loader?: string | null; version?: string | null };
      const hits = PACKS.map(packHit).filter((h) => (!q || h.title.toLowerCase().includes(q)) && (!f.loader || (h.loaders as string[]).includes(f.loader)) && (!f.version || (h.mcVersions as string[]).includes(f.version)));
      if (q === "error") throw "No hay conexión con Modrinth";
      // CurseForge: los mismos, con id cf: (la ficha usa los datos del de Modrinth).
      if (args.source === "curseforge") return { hits: hits.map((h) => ({ ...h, projectId: `cf:${h.projectId}`, title: `${h.title} (CF)` })), total: hits.length, offset: 0 } as T;
      return { hits, total: hits.length, offset: 0 } as T;
    }
    case "modpack_detail": {
      const cfId = String(args.projectId).startsWith("cf:");
      if (cfId) args = { ...args, projectId: String(args.projectId).slice(3) };
      // Para probar errores: localStorage["quark-mock-offline"] = "1"
      try { if (localStorage.getItem("quark-mock-offline")) throw "No hay conexión con Modrinth"; } catch (e) { if (typeof e === "string") throw e; }
      const pk = PACKS.find((x) => x[0] === args.projectId)!;
      const h = packHit(pk);
      return {
        projectId: cfId ? `cf:${h.projectId}` : h.projectId, slug: h.slug, title: h.title, author: h.author, updated: new Date(Date.now() - 3 * 86400000).toISOString(),
        downloads: h.downloads, iconUrl: h.iconUrl, categories: ["optimization", "lightweight"],
        bodyHtml: `<p><img src="${svgImg(pk[6], 900, 260, pk[1])}" alt=""></p><h2>Mejor rendimiento sin cambiar el juego</h2><p>Texto de ejemplo con <strong>negrita</strong>, una lista y un <a href="https://modrinth.com">link a Modrinth</a>.</p><ul><li>Sodium y Lithium</li><li>Iris para shaders</li><li>Menús más prolijos</li></ul><h3>Preguntas</h3><p>Funciona en servidores Vanilla.</p>`,
        gallery: [0, 1, 2, 3, 4].map((i) => ({ url: svgImg(pk[6] + i * 40, 640, 360, `Captura ${i + 1}`), rawUrl: svgImg(pk[6] + i * 40, 1600, 900, `Captura ${i + 1}`), title: i === 0 ? "Atardecer" : null })),
        versions: [
          // Como en Modrinth: cada versión es de un solo cargador; el primero tiene varias.
          { id: `${pk[0]}-v3`, name: "7.2.0", number: "7.2.0", date: "2026-11-28", mcVersions: [pk[5][0]], loaders: [pk[4][0]], stable: true },
          { id: `${pk[0]}-v2`, name: "7.2.0-beta.1", number: "7.2.0-beta.1", date: "2026-11-20", mcVersions: [pk[5][0]], loaders: [pk[4][0]], stable: false },
          { id: `${pk[0]}-v1`, name: "7.1.4", number: "7.1.4", date: "2026-10-02", mcVersions: [pk[5][pk[5].length - 1]], loaders: [pk[4][0]], stable: true },
          ...pk[4].slice(1).map((l) => ({ id: `${pk[0]}-${l}`, name: "1.5.0", number: "1.5.0", date: "2026-08-14", mcVersions: [pk[5][0]], loaders: [l], stable: true })),
        ],
      } as T;
    }
    case "modpack_file_summary":
      return { token: "mock", summary: await invoke("modpack_summary", { versionId: "fabulously-optimized-v3" }) } as T;
    case "modpack_summary": {
      const vid = String(args.versionId ?? "fabulously-optimized-v3");
      const pk = PACKS.find((x) => vid.startsWith(x[0])) ?? PACKS[0];
      const n = 20 + (pk[1].length * 7) % 120;
      const loader = pk[4].slice(1).find((l) => vid === `${pk[0]}-${l}`) ?? pk[4][0];
      await new Promise((r) => setTimeout(r, 400));
      return {
        name: pk[1], minecraft: vid.endsWith("v1") ? pk[5][pk[5].length - 1] : pk[5][0], loader, loaderVersion: loader === "fabric" ? "0.17.3" : "47.3.0",
        supported: true, mods: Array.from({ length: n }, (_, i) => `mod-de-ejemplo-${i + 1}.jar`), files: n + 3, downloadBytes: n * 1.6e6, ramMb: n > 150 ? 8192 : n > 50 ? 6144 : 4096,
        blocked: String(args.projectId ?? "").startsWith("cf:") ? ["Entity Culling", "Structory"] : [],
      } as T;
    }
    case "modpack_install": {
      const src = args.source as { kind: string; projectId?: string; versionId?: string };
      const pk = PACKS.find((x) => x[0] === src.projectId) ?? PACKS[0];
      const used = profiles.slice(0, 8).map((x) => x.hue);
      const p: Profile = { id: pk[0] + "-" + Math.floor(Math.random() * 1000), name: src.kind === "file" ? "Pack desde archivo" : pk[1], mcVersion: pk[5][0], loader: "fabric", loaderVersion: "0.17.3", hue: pickHue(used), icon: "mc:" + MOCK_ICONS[0], pack: { source: src.kind, projectId: src.projectId ?? null, versionId: src.versionId ?? null }, ramMb: 6144, createdAt: Date.now(), lastPlayed: null, playedSecs: 0, installed: false };
      profiles = [p, ...profiles];
      (async () => { await fakeInstall(p.id); state({ id: p.id, state: "stopped" }); })();
      return structuredClone(p) as T;
    }
    case "open_url":
      window.open(String(args.url), "_blank");
      return undefined as T;
    case "list_screenshots":
      if (args.profileId !== "survival") return [] as T;
      return Array.from({ length: 8 }, (_, i) => ({ name: `2026-11-${String(28 - i).padStart(2, "0")}_21.1${i}.04.png`, taken: Date.now() - i * 86400000 })) as T;
    case "open_screenshots_dir":
    case "open_worlds_dir":
      return undefined as T;
    case "worlds_list": {
      // Vanilla 1.20.1 ("Creativo") sin mundos; el resto con tres; uno de versión vieja sin Quick Play.
      const p = profiles.find((x) => x.id === args.profileId);
      const day = 86400000;
      const pins = worldPins.get(String(args.profileId)) ?? new Set<string>();
      const worlds = (p?.loader === "vanilla" ? [] : [
        { folder: "New World", name: "Base en la montaña", lastPlayed: Date.now() - 2 * 3600000, mode: "survival", hardcore: false, version: p?.mcVersion ?? null, icon: false, playSecs: 38 * 3600 },
        { folder: "Creativo plano", name: "Creativo plano", lastPlayed: Date.now() - 3 * day, mode: "creative", hardcore: false, version: p?.mcVersion ?? null, icon: false, playSecs: 2 * 3600 + 15 * 60 },
        { folder: "Hardcore 2", name: "Sin vidas", lastPlayed: Date.now() - 20 * day, mode: "survival", hardcore: true, version: "1.20.1", icon: false, playSecs: 9 * 3600 },
        { folder: "Parkour mapa", name: "Parkour de los pibes", lastPlayed: Date.now() - 40 * day, mode: "adventure", hardcore: false, version: "1.21.1", icon: false, playSecs: 40 * 60 },
        { folder: "Prueba redstone", name: "Prueba redstone", lastPlayed: Date.now() - 60 * day, mode: "creative", hardcore: false, version: "1.21.1", icon: false, playSecs: 12 * 60 },
      ]).map((w) => ({ ...w, pinned: pins.has(w.folder) }));
      return { worlds, quickPlay: p ? !p.mcVersion.startsWith("1.19") : null } as T;
    }
    case "backups_list":
      return structuredClone(backupsFor(String(args.profileId))) as T;
    case "backup_create": {
      await wait(700);
      const pid = String(args.profileId);
      const b = { id: `${Date.now()}`, world: String(args.world), worldName: String(args.world), createdMs: Date.now(), reason: "manual", note: null, mcVersion: profiles.find((x) => x.id === pid)?.mcVersion ?? "1.21.1", size: 3.1e8 };
      backupsFor(pid).push(b as never);
      return b as T;
    }
    case "backup_restore":
      await wait(500);
      return `${args.world} (copia 01-12)` as T;
    case "backup_delete": {
      const list = backupsFor(String(args.profileId));
      list.splice(list.findIndex((x) => x.id === args.id && x.world === args.world), 1);
      return undefined as T;
    }
    case "open_backup_dir":
      return undefined as T;
    case "backups_clear_orphans":
      return 4.2e8 as T;
    case "worlds_pin": {
      const pid = String(args.profileId);
      const pins = worldPins.get(pid) ?? new Set<string>();
      if (args.pinned) pins.add(String(args.folder));
      else pins.delete(String(args.folder));
      worldPins.set(pid, pins);
      return undefined as T;
    }
    case "servers_list":
      return structuredClone(serverLists.get(String(args.profileId)) ?? (p0servers(String(args.profileId)))) as T;
    case "server_add": {
      const pid = String(args.profileId);
      const list = serverLists.get(pid) ?? p0servers(pid);
      if (!list.some((x) => x.address.toLowerCase() === String(args.address).toLowerCase())) list.push({ name: String(args.name), address: String(args.address), icon: null });
      serverLists.set(pid, list);
      return structuredClone(list) as T;
    }
    case "server_remove": {
      const pid = String(args.profileId);
      const list = (serverLists.get(pid) ?? p0servers(pid)).filter((x) => x.address !== args.address);
      serverLists.set(pid, list);
      return structuredClone(list) as T;
    }
    case "server_ping": {
      const a = String(args.address);
      await wait(300 + Math.random() * 700);
      if (a.includes("apagado")) throw "No responde";
      const motds: Record<string, unknown[]> = {
        "mc.hypixel.net": [{ text: "                 Hypixel Network ", color: "#55FF55" }, { text: "[1.8/26.3]", color: "#FF5555" }, { text: "\n" }, { text: "     HOLIDAY SALE", color: "#FFAA00", bold: true }, { text: " - SB TRIAL OF SCORPIUS", color: "#55FFFF" }],
        "pibes.ddns.net": [{ text: "Server de los pibes", color: "#FFFF55", bold: true }, { text: "\nNo rompan el spawn", color: "#AAAAAA", italic: true }],
      };
      const lat = a.includes("lejos") ? 720 : a.includes("hypixel") ? 190 : 45;
      return { motd: motds[a] ?? [{ text: "A Minecraft Server", color: null }], playersOnline: a.includes("hypixel") ? 27736 : 3, playersMax: a.includes("hypixel") ? 200000 : 20, version: a.includes("hypixel") ? "Requires MC 1.8 / 1.21" : "Paper 26.3", protocol: 777, icon: null, latencyMs: lat } as T;
    }
    case "servers_search": {
      await wait(400);
      const q = String(args.query ?? "").toLowerCase();
      const all = [
        { projectId: "s1", slug: "complex", title: "Complex Cobblemon", description: "One of the largest and most popular Cobblemon servers. All 18 gyms, legendary spawns, raids and dungeons.", iconUrl: null, categories: ["pokemon", "smp"], address: "modrinth.mc-complex.com", content: { kind: "modpack", projectId: "pk1", versionId: "v1", name: "Complex Cobblemon", iconUrl: null }, playersOnline: 1441, playersMax: 3000, version: "Velocity 26.3", country: "US" },
        { projectId: "s2", slug: "vee", title: "The Vee Hive", description: "Un SMP vanilla tranqui, sin mods.", iconUrl: null, categories: ["smp", "vanilla-like"], address: "veehive.net", content: { kind: "vanilla", versions: ["26.2"], recommended: "26.2" }, playersOnline: 12, playersMax: 50, version: "26.2", country: "AR" },
        { projectId: "s3", slug: "pibes", title: "Server de los pibes", description: "Survival con amigos, 1.21.10.", iconUrl: null, categories: ["smp", "survival-mode"], address: "pibes.ddns.net", content: { kind: "vanilla", versions: ["1.21.10"], recommended: "1.21.10" }, playersOnline: 3, playersMax: 20, version: "Paper 1.21.10", country: "AR" },
        { projectId: "s4", slug: "dormido", title: "Servidor dormido", description: "Está apagado ahora.", iconUrl: null, categories: ["minigames"], address: "apagado.example", content: { kind: "unknown" }, playersOnline: null, playersMax: null, version: null, country: null },
      ].filter((h) => !q || h.title.toLowerCase().includes(q));
      return { hits: all, total: all.length, offset: 0 } as T;
    }
    case "accounts_get":
      return structuredClone(accounts) as T;
    case "account_login":
      await fakeLogin();
      return structuredClone(accounts) as T;
    case "account_switch":
      accounts = { ...accounts, active: String(args.id) };
      return structuredClone(accounts) as T;
    case "account_cancel":
      loginAbort?.();
      return undefined as T;
    case "account_refresh":
      accounts = { ...accounts, accounts: accounts.accounts.map((a) => (a.id === args.id ? { ...a, updatedAt: Date.now() } : a)) };
      return structuredClone(accounts) as T;
    case "account_logout": {
      const rest = accounts.accounts.filter((a) => a.id !== args.id);
      accounts = { active: accounts.active === args.id ? rest[0]?.id ?? null : accounts.active, accounts: rest };
      return structuredClone(accounts) as T;
    }
  }
  throw `devmock: comando desconocido ${cmd}`;
}

export async function listen<T>(name: string, cb: (p: T) => void) {
  const set = listeners.get(name) ?? new Set();
  set.add(cb as (p: unknown) => void);
  listeners.set(name, set);
  return () => set.delete(cb as (p: unknown) => void);
}
