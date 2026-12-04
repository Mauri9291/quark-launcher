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
  pack?: { source: string; projectId: string | null; versionId: string | null; versionNumber?: string | null } | null;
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
  /** Fijado arriba en la barra lateral. */
  pinned?: boolean;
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

/** Un aspecto guardado: skin + modelo de brazos + capa. */
export interface Aspect {
  id: string;
  name: string;
  /** SHA-1 del PNG de la skin. */
  skin: string;
  variant: "classic" | "slim";
  capeId: string | null;
  createdAt: number;
}

export interface Cape {
  id: string;
  alias: string;
}

export interface AspectsView {
  aspects: Aspect[];
  /** El aspecto puesto en Minecraft. */
  inUse: string | null;
  capes: Cape[];
  /** Se pudo consultar a Minecraft (si no: solo lo guardado). */
  online: boolean;
  error: string | null;
}

export interface StorageUsage {
  instances: number;
  libraries: number;
  assets: number;
  runtimes: number;
  caches: number;
  /** Copias de mundos (todas) y, de eso, las de perfiles borrados. */
  backups: number;
  backupsOrphaned: number;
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

/** Un perfil de otro launcher (Prism, Modrinth App, CurseForge) que se puede importar. */
export interface ImportFound {
  source: "prism" | "multimc" | "modrinth" | "curseforge";
  name: string;
  mcVersion: string;
  loader: string;
  loaderVersion: string | null;
  gameDir: string;
  icon: string | null;
  iconData: string | null;
  lastPlayed: number | null;
  mods: number;
  worlds: number;
  supported: boolean;
}
export interface ImportSizes { base: number; worlds: number; backups: number; screenshots: number; skipped: number }
export interface ImportOptions { worlds: boolean; backups: boolean; screenshots: boolean }

/** Filtros de la búsqueda de modpacks (Modrinth). */
export interface PackFilters {
  categories?: string[];
  version?: string | null;
  loader?: string | null;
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
  /** CurseForge: mods que el autor no deja bajar desde launchers. */
  blocked?: string[];
}

/** De dónde se busca: Modrinth o CurseForge. */
export type Source = "modrinth" | "curseforge";

/** Categoría de CurseForge (en inglés). */
export interface CfCategory {
  id: string;
  name: string;
  parent: string | null;
}

/** Mod de un modpack de CurseForge que hay que bajar a mano. */
export interface MissingFile {
  title: string;
  file: string;
  folder: string;
  url: string;
}

/** Los proyectos de CurseForge tienen id `cf:<número>`. */
export const isCf = (projectId: string) => projectId.startsWith("cf:");
/** Archivos sueltos (copiados a mano, sin Modrinth ni CurseForge): id `local:<tipo>:<archivo>`. */
export const isLocal = (projectId: string) => projectId.startsWith("local:");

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
  stage: "meta" | "download" | "loader" | "pack" | "import" | "extract" | "done";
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

export type ContentKind = "mod" | "resourcepack" | "shader" | "datapack";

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
  /** Data packs: carpeta del mundo (dentro de saves/). */
  world?: string;
  /** Lo apagó un cambio de versión (la versión de Minecraft de antes). */
  offByVersion?: string;
  /** Estaba apagado y un cambio de versión lo actualizó. */
  updatedOff?: boolean;
}

/** Un ítem en el plan de cambio de versión. */
export interface VChange {
  id: string;
  world: string | null;
  title: string;
  kind: ContentKind;
  from: string;
  to: string | null;
  toId: string | null;
  reason: string | null;
}
export interface VPlan {
  profileId: string;
  fromMc: string;
  toMc: string;
  downgrade: boolean;
  loader: string;
  loaderFrom: string | null;
  loaderTo: string | null;
  javaReset: number | null;
  javaNeeded: number;
  update: VChange[];
  reenable: VChange[];
  updatedOff: VChange[];
  maybeBroken: VChange[];
  disable: VChange[];
  keep: VChange[];
  worlds: number;
  worldsBytes: number;
  contentSig: string;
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
  /** Data packs: el mundo de la entrada. */
  world?: string;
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

export interface World {
  /** Carpeta dentro de saves/ (la que recibe Quick Play). */
  folder: string;
  name: string;
  /** ms desde 1970 */
  lastPlayed: number;
  mode: "survival" | "creative" | "adventure" | "spectator";
  hardcore: boolean;
  version: string | null;
  icon: boolean;
  /** Segundos jugados (estadísticas del mundo). */
  playSecs: number;
  /** Fijado en Quark. */
  pinned: boolean;
}

/** Copia de un mundo (`backups/<perfil>/<mundo>/<id>/`). */
export interface Backup {
  id: string;
  /** Carpeta del mundo en saves/. */
  world: string;
  worldName: string;
  createdMs: number;
  reason: "manual" | "auto";
  note: string | null;
  mcVersion: string;
  size: number;
}
/** Desde cuántas copias de un mismo mundo se avisa. */
export const BACKUP_WARN_AT = 5;

/** Servidor de la lista del juego (`servers.dat`). */
export interface SavedServer {
  name: string;
  address: string;
  /** `data:image/png;base64,…` que guardó el juego. */
  icon: string | null;
}

/** Un pedazo del MOTD con su estilo. */
export interface MotdSpan {
  text: string;
  color: string | null;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
}

export interface ServerStatus {
  motd: MotdSpan[];
  playersOnline: number;
  playersMax: number;
  version: string;
  protocol: number;
  icon: string | null;
  latencyMs: number;
}

export type ServerContent =
  | { kind: "modpack"; projectId: string; versionId: string; name: string; iconUrl: string | null }
  | { kind: "vanilla"; versions: string[]; recommended: string | null }
  | { kind: "unknown" };

/** Servidor de Modrinth. */
export interface ServerListing {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  iconUrl: string | null;
  categories: string[];
  address: string;
  content: ServerContent;
  /** Del último ping de Modrinth; null = no respondió. */
  playersOnline: number | null;
  playersMax: number | null;
  version: string | null;
  country: string | null;
}

export interface ServerListingPage {
  hits: ServerListing[];
  total: number;
  offset: number;
}

export interface WorldsView {
  worlds: World[];
  /** La versión permite entrar directo a un mundo; null = todavía no se sabe (sin instalar). */
  quickPlay: boolean | null;
}

export function worldIconUrl(profileId: string, folder: string): string {
  return `http://quark.localhost/world/${encodeURIComponent(profileId)}/${encodeURIComponent(folder)}`;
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
    patch: { name?: string; ramMb?: number; hue?: number; javaPreset?: JavaPreset; javaArgs?: string; javaSource?: JavaSource; javaMajor?: number; javaPath?: string; memGlobal?: boolean; javaGlobal?: boolean; pinned?: boolean },
  ) =>
    (await b).invoke<Profile>("update_profile", { id, ...patch }),
  aspectsGet: async (accountId: string) => (await b).invoke<AspectsView>("aspects_get", { accountId }),
  aspectCreate: async (accountId: string, a: { name: string; data: string; variant: string; capeId: string | null }) =>
    (await b).invoke<Aspect>("aspect_create", { accountId, ...a }),
  aspectUpdate: async (accountId: string, id: string, a: { name?: string; variant?: string; capeId?: string; clearCape?: boolean; data?: string }) =>
    (await b).invoke<Aspect>("aspect_update", { accountId, id, ...a }),
  aspectDuplicate: async (accountId: string, id: string) => (await b).invoke<Aspect>("aspect_duplicate", { accountId, id }),
  aspectDelete: async (accountId: string, id: string) => (await b).invoke<void>("aspect_delete", { accountId, id }),
  aspectApply: async (accountId: string, id: string) => (await b).invoke<AspectsView>("aspect_apply", { accountId, id }),
  settingsGet: async () => (await b).invoke<Settings>("settings_get"),
  settingsSet: async (patch: Partial<Settings>) => (await b).invoke<Settings>("settings_set", { patch }),
  storageUsage: async () => (await b).invoke<StorageUsage>("storage_usage"),
  storageClearCache: async () => (await b).invoke<number>("storage_clear_cache"),
  openDataDir: async () => (await b).invoke<void>("open_data_dir"),
  listMcIcons: async () => (await b).invoke<string[]>("list_mc_icons"),
  setProfileIcon: async (id: string, icon: string | null) => (await b).invoke<Profile>("set_profile_icon", { id, icon }),
  uploadProfileIcon: async (id: string, data: string) => (await b).invoke<Profile>("upload_profile_icon", { id, data }),
  deleteProfile: async (id: string, withBackups = false) => (await b).invoke<void>("delete_profile", { id, withBackups }),
  installProfile: async (id: string) => (await b).invoke<void>("install_profile", { id }),
  /** `world`: carpeta de saves/; `server`: dirección (entra directo). */
  launchProfile: async (id: string, world?: string, server?: string) => (await b).invoke<void>("launch_profile", { id, world: world ?? null, server: server ?? null }),
  worldsPin: async (profileId: string, folder: string, pinned: boolean) => (await b).invoke<void>("worlds_pin", { profileId, folder, pinned }),
  serversList: async (profileId: string) => (await b).invoke<SavedServer[]>("servers_list", { profileId }),
  serverAdd: async (profileId: string, name: string, address: string) => (await b).invoke<SavedServer[]>("server_add", { profileId, name, address }),
  serverRemove: async (profileId: string, address: string) => (await b).invoke<SavedServer[]>("server_remove", { profileId, address }),
  /** Con perfil, guarda el ícono en su lista. */
  serverPing: async (address: string, profileId?: string) => (await b).invoke<ServerStatus>("server_ping", { address, profileId: profileId ?? null }),
  serversSearch: async (query: string, offset = 0, filters: { categories?: string[]; version?: string | null } = {}) =>
    (await b).invoke<ServerListingPage>("servers_search", { query, offset, filters }),
  worldsList: async (profileId: string) => (await b).invoke<WorldsView>("worlds_list", { profileId }),
  openWorldsDir: async (profileId: string) => (await b).invoke<void>("open_worlds_dir", { profileId }),
  packsBackfill: async () => (await b).invoke<number>("packs_backfill"),
  versionChangePlan: async (profileId: string, toMc: string) => (await b).invoke<VPlan>("version_change_plan", { profileId, toMc }),
  versionChangeApply: async (plan: VPlan) => (await b).invoke<void>("version_change_apply", { plan }),
  backupsList: async (profileId: string) => (await b).invoke<Backup[]>("backups_list", { profileId }),
  backupCreate: async (profileId: string, world: string) => (await b).invoke<Backup>("backup_create", { profileId, world }),
  backupRestore: async (profileId: string, world: string, id: string, toProfile?: string) =>
    (await b).invoke<string>("backup_restore", { profileId, world, id, toProfile: toProfile ?? null }),
  backupDelete: async (profileId: string, world: string, id: string) => (await b).invoke<void>("backup_delete", { profileId, world, id }),
  openBackupDir: async (profileId: string, world: string, id: string) => (await b).invoke<void>("open_backup_dir", { profileId, world, id }),
  backupsClearOrphans: async () => (await b).invoke<number>("backups_clear_orphans"),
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
  modrinthBrowse: async (query: string, kind: ContentKind, offset = 0, filters: { categories?: string[]; version?: string | null; loader?: string | null } = {}, source: Source = "modrinth") =>
    (await b).invoke<SearchPage>("modrinth_browse", { query, kind, offset, filters, source }),
  /** Esta versión de Quark tiene key de CurseForge. */
  curseforgeAvailable: async () => (await b).invoke<boolean>("curseforge_available"),
  curseforgeCategories: async (kind: ContentKind | "modpack") => (await b).invoke<CfCategory[]>("curseforge_categories", { kind }),
  /** Mods de un modpack de CurseForge que faltan bajar a mano (toma solo los que estén en Descargas). */
  packMissing: async (profileId: string) => (await b).invoke<MissingFile[]>("pack_missing", { profileId }),
  /** Con qué versiones de Minecraft anda un proyecto, por cargador. */
  modrinthCompat: async (projectId: string) => (await b).invoke<Record<string, string[]>>("modrinth_compat", { projectId }),
  /** `world`: como data pack en ese mundo (carpeta dentro de saves/). */
  modrinthInstall: async (profileId: string, projectId: string, world: string | null = null) =>
    (await b).invoke<string[]>("modrinth_install", { profileId, projectId, world }),
  contentList: async (profileId: string) => (await b).invoke<ContentItem[]>("content_list", { profileId }),
  /** `world`: el mundo del data pack (uno puede estar en varios). */
  contentRemove: async (profileId: string, projectId: string, world: string | null = null) =>
    (await b).invoke<void>("content_remove", { profileId, projectId, world }),
  contentToggle: async (profileId: string, projectId: string, enabled: boolean, world: string | null = null) =>
    (await b).invoke<void>("content_toggle", { profileId, projectId, enabled, world }),
  contentVersions: async (profileId: string, projectId: string, all = false) =>
    (await b).invoke<VersionOpt[]>("content_versions", { profileId, projectId, all }),
  /** `strict`: si choca con lo instalado ahora, no se aplica y tira el motivo (actualizaciones).
   *  Sin `strict` (elegir a mano) se aplica igual y vuelve `warning`. */
  contentSetVersion: async (profileId: string, projectId: string, versionId: string, strict = false, world: string | null = null) =>
    (await b).invoke<SetResult>("content_set_version", { profileId, projectId, versionId, strict, world }),
  contentEnrich: async (profileId: string) => (await b).invoke<ContentItem[]>("content_enrich", { profileId }),
  /** Con caché en disco (6 h); `force` consulta Modrinth igual. */
  contentCheckUpdates: async (profileId: string, force = false) =>
    (await b).invoke<UpdateCheck>("content_check_updates", { profileId, force }),
  javaOptions: async (profileId: string) => (await b).invoke<JavaOptions>("java_options", { profileId }),
  openModrinth: async (projectId: string) => (await b).invoke<void>("open_modrinth", { projectId }),
  profileStats: async (profileId: string) => (await b).invoke<ProfileStats>("profile_stats", { profileId }),
  importScan: async () => (await b).invoke<ImportFound[]>("import_scan"),
  /** Diálogo para elegir la carpeta de otro launcher; null si se canceló. Queda recordada. */
  importPickFolder: async () => (await b).invoke<ImportFound[] | null>("import_pick_folder"),
  importSizes: async (gameDir: string) => (await b).invoke<ImportSizes>("import_sizes", { gameDir }),
  importProfile: async (gameDir: string, options: ImportOptions) => (await b).invoke<Profile>("import_profile", { gameDir, options }),
  modpackSearch: async (query: string, offset = 0, filters: PackFilters = {}, source: Source = "modrinth") => (await b).invoke<PackPage>("modpack_search", { query, offset, filters, source }),
  modpackDetail: async (projectId: string) => (await b).invoke<PackDetail>("modpack_detail", { projectId }),
  modpackSummary: async (projectId: string | null, versionId: string) => (await b).invoke<PackSummary>("modpack_summary", { projectId, versionId }),
  modpackFileSummary: async (data: string) => (await b).invoke<{ token: string; summary: PackSummary }>("modpack_file_summary", { data }),
  /** `server`: el servidor de ese modpack, que queda en la lista del juego del perfil nuevo. */
  modpackInstall: async (source: PackSource, server?: { name: string; address: string }) => (await b).invoke<Profile>("modpack_install", { source, server: server ?? null }),
  openUrl: async (url: string) => (await b).invoke<void>("open_url", { url }),
  listScreenshots: async (profileId: string) => (await b).invoke<Shot[]>("list_screenshots", { profileId }),
  openScreenshotsDir: async (profileId: string) => (await b).invoke<void>("open_screenshots_dir", { profileId }),
  on: async <T>(name: "install-progress" | "backup-progress" | "game-state" | "game-log" | "auth-step" | "open-log" | "accounts-changed", cb: (p: T) => void) =>
    (await b).listen<T>(name, cb),
};

/** Mods de shaders de Modrinth: sin uno, los shaders quedan instalados pero el juego no los usa.
 *  Iris anda en Fabric, Quilt y NeoForge; en Forge (y NeoForge viejo) está Oculus. */
export const IRIS_ID = "YL57xq9U";
export const OCULUS_ID = "GchcoXML";
export interface ShaderMod {
  id: string;
  name: string;
}
const SHADER_MODS: ShaderMod[] = [
  { id: IRIS_ID, name: "Iris" },
  { id: OCULUS_ID, name: "Oculus" },
];

/** "ok" si hay un mod de shaders activo, "off" si está instalado pero desactivado, "missing" si
 *  no hay. `id` = el que está instalado. */
export function irisState(items: Pick<ContentItem, "projectId" | "enabled">[]): "ok" | "off" | "missing" {
  const its = items.filter((i) => SHADER_MODS.some((m) => m.id === i.projectId));
  return its.some((i) => i.enabled) ? "ok" : its.length ? "off" : "missing";
}
/** El mod de shaders instalado (aunque esté apagado). */
export function shaderModInstalled(items: Pick<ContentItem, "projectId">[]): ShaderMod | null {
  return SHADER_MODS.find((m) => items.some((i) => i.projectId === m.id)) ?? null;
}

const shaderCompat = new Map<string, Promise<Record<string, string[]>>>();
/** El mod de shaders que sirve para la versión y el cargador del perfil (Iris primero; Oculus en
 *  Forge). null: no hay ninguno (Vanilla, o Forge más nuevo que 1.20.1). */
export async function shaderModFor(p: Pick<Profile, "loader" | "mcVersion">): Promise<ShaderMod | null> {
  if (p.loader === "vanilla") return null;
  const keys = p.loader === "quilt" ? ["quilt", "fabric"] : [p.loader];
  for (const m of SHADER_MODS) {
    if (!shaderCompat.has(m.id)) shaderCompat.set(m.id, api.modrinthCompat(m.id).catch((e) => { shaderCompat.delete(m.id); throw e; }));
    try {
      const c = await shaderCompat.get(m.id)!;
      if (keys.some((k) => (c[k] ?? []).includes(p.mcVersion))) return m;
    } catch {
      /* sin conexión: se prueba el siguiente */
    }
  }
  return null;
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

/** PNG de la skin de un aspecto (o de una capa) guardada por Quark. */
export function skinUrl(accountId: string, sha1: string): string {
  if (!inTauri) return skinMock.get(sha1) ?? mockSkin(sha1);
  return `http://quark.localhost/skin/${encodeURIComponent(accountId)}/${encodeURIComponent(sha1)}`;
}
export function capeUrl(accountId: string, capeId: string): string {
  if (!inTauri) return mockCape(capeId);
  return `http://quark.localhost/cape/${encodeURIComponent(accountId)}/${encodeURIComponent(capeId)}`;
}

/** Solo para npm run dev: skins subidas en el navegador (sha1 falso → data URL). */
export const skinMock = new Map<string, string>();

/** Solo para npm run dev: una skin de 64×64 de colores lisos según la semilla. */
function mockSkin(seed: string): string {
  if (typeof document === "undefined") return "";
  let h = 0;
  for (const c of seed) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const x = c.getContext("2d")!;
  const hue = h % 360;
  const fill = (col: string, r: number[][]) => { x.fillStyle = col; for (const [a, b, w, hh] of r) x.fillRect(a, b, w, hh); };
  fill("#c99a74", [[0, 8, 32, 8], [8, 0, 16, 8]]); // cabeza
  fill("#3b2a1e", [[8, 0, 8, 8], [0, 8, 32, 2], [40, 8, 32, 3]]); // pelo
  fill(`hsl(${hue} 60% 45%)`, [[16, 20, 24, 12], [20, 16, 16, 4], [40, 20, 16, 12], [44, 16, 8, 4], [32, 52, 16, 12], [36, 48, 8, 4]]); // remera y brazos
  fill("#2d3550", [[0, 20, 16, 12], [4, 16, 8, 4], [16, 52, 16, 12], [20, 48, 8, 4]]); // piernas
  fill("#ffffff", [[9, 11, 2, 1], [13, 11, 2, 1]]);
  fill("#26323d", [[10, 11, 1, 1], [14, 11, 1, 1]]);
  return c.toDataURL("image/png");
}

function mockCape(seed: string): string {
  if (typeof document === "undefined") return "";
  let h = 0;
  for (const ch of seed) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  const c = document.createElement("canvas");
  c.width = 64;
  c.height = 32;
  const x = c.getContext("2d")!;
  x.fillStyle = `hsl(${h % 360} 65% 40%)`;
  x.fillRect(0, 0, 22, 17);
  x.fillStyle = `hsl(${(h + 40) % 360} 70% 60%)`;
  x.fillRect(4, 5, 3, 3);
  return c.toDataURL("image/png");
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
