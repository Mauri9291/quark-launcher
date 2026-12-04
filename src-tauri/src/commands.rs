use std::process::Stdio;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::mc::{cfpack, curseforge, install, modrinth, servers, shots, launch, logxml, paths, profiles, version, worlds};
use crate::accounts;
use crate::auth::{self, Account, AccountStatus};
use crate::{AppState, Running};

type Res<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    // Toda la cadena de contexto, en una línea, en el idioma elegido.
    crate::i18n::localize(&format!("{e:#}"))
}

/// Un mensaje armado acá (en español) en el idioma elegido.
fn loc(s: String) -> String {
    crate::i18n::localize(&s)
}

const LOG_LIMIT: usize = 4000;
const MANIFEST_TTL: std::time::Duration = std::time::Duration::from_secs(600);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GameState {
    pub id: String,
    /// installing · launching · running · stopped
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
}

#[derive(Serialize, Clone)]
struct LogLine {
    id: String,
    line: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    data_dir: String,
    /// Solo en desarrollo: se puede jugar sin cuenta (mundo de un jugador).
    dev_offline: bool,
}

#[tauri::command]
pub fn app_info(state: State<AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        data_dir: paths::display(&state.paths.root),
        dev_offline: cfg!(debug_assertions),
    }
}

#[tauri::command]
pub async fn list_versions(state: State<'_, AppState>) -> Res<version::Manifest> {
    manifest(&state).await.map_err(err)
}

/// Manifest de Mojang, cacheado `MANIFEST_TTL`.
async fn manifest(state: &AppState) -> anyhow::Result<version::Manifest> {
    let mut cache = state.manifest.lock().await;
    if let Some((at, m)) = cache.as_ref() {
        if at.elapsed() < MANIFEST_TTL {
            return Ok(m.clone());
        }
    }
    let m = version::fetch_manifest(&state.http).await?;
    *cache = Some((std::time::Instant::now(), m.clone()));
    Ok(m)
}

/// Completa el número de versión de los perfiles de modpack viejos. Devuelve cuántos.
#[tauri::command]
pub async fn packs_backfill(state: State<'_, AppState>) -> Res<usize> {
    Ok(profiles::backfill_pack_numbers(&state.modrinth, &state.paths).await)
}

#[tauri::command]
pub fn list_profiles(state: State<AppState>) -> Vec<profiles::Profile> {
    profiles::list(&state.paths)
}

/// Versiones de Minecraft que tiene un cargador (para filtrar la lista al crear un perfil).
/// `None` = todas (Vanilla y Fabric no filtran).
#[tauri::command]
pub async fn loader_mc_versions(state: State<'_, AppState>, loader: String) -> Res<Option<Vec<String>>> {
    match loader.as_str() {
        "neoforge" => {
            let all = crate::mc::neoforge::all_versions(&state.http).await.map_err(err)?;
            Ok(Some(crate::mc::neoforge::mc_versions(&all)))
        }
        "forge" => {
            let promos = crate::mc::forge::promotions(&state.http).await.map_err(err)?;
            Ok(Some(crate::mc::forge::mc_versions(&promos)))
        }
        "quilt" => Ok(Some(crate::mc::quilt::mc_versions(&state.http).await.map_err(err)?)),
        _ => Ok(None),
    }
}

#[tauri::command]
pub async fn create_profile(state: State<'_, AppState>, name: String, mc_version: String, loader: Option<String>) -> Res<profiles::Profile> {
    let loader = loader.unwrap_or_else(|| "vanilla".into());
    let loader_version = crate::mc::loaders::latest(&state.http, &loader, &mc_version).await.map_err(err)?;
    profiles::create(&state.paths, &name, &mc_version, &loader, loader_version).map_err(err)
}

#[tauri::command]
pub fn update_profile(
    state: State<AppState>,
    id: String,
    name: Option<String>,
    ram_mb: Option<u32>,
    hue: Option<u16>,
    java_preset: Option<String>,
    java_args: Option<String>,
    java_source: Option<String>,
    // 0 = la que pide la versión de Minecraft
    java_major: Option<u32>,
    java_path: Option<String>,
    mem_global: Option<bool>,
    java_global: Option<bool>,
    pinned: Option<bool>,
) -> Res<profiles::Profile> {
    let mut p = profiles::get(&state.paths, &id).map_err(err)?;
    if let Some(v) = pinned {
        p.pinned = v;
    }
    if let Some(g) = mem_global {
        p.mem_global = g;
    }
    if let Some(g) = java_global {
        p.java_global = g;
    }
    if let Some(s) = java_source {
        if !crate::mc::jdks::SOURCES.contains(&s.as_str()) {
            return Err(loc(format!("Origen de Java desconocido: {s}")));
        }
        p.java_source = s;
    }
    if let Some(m) = java_major {
        p.java_major = (m != 0).then_some(m);
    }
    if let Some(path) = java_path {
        let path = path.trim().trim_matches('"').to_string();
        if crate::mc::jdks::inspect(std::path::Path::new(&path)).is_none() {
            return Err(loc(format!("No hay un Java que funcione en «{path}» (tiene que ser la ruta a java.exe)")));
        }
        p.java_path = Some(path);
    }
    if let Some(j) = java_preset {
        if !crate::mc::launch::JAVA_PRESETS.contains(&j.as_str()) {
            return Err(loc(format!("Perfil de Java desconocido: {j}")));
        }
        p.java_preset = j;
    }
    if let Some(a) = java_args {
        let a = a.replace(['\r', '\n'], " ").trim().to_string();
        crate::mc::launch::check_args(&a)?;
        p.java_args = a;
    }
    if let Some(n) = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
        p.name = n;
    }
    if let Some(r) = ram_mb {
        p.ram_mb = r.clamp(1024, 32768);
    }
    if let Some(h) = hue {
        p.hue = h % 360;
    }
    profiles::save(&state.paths, &p).map_err(err)?;
    Ok(p)
}

#[tauri::command]
pub fn settings_get(state: State<AppState>) -> crate::settings::Settings {
    state.settings.lock().unwrap().clone()
}

/// Cambia los ajustes generales que vengan en `patch` (mismos nombres que `Settings`, camelCase).
#[tauri::command]
pub fn settings_set(state: State<AppState>, patch: serde_json::Value) -> Res<crate::settings::Settings> {
    use crate::settings::{ON_LAUNCH, Settings};
    let mut cur = serde_json::to_value(state.settings.lock().unwrap().clone()).map_err(|e| e.to_string())?;
    let Some(obj) = patch.as_object() else { return Err(loc("Ajustes inválidos".into())) };
    for (k, v) in obj {
        // Las carpetas de Importar solo las suma el diálogo de elegir carpeta.
        if cur.get(k).is_none() || k == "importDirs" {
            return Err(loc(format!("Ajuste desconocido: {k}")));
        }
        cur[k] = v.clone();
    }
    let mut s: Settings = serde_json::from_value(cur).map_err(|e| loc(format!("Ajustes inválidos: {e}")))?;
    s.ram_mb = s.ram_mb.clamp(1024, 32768);
    if !crate::mc::jdks::SOURCES.contains(&s.java_source.as_str()) {
        return Err(loc(format!("Origen de Java desconocido: {}", s.java_source)));
    }
    if !crate::mc::launch::JAVA_PRESETS.contains(&s.java_preset.as_str()) {
        return Err(loc(format!("Perfil de Java desconocido: {}", s.java_preset)));
    }
    s.java_args = s.java_args.replace(['\r', '\n'], " ").trim().to_string();
    crate::mc::launch::check_args(&s.java_args)?;
    if !ON_LAUNCH.contains(&s.on_launch.as_str()) {
        return Err(loc(format!("Opción desconocida: {}", s.on_launch)));
    }
    s.accent_hue = s.accent_hue.map(|h| h % 360);
    if let Some(l) = &s.language {
        if l != "es" && l != "en" {
            return Err(loc(format!("Idioma desconocido: {l}")));
        }
    }
    crate::settings::save(&state.paths.root, &s).map_err(err)?;
    crate::i18n::set(s.language.as_deref().unwrap_or("es"));
    *state.settings.lock().unwrap() = s.clone();
    Ok(s)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaMajorOpt {
    major: u32,
    /// Versión exacta si ya la bajó Quark.
    downloaded: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaSourceOpt {
    source: &'static str,
    label: &'static str,
    majors: Vec<JavaMajorOpt>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaOptions {
    /// Versión grande que pide esta versión de Minecraft.
    required: u32,
    sources: Vec<JavaSourceOpt>,
    /// Javas encontrados en la PC.
    detected: Vec<crate::mc::jdks::Found>,
}

/// Qué Javas se pueden elegir para un perfil.
#[tauri::command]
pub async fn java_options(state: State<'_, AppState>, profile_id: String) -> Res<JavaOptions> {
    use crate::mc::jdks;
    let p = profiles::get(&state.paths, &profile_id).map_err(err)?;
    let version = crate::mc::install::load_version_json(&state.http, &state.paths, &p.mc_version).await.map_err(err)?;
    let required = crate::mc::java::required_major(&version);
    let sources = ["temurin", "zulu", "graalvm"]
        .into_iter()
        .map(|s| JavaSourceOpt {
            source: s,
            label: jdks::label(s),
            majors: jdks::majors(s).iter().map(|&m| JavaMajorOpt { major: m, downloaded: jdks::installed(&state.paths, s, m).map(|(_, v)| v) }).collect(),
        })
        .collect();
    let detected = tokio::task::spawn_blocking(jdks::detect).await.map_err(|e| e.to_string())?;
    Ok(JavaOptions { required, sources, detected })
}

/// Texturas de Minecraft disponibles para usar de icono (vacío si no hay ninguna versión bajada).
#[tauri::command]
pub async fn list_mc_icons(state: State<'_, AppState>) -> Res<Vec<String>> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || crate::mc::icons::ensure_cache(&paths).unwrap_or_default()).await.map_err(|e| e.to_string())
}

/// `icon`: `mc:<textura>`, `random` (otra al azar) o nada (la inicial).
#[tauri::command]
pub fn set_profile_icon(state: State<AppState>, id: String, icon: Option<String>) -> Res<profiles::Profile> {
    use crate::mc::icons;
    let mut p = profiles::get(&state.paths, &id).map_err(err)?;
    p.icon = match icon.as_deref() {
        None => None,
        Some("random") => {
            let mut used: Vec<String> = profiles::list(&state.paths).into_iter().filter_map(|o| o.icon).collect();
            used.extend(p.icon.clone());
            Some(icons::random_mc(&state.paths, &used))
        }
        Some(s) if s.strip_prefix("mc:").is_some_and(|n| icons::MC_ICONS.contains(&n)) => Some(s.to_string()),
        Some(_) => return Err(loc("Icono inválido".into())),
    };
    profiles::save(&state.paths, &p).map_err(err)?;
    Ok(p)
}

/// Imagen propia (PNG o JPG en base64): se recorta en cuadrado al centro.
#[tauri::command]
pub async fn upload_profile_icon(state: State<'_, AppState>, id: String, data: String) -> Res<profiles::Profile> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|_| loc("Imagen dañada".to_string()))?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(loc("La imagen pesa más de 20 MB".into()));
    }
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || {
        let mut p = profiles::get(&paths, &id)?;
        crate::mc::icons::save_custom(&paths, &id, &bytes)?;
        let n = p.icon.as_deref().and_then(|i| i.strip_prefix("custom:")).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        p.icon = Some(format!("custom:{}", n + 1));
        profiles::save(&paths, &p)?;
        Ok::<_, anyhow::Error>(p)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

#[tauri::command]
pub fn delete_profile(state: State<AppState>, id: String, with_backups: Option<bool>) -> Res<()> {
    if state.busy.lock().unwrap().contains(&id) {
        return Err(loc("El perfil está en uso: cerrá el juego primero".into()));
    }
    state.logs.lock().unwrap().remove(&id);
    profiles::delete(&state.paths, &id).map_err(err)?;
    if with_backups.unwrap_or(false) {
        crate::mc::backups::delete_all(&state.paths, &id).map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_logs(state: State<AppState>, id: String) -> Vec<String> {
    state.logs.lock().unwrap().get(&id).map(|l| l.iter().cloned().collect()).unwrap_or_default()
}

#[tauri::command]
pub fn running_profiles(state: State<AppState>) -> Vec<GameState> {
    state
        .running
        .lock()
        .unwrap()
        .iter()
        .map(|(id, r)| GameState { id: id.clone(), state: "running", code: None, error: None, started_ms: Some(r.started_ms) })
        .collect()
}

#[tauri::command]
pub fn open_game_dir(state: State<AppState>, id: String) -> Res<()> {
    let dir = state.paths.game_dir(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn stop_profile(state: State<AppState>, id: String) -> Res<()> {
    let mut running = state.running.lock().unwrap();
    let r = running.get_mut(&id).ok_or("El juego no está abierto")?;
    if let Some(tx) = r.kill.take() {
        let _ = tx.send(());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Instalar y lanzar (en segundo plano; el estado llega por eventos)
// ---------------------------------------------------------------------------

fn emit_state(app: &AppHandle, mut s: GameState) {
    s.error = s.error.map(|e| crate::i18n::localize(&e));
    let _ = app.emit("game-state", s);
}

fn push_log(app: &AppHandle, id: &str, line: String) {
    // Las líneas que arma Quark van en el idioma elegido; las del juego, como vienen.
    let line = if line.starts_with("[Quark]") { crate::i18n::localize(&line) } else { line };
    let state = app.state::<AppState>();
    {
        let mut logs = state.logs.lock().unwrap();
        let buf = logs.entry(id.to_string()).or_default();
        if buf.len() >= LOG_LIMIT {
            buf.pop_front();
        }
        buf.push_back(line.clone());
    }
    let _ = app.emit("game-log", LogLine { id: id.into(), line });
}

/// Contenido no se toca mientras el perfil instala o juega: un modpack a medio bajar todavía
/// escribe en `mods/` y `content.json`, y Java tiene los jars abiertos.
fn idle(state: &AppState, id: &str) -> Res<()> {
    if state.busy.lock().unwrap().contains(id) {
        return Err(loc("Esperá a que termine la instalación o cerrá el juego para cambiar el contenido".into()));
    }
    Ok(())
}

/// Toma el perfil para una tarea; falla si ya está ocupado.
fn claim(state: &AppState, id: &str) -> Res<()> {
    if !state.busy.lock().unwrap().insert(id.to_string()) {
        return Err(loc("Ese perfil ya está instalando o jugando".into()));
    }
    Ok(())
}

fn install_emitter(app: &AppHandle) -> install::Emit {
    // Como mucho ~8 eventos por segundo, salvo los cambios de etapa.
    let app = app.clone();
    let last = Arc::new(std::sync::Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(1)));
    Arc::new(move |ev: install::InstallEvent| {
        let done = ev.progress.files_total > 0 && ev.progress.files_done == ev.progress.files_total;
        if ev.stage == "download" && !done {
            let mut l = last.lock().unwrap();
            if l.elapsed() < std::time::Duration::from_millis(120) {
                return;
            }
            *l = std::time::Instant::now();
        }
        let _ = app.emit("install-progress", ev);
    })
}

async fn do_prepare(app: &AppHandle, id: &str) -> anyhow::Result<(profiles::Profile, install::Prepared)> {
    let state = app.state::<AppState>();
    let mut p = profiles::get(&state.paths, id)?;
    // Se instala con lo general donde el perfil lo hereda (el perfil guardado no cambia).
    let eff = crate::settings::effective(&p, &state.settings.lock().unwrap());
    let prep = install::prepare(&state.http, &state.paths, &eff, install_emitter(app)).await?;
    if !p.installed {
        p.installed = true;
        profiles::save(&state.paths, &p)?;
    }
    Ok((p, prep))
}

#[tauri::command]
pub async fn install_profile(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<()> {
    profiles::ensure_ready(&profiles::get(&state.paths, &id).map_err(err)?).map_err(err)?;
    claim(&state, &id)?;
    emit_state(&app, GameState { id: id.clone(), state: "installing", code: None, error: None, started_ms: None });
    let result = do_prepare(&app, &id).await;
    state.busy.lock().unwrap().remove(&id);
    let error = result.as_ref().err().map(|e| err_ref(e));
    emit_state(&app, GameState { id: id.clone(), state: "stopped", code: None, error: error.clone(), started_ms: None });
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn err_ref(e: &anyhow::Error) -> String {
    crate::i18n::localize(&format!("{e:#}"))
}

#[tauri::command]
pub async fn launch_profile(app: AppHandle, state: State<'_, AppState>, id: String, world: Option<String>, server: Option<String>) -> Res<()> {
    profiles::ensure_ready(&profiles::get(&state.paths, &id).map_err(err)?).map_err(err)?;
    // Entrar directo a un mundo (Quick Play): tiene que ser una carpeta de saves/ que exista.
    if let Some(w) = &world {
        if !worlds::exists(&state.paths, &id, w) {
            return Err(loc("Ese mundo ya no existe".into()));
        }
    }
    if server.as_deref().is_some_and(|a| !servers::valid_address(a)) {
        return Err(loc("Esa dirección no parece la de un servidor".into()));
    }
    let target = match (world, server) {
        (Some(w), _) => Some(Join::World(w)),
        (None, Some(a)) => Some(Join::Server(a)),
        _ => None,
    };
    let dev = cfg!(debug_assertions);
    // Cuenta real si hay; en desarrollo, sin cuenta mientras no haya una lista para jugar.
    let (auth, note) = match resolve_auth(&state).await {
        Ok(Some(a)) => (a, None),
        Ok(None) if dev => (launch::Auth::offline_dev("Player"), Some("sin cuenta (modo desarrollo)".to_string())),
        Ok(None) => return Err(loc("Iniciá sesión con tu cuenta de Microsoft para jugar".into())),
        Err(e) if dev => (launch::Auth::offline_dev("Player"), Some(format!("sin cuenta (modo desarrollo): {}", err_ref(&e)))),
        Err(e) => return Err(err_ref(&e)),
    };
    claim(&state, &id)?;
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = run_game(&app2, &id, auth, note, target).await {
            let msg = err_ref(&e);
            push_log(&app2, &id, format!("[Quark] {msg}"));
            emit_state(&app2, GameState { id: id.clone(), state: "stopped", code: None, error: Some(msg), started_ms: None });
        }
        let state = app2.state::<AppState>();
        state.busy.lock().unwrap().remove(&id);
        state.running.lock().unwrap().remove(&id);
    });
    Ok(())
}

/// Adónde entrar directo al abrir el juego.
enum Join {
    World(String),
    Server(String),
}

async fn run_game(app: &AppHandle, id: &str, auth: launch::Auth, note: Option<String>, target: Option<Join>) -> anyhow::Result<()> {
    let state = app.state::<AppState>();
    state.logs.lock().unwrap().remove(id);
    emit_state(app, GameState { id: id.into(), state: "installing", code: None, error: None, started_ms: None });
    let (mut profile, prep) = do_prepare(app, id).await?;

    emit_state(app, GameState { id: id.into(), state: "launching", code: None, error: None, started_ms: None });
    // Lo general se aplica solo para lanzar; lo que se guarda después es el perfil propio.
    let eff = crate::settings::effective(&profile, &state.settings.lock().unwrap());
    let mut cmd = launch::build(&state.paths, &eff, &prep, &auth);
    match target {
        Some(Join::World(w)) if worlds::quick_play_supported(&prep.version) => {
            push_log(app, id, format!("[Quark] Entrando directo al mundo «{w}»"));
            cmd.args.extend(["--quickPlaySingleplayer".to_string(), w]);
        }
        Some(Join::World(_)) => push_log(app, id, format!("[Quark] Minecraft {} no permite entrar directo a un mundo (desde 1.20): abre en el menú", eff.mc_version)),
        Some(Join::Server(a)) => {
            push_log(app, id, format!("[Quark] Entrando directo al servidor {a}"));
            cmd.args.extend(servers::join_args(&prep.version, &a));
        }
        None => {}
    }
    push_log(app, id, format!("[Quark] Java: {}", cmd.java.display()));
    let who = note.unwrap_or_else(|| format!("cuenta {}", auth.name));
    let general = |g: bool| if g { " (general)" } else { "" };
    push_log(app, id, format!("[Quark] Minecraft {} · {} MB de RAM{} · {who}", eff.mc_version, eff.ram_mb, general(eff.mem_global)));
    push_log(app, id, format!("[Quark] Arranque de Java «{}»{}: {}", eff.java_preset, general(eff.java_global), launch::java_flags(&eff).join(" ")));

    let (on_launch, open_log) = {
        let s = state.settings.lock().unwrap();
        (s.on_launch.clone(), s.open_log_on_crash)
    };
    // Con otra instalación o juego en curso, "cerrarse" lo cortaría: se minimiza en su lugar.
    let others = state.busy.lock().unwrap().iter().any(|b| b != id) || state.running.lock().unwrap().keys().any(|k| k != id);
    let on_launch = launch_behaviour(&on_launch, others).to_string();

    // "Cerrarse": el juego arranca suelto (sin registro ni tiempo jugado) y Quark se cierra.
    if on_launch == "close" {
        let mut c = std::process::Command::new(&cmd.java);
        c.args(&cmd.args).current_dir(&cmd.cwd).stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: sobrevive a Quark.
            c.creation_flags(0x0800_0000 | 0x0000_0008 | 0x0000_0200);
        }
        c.spawn().map_err(|e| anyhow::anyhow!("No se pudo abrir Java ({}): {e}", cmd.java.display()))?;
        profile.last_played = Some(profiles::now_ms());
        let _ = profiles::save(&state.paths, &profile);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            app.exit(0);
        });
        return Ok(());
    }

    let mut child = {
        let mut c = tokio::process::Command::new(&cmd.java);
        c.args(&cmd.args).current_dir(&cmd.cwd).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
        #[cfg(windows)]
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        c.spawn().map_err(|e| anyhow::anyhow!("No se pudo abrir Java ({}): {e}", cmd.java.display()))?
    };

    let started = profiles::now_ms();
    let (kill_tx, kill_rx) = tokio::sync::oneshot::channel();
    state.running.lock().unwrap().insert(id.into(), Running { started_ms: started, kill: Some(kill_tx) });
    profile.last_played = Some(started);
    let _ = profiles::save(&state.paths, &profile);
    emit_state(app, GameState { id: id.into(), state: "running", code: None, error: None, started_ms: Some(started) });
    if on_launch == "minimize" {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.minimize();
        }
    }

    for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
                   child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>)]
        .into_iter()
        .flatten()
    {
        let (app, id) = (app.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            // Por bytes y con from_utf8_lossy: con `lines()` un byte que no es UTF-8 (un "©" en
            // Cp1252 de un mod) cortaba el bucle, nadie vaciaba más el pipe y, al llenarse,
            // Java quedaba bloqueado escribiendo: el juego se congelaba.
            let mut lines = BufReader::new(stream).split(b'\n');
            let mut xml = logxml::LogXml::default();
            while let Ok(Some(raw)) = lines.next_segment().await {
                let line = String::from_utf8_lossy(&raw);
                for l in xml.push(line.trim_end_matches('\r')) {
                    push_log(&app, &id, l);
                }
            }
        });
    }

    let (status, killed) = tokio::select! {
        s = child.wait() => (s?, false),
        _ = kill_rx => {
            push_log(app, id, "[Quark] Cerrando el juego…".into());
            let _ = child.kill().await;
            (child.wait().await?, true)
        }
    };

    // Tiempo jugado
    let secs = profiles::now_ms().saturating_sub(started) / 1000;
    if let Ok(mut p) = profiles::get(&state.paths, id) {
        p.played_secs += secs;
        let _ = profiles::save(&state.paths, &p);
    }
    crate::mc::stats::record(&state.paths, id, started, secs);
    let code = status.code();
    push_log(app, id, format!("[Quark] El juego se cerró (código {})", code.map(|c| c.to_string()).unwrap_or("?".into())));
    let (incompatible, bad_jvm, broken_mod) = state.logs.lock().unwrap().get(id).map_or((false, false, None), |l| {
        (
            l.iter().any(|x| x.contains("Incompatible mods found") || x.contains("are incompatible with the game")),
            l.iter().any(|x| {
                x.contains("Unrecognized VM option")
                    || x.contains("Could not create the Java Virtual Machine")
                    || x.contains("Error occurred during initialization of VM")
            }),
            l.iter().find_map(|x| broken_mod_in(x)),
        )
    });
    let error = match code {
        _ if killed => None,
        // Un mod que choca con otro al arrancar (mixins): no figura en ningún metadato.
        Some(c) if c != 0 && broken_mod.is_some() => Some(format!(
            "El mod «{}» no pudo cargar: suele pasar cuando choca con otro mod que toca lo mismo. \
             Desactivalo (o el otro) en Contenido; en el registro está el detalle.",
            broken_mod.unwrap_or_default()
        )),
        _ if bad_jvm => Some(
            "Java no arrancó por los argumentos del perfil. En el registro dice cuál: corregilo en Ajustes → Java, \
             o volvé al arranque Equilibrado sin argumentos propios."
                .to_string(),
        ),
        _ if incompatible => Some(
            "Fabric encontró mods incompatibles entre sí o con esta versión de Minecraft. En el registro dice cuál cambiar: \
             elegí otra versión desde Contenido."
                .to_string(),
        ),
        Some(0) | None => None,
        Some(c) => Some(format!("Minecraft se cerró con un error (código {c}). Mirá el registro.")),
    };
    let crashed = error.is_some();
    emit_state(app, GameState { id: id.into(), state: "stopped", code, error, started_ms: None });
    // Volver a Quark al cerrar el último juego, si se había minimizado.
    if on_launch == "minimize" && state.running.lock().unwrap().keys().all(|k| k == id) {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
    if crashed && open_log {
        let _ = app.emit("open-log", id);
    }
    Ok(())
}

#[tauri::command]
pub async fn storage_usage(state: State<'_, AppState>) -> Res<crate::mc::storage::Usage> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || crate::mc::storage::usage(&paths)).await.map_err(|e| e.to_string())
}

/// Borra las cachés y los Java que no usa ningún perfil (ni lo general). Devuelve los bytes liberados.
#[tauri::command]
pub async fn storage_clear_cache(state: State<'_, AppState>) -> Res<u64> {
    let paths = state.paths.clone();
    let settings = state.settings.lock().unwrap().clone();
    if !state.busy.lock().unwrap().is_empty() || !state.running.lock().unwrap().is_empty() {
        return Err(loc("Esperá a que termine lo que se está instalando o jugando.".into()));
    }
    tokio::task::spawn_blocking(move || {
        let profiles: Vec<profiles::Profile> = profiles::list(&paths).iter().map(|p| crate::settings::effective(p, &settings)).collect();
        let keep = crate::mc::storage::runtimes_in_use(&paths, &profiles);
        crate::mc::storage::clear_cache(&paths, &keep)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_data_dir(state: State<AppState>) -> Res<()> {
    open::that_detached(&state.paths.root).map_err(|e| e.to_string())
}

/// Qué hace Quark al abrir el juego, según el ajuste y si hay otra cosa en curso.
fn launch_behaviour(setting: &str, others_busy: bool) -> &str {
    if setting == "close" && others_busy { "minimize" } else { setting }
}

/// Id del mod que rompió el arranque, si la línea del registro lo dice:
/// "Mixin apply for mod particlerain failed…" o "…provided by 'c2me' at…".
fn broken_mod_in(line: &str) -> Option<String> {
    let id = if let Some(rest) = line.split("Mixin apply for mod ").nth(1) {
        rest.split_whitespace().next()?
    } else if line.contains("Could not execute entrypoint") {
        line.split("provided by '").nth(1)?.split('\'').next()?
    } else {
        return None;
    };
    (!id.is_empty()).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn cerrarse_no_corta_otra_cosa() {
        use super::launch_behaviour;
        assert_eq!(launch_behaviour("close", false), "close");
        assert_eq!(launch_behaviour("close", true), "minimize");
        assert_eq!(launch_behaviour("stay", true), "stay");
        assert_eq!(launch_behaviour("minimize", false), "minimize");
    }

    #[test]
    fn mod_roto_en_el_registro() {
        use super::broken_mod_in;
        assert_eq!(broken_mod_in("[Render thread/ERROR]: Mixin apply for mod particlerain failed particlerain.mixins.json:x").as_deref(), Some("particlerain"));
        assert_eq!(
            broken_mod_in("FormattedException: java.lang.RuntimeException: Could not execute entrypoint stage 'preLaunch' due to errors, provided by 'c2me' at 'x'!").as_deref(),
            Some("c2me")
        );
        assert_eq!(broken_mod_in("[main/INFO]: Loading 175 mods:"), None);
    }
}

// ---------------------------------------------------------------------------
// Cuenta de Microsoft
// ---------------------------------------------------------------------------

fn auth_from(a: &Account, s: &auth::McSession) -> launch::Auth {
    launch::Auth {
        name: a.display_name().to_string(),
        uuid: a.mc_uuid.clone().unwrap_or_default(),
        token: s.token.clone(),
        xuid: a.xuid.clone(),
        user_type: "msa".into(),
        client_id: auth::CLIENT_ID.into(),
    }
}

/// Lista de cuentas para la UI.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsView {
    pub active: Option<String>,
    pub accounts: Vec<Account>,
}

fn view_of(f: &accounts::AccountsFile) -> AccountsView {
    AccountsView { active: f.active.clone(), accounts: f.accounts.clone() }
}

/// Guarda una cuenta recién consultada (agrega o actualiza, la deja activa). Si cambió de id
/// (XUID → UUID al aprobar Mojang), mueve su refresh, su carpeta y su sesión en memoria.
async fn store_account(state: &AppState, acc: Account, refresh: Option<&str>, sess: Option<auth::McSession>, mode: Store<'_>) -> anyhow::Result<AccountsView> {
    let root = &state.paths.root;
    // Una sola escritura de accounts.json a la vez (login, renovación, cambiar, cerrar sesión).
    let _guard = state.accounts_lock.lock().await;
    let mut f = accounts::load(root);
    let id = accounts::final_id(&acc);
    if let Store::Refresh(was) = mode {
        // Se cerró la sesión (o se borró) mientras se renovaba: no revivirla, y que no quede el
        // refresh que Microsoft acaba de rotar.
        if !f.accounts.iter().any(|a| a.id == was || a.xuid == acc.xuid) {
            let _ = accounts::delete_refresh(was);
            let _ = accounts::delete_refresh(&id);
            state.session.lock().await.remove(was);
            anyhow::bail!("No existe esa cuenta");
        }
    }
    let renamed = accounts::upsert(&mut f, acc, matches!(mode, Store::Login));
    // upsert puede conservar el UUID conocido: el id final es el que quedó guardado.
    let id = f.accounts.iter().find(|a| a.id == id || renamed.as_ref().is_some_and(|(_, n)| *n == a.id)).map(|a| a.id.clone()).unwrap_or(id);
    if let Some((old, new)) = &renamed {
        accounts::rename_refresh(old, new)?;
        accounts::rename_dir(root, old, new);
        state.session.lock().await.remove(old);
    }
    if let Some(r) = refresh {
        accounts::save_refresh(&id, r)?;
    }
    accounts::save(root, &f)?;
    {
        let mut sessions = state.session.lock().await;
        match sess {
            Some(s) => {
                sessions.insert(id, s);
            }
            None => {
                sessions.remove(&id);
            }
        }
    }
    let view = view_of(&f);
    // La UI se entera aunque el cambio venga de un lanzamiento o de Tu personaje (id nuevo, etc.).
    let _ = state.handle.emit("accounts-changed", &view);
    Ok(view)
}

#[derive(Clone, Copy)]
enum Store<'a> {
    /// Login nuevo: agrega y deja activa.
    Login,
    /// Renovación de una cuenta guardada (`id`): solo si sigue existiendo; no cambia la activa.
    Refresh(&'a str),
}

/// Cuenta y token de Minecraft vigente para `id`. Renueva con el refresh guardado si el token
/// en memoria vence en menos de 10 minutos. Falla si la cuenta no puede jugar.
pub(crate) async fn session_for(state: &AppState, id: &str) -> anyhow::Result<(Account, auth::McSession)> {
    let f = accounts::load(&state.paths.root);
    let acc = f.accounts.iter().find(|a| a.id == id).cloned().ok_or_else(|| anyhow::anyhow!("No existe esa cuenta"))?;
    if acc.status == AccountStatus::Ready {
        if let Some(s) = state.session.lock().await.get(id) {
            if s.expires_at > std::time::Instant::now() + std::time::Duration::from_secs(600) {
                return Ok((acc, s.clone()));
            }
        }
    }
    let ms = auth::refresh_microsoft(&state.http, id).await?;
    let (acc, sess) = auth::chain(&state.http, &ms, &|_| {}).await?;
    let name = acc.gamertag.clone();
    let status = acc.status.clone();
    let xuid = acc.xuid.clone();
    store_account(state, acc, None, sess.clone(), Store::Refresh(id)).await?;
    match (status, sess) {
        (AccountStatus::Ready, Some(s)) => {
            let acc = accounts::load(&state.paths.root).accounts.into_iter().find(|a| a.xuid == xuid).ok_or_else(|| anyhow::anyhow!("No existe esa cuenta"))?;
            Ok((acc, s))
        }
        (AccountStatus::NoGame, _) => anyhow::bail!("La cuenta {name} no tiene Minecraft: Java Edition"),
        _ => Err(auth::MojangPending.into()),
    }
}

/// Token de Minecraft de la cuenta activa, listo para lanzar. `None` si no hay cuenta.
async fn resolve_auth(state: &AppState) -> anyhow::Result<Option<launch::Auth>> {
    let f = accounts::load(&state.paths.root);
    let Some(id) = f.active.clone() else { return Ok(None) };
    let (acc, s) = session_for(state, &id).await?;
    Ok(Some(auth_from(&acc, &s)))
}

// ---------------------------------------------------------------------------
// Aspectos (skins y capas)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AspectsView {
    pub aspects: Vec<crate::skins::Aspect>,
    /// El aspecto que coincide con lo puesto en Minecraft.
    pub in_use: Option<String>,
    pub capes: Vec<crate::skins::Cape>,
    /// Se pudo consultar a Minecraft (si no, solo lo guardado y "Usar" apagado).
    pub online: bool,
    pub error: Option<String>,
}

/// Actualiza la cara de la cuenta (skin puesta) en `accounts.json`.
fn set_skin_url(state: &AppState, account_id: &str, url: &str) {
    let mut f = accounts::load(&state.paths.root);
    if let Some(a) = f.accounts.iter_mut().find(|a| a.id == account_id) {
        if a.skin_url.as_deref() != Some(url) && !url.is_empty() {
            a.skin_url = Some(url.into());
            let _ = accounts::save(&state.paths.root, &f);
        }
    }
}

/// `fresh`: consultar a Mojang aunque haya algo en la caché (después de "Usar").
async fn aspects_view(state: &AppState, account_id: &str, fresh: bool) -> AspectsView {
    let root = &state.paths.root;
    let now = std::time::Instant::now();
    let cached = if fresh { None } else { state.remote_cache.lock().unwrap().get(account_id, now) };
    let remote = match cached {
        Some(r) => Ok(r),
        None => async {
            let (_, s) = session_for(state, account_id).await?;
            let r = crate::skins::remote(&state.http, &s.token, root, account_id).await?;
            state.remote_cache.lock().unwrap().put(account_id, r.clone(), now);
            anyhow::Ok(r)
        }
        .await,
    };
    match remote {
        Ok(r) => {
            let _ = crate::skins::import_unknown(root, account_id, &r);
            set_skin_url(state, account_id, &r.skin_url);
            let aspects = crate::skins::list(root, account_id);
            let in_use = crate::skins::in_use(root, account_id, &aspects, &r).map(|a| a.id.clone());
            AspectsView { aspects, in_use, capes: r.capes, online: true, error: None }
        }
        Err(e) => AspectsView {
            aspects: crate::skins::list(root, account_id),
            in_use: None,
            capes: crate::skins::cached_capes(root, account_id),
            online: false,
            error: Some(crate::i18n::localize(&format!("{e:#}"))),
        },
    }
}

fn decode_png(data: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    if data.len() > 400 * 1024 {
        return Err(loc("La skin pesa más de 256 KB: no parece una skin de Minecraft".into()));
    }
    base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|_| loc("Imagen dañada".to_string()))
}

fn known_account(state: &AppState, id: &str) -> Res<()> {
    if accounts::valid_id(id) && accounts::load(&state.paths.root).accounts.iter().any(|a| a.id == id) {
        Ok(())
    } else {
        Err(loc("No existe esa cuenta".into()))
    }
}

#[tauri::command]
pub async fn aspects_get(state: State<'_, AppState>, account_id: String) -> Res<AspectsView> {
    known_account(&state, &account_id)?;
    Ok(aspects_view(&state, &account_id, false).await)
}

#[tauri::command]
pub async fn aspect_create(state: State<'_, AppState>, account_id: String, name: String, data: String, variant: String, cape_id: Option<String>) -> Res<crate::skins::Aspect> {
    known_account(&state, &account_id)?;
    let png = decode_png(&data)?;
    crate::skins::create(&state.paths.root, &account_id, &name, &png, &variant, cape_id).map_err(err)
}

/// `cape_id` con `clear_cape = true` saca la capa del aspecto; sin `cape_id` ni `clear_cape`, no se toca.
#[tauri::command]
pub async fn aspect_update(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
    name: Option<String>,
    variant: Option<String>,
    cape_id: Option<String>,
    clear_cape: Option<bool>,
    data: Option<String>,
) -> Res<crate::skins::Aspect> {
    known_account(&state, &account_id)?;
    let png = data.map(|d| decode_png(&d)).transpose()?;
    let cape = if clear_cape == Some(true) { Some(None) } else { cape_id.map(Some) };
    let patch = crate::skins::AspectPatch { name, variant, cape_id: cape };
    crate::skins::update(&state.paths.root, &account_id, &id, patch, png.as_deref()).map_err(err)
}

#[tauri::command]
pub fn aspect_duplicate(state: State<AppState>, account_id: String, id: String) -> Res<crate::skins::Aspect> {
    known_account(&state, &account_id)?;
    crate::skins::duplicate(&state.paths.root, &account_id, &id).map_err(err)
}

#[tauri::command]
pub fn aspect_delete(state: State<AppState>, account_id: String, id: String) -> Res<()> {
    known_account(&state, &account_id)?;
    crate::skins::delete(&state.paths.root, &account_id, &id).map_err(err)
}

/// Pone el aspecto en Minecraft y devuelve el estado nuevo.
#[tauri::command]
pub async fn aspect_apply(state: State<'_, AppState>, account_id: String, id: String) -> Res<AspectsView> {
    known_account(&state, &account_id)?;
    let (_, s) = session_for(&state, &account_id).await.map_err(err)?;
    let r = crate::skins::apply(&state.http, &s.token, &state.paths.root, &account_id, &id).await;
    // Lo puesto pudo cambiar (aunque haya fallado a mitad: skin sí, capa no): la caché vieja
    // ya no sirve.
    state.remote_cache.lock().unwrap().forget(&account_id);
    let r = r.map_err(err)?;
    set_skin_url(&state, &account_id, &r.skin_url);
    Ok(aspects_view(&state, &account_id, true).await)
}

#[tauri::command]
pub fn accounts_get(state: State<AppState>) -> AccountsView {
    view_of(&accounts::load(&state.paths.root))
}

/// Login nuevo: agrega la cuenta (o la actualiza si ya estaba) y la deja activa.
#[tauri::command]
pub async fn account_login(app: AppHandle, state: State<'_, AppState>) -> Res<AccountsView> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    {
        let mut c = state.login_cancel.lock().unwrap();
        if let Some(old) = c.take() {
            let _ = old.send(()); // un login a la vez: el nuevo reemplaza al anterior
        }
        *c = Some(tx);
    }
    let app2 = app.clone();
    let on_step = move |s: auth::Step| {
        let _ = app2.emit("auth-step", s);
    };
    let result = async {
        let ms = auth::login_microsoft(&state.http, rx, &on_step).await?;
        let (acc, sess) = auth::chain(&state.http, &ms.access, &on_step).await?;
        store_account(&state, acc, ms.refresh.as_deref(), sess, Store::Login).await
    }
    .await;
    state.login_cancel.lock().unwrap().take();
    result.map_err(err)
}

#[tauri::command]
pub fn account_cancel(state: State<AppState>) {
    if let Some(tx) = state.login_cancel.lock().unwrap().take() {
        let _ = tx.send(());
    }
}

/// Pasa a jugar con otra cuenta. No afecta a un juego que ya está abierto.
#[tauri::command]
pub async fn account_switch(state: State<'_, AppState>, id: String) -> Res<AccountsView> {
    let _guard = state.accounts_lock.lock().await;
    let mut f = accounts::load(&state.paths.root);
    if !f.accounts.iter().any(|a| a.id == id) {
        return Err(loc("No existe esa cuenta".into()));
    }
    f.active = Some(id);
    accounts::save(&state.paths.root, &f).map_err(err)?;
    Ok(view_of(&f))
}

/// Vuelve a consultar Xbox y Minecraft con la sesión guardada (por ejemplo, para ver si Mojang ya aprobó).
#[tauri::command]
pub async fn account_refresh(state: State<'_, AppState>, id: String) -> Res<AccountsView> {
    if !accounts::valid_id(&id) {
        return Err(loc("No existe esa cuenta".into()));
    }
    let ms = auth::refresh_microsoft(&state.http, &id).await.map_err(err)?;
    let (acc, sess) = auth::chain(&state.http, &ms, &|_| {}).await.map_err(err)?;
    store_account(&state, acc, None, sess, Store::Refresh(&id)).await.map_err(err)
}

/// Cierra la sesión de una cuenta: la saca de la lista y borra su refresh, su sesión en memoria
/// y su carpeta (aspectos guardados).
#[tauri::command]
pub async fn account_logout(state: State<'_, AppState>, id: String) -> Res<AccountsView> {
    let root = &state.paths.root;
    // El id se usa como carpeta: nada de vacíos ni "..".
    if !accounts::valid_id(&id) {
        return Err(loc("No existe esa cuenta".into()));
    }
    let _guard = state.accounts_lock.lock().await;
    state.session.lock().await.remove(&id);
    state.remote_cache.lock().unwrap().forget(&id);
    accounts::delete_refresh(&id).map_err(err)?;
    // Si quedó la entrada de antes de las cuentas múltiples, también se va.
    accounts::delete_legacy_refresh();
    let mut f = accounts::load(root);
    accounts::remove(&mut f, &id);
    accounts::save(root, &f).map_err(err)?;
    let _ = std::fs::remove_dir_all(accounts::dir(root, &id));
    Ok(view_of(&f))
}

// ---------------------------------------------------------------------------
// Modrinth y contenido de los perfiles
// ---------------------------------------------------------------------------

/// Explorar: buscar sin perfil, con filtros.
#[tauri::command]
pub async fn modrinth_browse(state: State<'_, AppState>, query: String, kind: String, offset: Option<u64>, filters: Option<modrinth::BrowseFilters>, source: Option<String>) -> Res<modrinth::SearchPage> {
    let f = filters.unwrap_or_default();
    if source.as_deref() == Some("curseforge") {
        return curseforge::browse(&state.modrinth_cache, &query, &kind, offset.unwrap_or(0), &f).await.map_err(err);
    }
    modrinth::browse(&state.modrinth, &state.modrinth_cache, &query, &kind, offset.unwrap_or(0), &f).await.map_err(err)
}

/// Hay key de CurseForge en esta versión.
#[tauri::command]
pub fn curseforge_available() -> bool {
    curseforge::available()
}

/// Categorías de CurseForge de un tipo (para los filtros de Explorar).
#[tauri::command]
pub async fn curseforge_categories(state: State<'_, AppState>, kind: String) -> Res<Vec<curseforge::Category>> {
    curseforge::categories(&state.modrinth_cache, &kind).await.map_err(err)
}

/// Con qué versiones y cargadores anda un proyecto (para elegir dónde instalarlo).
#[tauri::command]
pub async fn modrinth_compat(state: State<'_, AppState>, project_id: String) -> Res<std::collections::HashMap<String, Vec<String>>> {
    if curseforge::is_cf(&project_id) {
        return curseforge::compat(&state.modrinth_cache, &project_id).await.map_err(err);
    }
    modrinth::compat(&state.modrinth, &state.modrinth_cache, &project_id).await.map_err(err)
}

#[tauri::command]
pub async fn modrinth_install(state: State<'_, AppState>, profile_id: String, project_id: String, world: Option<String>) -> Res<Vec<String>> {
    idle(&state, &profile_id)?;
    if curseforge::is_cf(&project_id) {
        return curseforge::install(&state.paths, &profile_id, &project_id, world.as_deref()).await.map_err(err);
    }
    modrinth::install(&state.modrinth, &state.paths, &profile_id, &project_id, world.as_deref()).await.map_err(err)
}

#[tauri::command]
pub fn content_list(state: State<AppState>, profile_id: String) -> Vec<modrinth::Item> {
    // El registro y los archivos sueltos (copiados a mano, de otro lado): todo lo que hay.
    crate::mc::local::list_all(&state.paths, &profile_id)
}

#[tauri::command]
pub fn content_remove(state: State<AppState>, profile_id: String, project_id: String, world: Option<String>) -> Res<()> {
    idle(&state, &profile_id)?;
    if crate::mc::local::is_local(&project_id) {
        return crate::mc::local::remove(&state.paths, &profile_id, &project_id, world.as_deref()).map_err(err);
    }
    modrinth::remove(&state.paths, &profile_id, &project_id, world.as_deref()).map_err(err)
}

#[tauri::command]
pub fn content_toggle(state: State<AppState>, profile_id: String, project_id: String, enabled: bool, world: Option<String>) -> Res<()> {
    idle(&state, &profile_id)?;
    if crate::mc::local::is_local(&project_id) {
        return crate::mc::local::toggle(&state.paths, &profile_id, &project_id, world.as_deref(), enabled).map_err(err);
    }
    modrinth::toggle(&state.paths, &profile_id, &project_id, world.as_deref(), enabled).map_err(err)
}

#[tauri::command]
pub async fn content_versions(state: State<'_, AppState>, profile_id: String, project_id: String, all: Option<bool>) -> Res<Vec<modrinth::VersionOpt>> {
    if curseforge::is_cf(&project_id) {
        return curseforge::versions(&state.paths, &profile_id, &project_id, all.unwrap_or(false)).await.map_err(err);
    }
    modrinth::versions(&state.modrinth, &state.paths, &profile_id, &project_id, all.unwrap_or(false)).await.map_err(err)
}

#[tauri::command]
pub async fn content_enrich(state: State<'_, AppState>, profile_id: String) -> Res<Vec<modrinth::Item>> {
    // Lo copiado a mano o importado que todavía no está en Contenido. Sin conexión no frena.
    let _ = modrinth::adopt(&state.modrinth, &state.paths, &profile_id).await;
    let mut items = modrinth::enrich(&state.modrinth, &state.paths, &profile_id).await.map_err(err)?;
    // Lo que ni Modrinth ni CurseForge reconocen: suelto, con lo que diga el archivo.
    let extra = crate::mc::local::scan(&state.paths, &profile_id, &items);
    items.extend(extra);
    Ok(items)
}

#[tauri::command]
pub async fn content_set_version(
    state: State<'_, AppState>,
    profile_id: String,
    project_id: String,
    version_id: String,
    strict: Option<bool>,
    world: Option<String>,
) -> Res<modrinth::SetResult> {
    idle(&state, &profile_id)?;
    if curseforge::is_cf(&project_id) {
        return curseforge::set_version(&state.paths, &profile_id, &project_id, world.as_deref(), &version_id, strict.unwrap_or(false)).await.map_err(err);
    }
    modrinth::set_version(&state.modrinth, &state.paths, &profile_id, &project_id, world.as_deref(), &version_id, strict.unwrap_or(false)).await.map_err(err)
}

#[tauri::command]
pub async fn content_check_updates(state: State<'_, AppState>, profile_id: String, force: Option<bool>) -> Res<modrinth::UpdateCheck> {
    modrinth::updates(&state.modrinth, &state.paths, &profile_id, force.unwrap_or(false)).await.map_err(err)
}

/// Abre la página del proyecto en Modrinth (solo ese dominio).
#[tauri::command]
pub async fn open_modrinth(project_id: String) -> Res<()> {
    if curseforge::is_cf(&project_id) {
        let url = curseforge::website_of(&project_id).await.map_err(err)?;
        return open::that_detached(url).map_err(|e| e.to_string());
    }
    if project_id.is_empty() || !project_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(loc("Id inválido".into()));
    }
    open::that_detached(format!("https://modrinth.com/project/{project_id}")).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Capturas de pantalla
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn profile_stats(state: State<'_, AppState>, profile_id: String) -> Res<crate::mc::stats::Stats> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || crate::mc::stats::get(&paths, &profile_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command]
pub fn list_screenshots(state: State<AppState>, profile_id: String) -> Res<Vec<shots::Shot>> {
    shots::list(&state.paths, &profile_id).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldsView {
    pub worlds: Vec<worlds::World>,
    /// La versión permite entrar directo a un mundo. `None`: todavía no se sabe (sin instalar).
    pub quick_play: Option<bool>,
}

/// Mundos del perfil, para la pestaña Mundos.
#[tauri::command]
pub async fn worlds_list(state: State<'_, AppState>, profile_id: String) -> Res<WorldsView> {
    let p = profiles::get(&state.paths, &profile_id).map_err(err)?;
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || {
        Ok(WorldsView { worlds: worlds::list(&paths, &p.id).map_err(err)?, quick_play: worlds::quick_play_on_disk(&paths, &p.mc_version) })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn worlds_pin(state: State<AppState>, profile_id: String, folder: String, pinned: bool) -> Res<()> {
    worlds::set_pinned(&state.paths, &profile_id, &folder, pinned).map_err(err)
}

/// Servidores de la lista del juego de un perfil.
#[tauri::command]
pub fn servers_list(state: State<AppState>, profile_id: String) -> Res<Vec<servers::Saved>> {
    servers::list(&state.paths, &profile_id).map_err(err)
}

#[tauri::command]
pub fn server_add(state: State<AppState>, profile_id: String, name: String, address: String) -> Res<Vec<servers::Saved>> {
    profiles::get(&state.paths, &profile_id).map_err(err)?;
    // Con el juego abierto, el juego reescribe la lista y se perdería el cambio.
    if state.running.lock().unwrap().contains_key(&profile_id) {
        return Err(loc("Cerrá el juego para cambiar la lista de servidores".into()));
    }
    servers::add(&state.paths, &profile_id, &name, &address).map_err(err)?;
    servers::list(&state.paths, &profile_id).map_err(err)
}

#[tauri::command]
pub fn server_remove(state: State<AppState>, profile_id: String, address: String) -> Res<Vec<servers::Saved>> {
    if state.running.lock().unwrap().contains_key(&profile_id) {
        return Err(loc("Cerrá el juego para cambiar la lista de servidores".into()));
    }
    servers::remove(&state.paths, &profile_id, &address).map_err(err)?;
    servers::list(&state.paths, &profile_id).map_err(err)
}

/// Estado de un servidor (MOTD, jugadores, ícono, latencia). Con perfil, guarda el ícono en su
/// lista para que el juego también lo muestre.
#[tauri::command]
pub async fn server_ping(state: State<'_, AppState>, address: String, profile_id: Option<String>) -> Res<servers::Status> {
    let st = servers::ping(&address).await.map_err(err)?;
    if let (Some(pid), Some(icon)) = (profile_id, st.icon.as_deref()) {
        if !state.running.lock().unwrap().contains_key(&pid) {
            let _ = servers::save_icon(&state.paths, &pid, &address, icon);
        }
    }
    Ok(st)
}

/// Servidores de Modrinth.
#[tauri::command]
pub async fn servers_search(state: State<'_, AppState>, query: String, offset: Option<u64>, filters: Option<servers::ListingFilters>) -> Res<servers::ListingPage> {
    servers::search(&state.modrinth, &state.modrinth_cache, &query, offset.unwrap_or(0), &filters.unwrap_or_default()).await.map_err(err)
}

#[tauri::command]
pub fn open_worlds_dir(state: State<AppState>, profile_id: String) -> Res<()> {
    let dir = worlds::saves_dir(&state.paths, &profile_id).map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Cambiar la versión de Minecraft de un perfil
// ---------------------------------------------------------------------------

/// Qué pasaría al cambiar el perfil a `to_mc` (no toca nada).
#[tauri::command]
pub async fn version_change_plan(state: State<'_, AppState>, profile_id: String, to_mc: String) -> Res<crate::mc::vchange::VPlan> {
    idle(&state, &profile_id)?;
    let m = manifest(&state).await.map_err(err)?;
    let mut plan = crate::mc::vchange::plan(&state.modrinth, &state.paths, &profile_id, &to_mc, &m).await.map_err(err)?;
    // Los motivos se muestran tal cual: van traducidos.
    for c in plan.disable.iter_mut().chain(plan.update.iter_mut()).chain(plan.reenable.iter_mut()).chain(plan.updated_off.iter_mut()).chain(plan.maybe_broken.iter_mut()) {
        c.reason = c.reason.as_deref().map(crate::i18n::localize);
    }
    Ok(plan)
}

/// Aplica un plan de `version_change_plan`: copia los mundos, baja lo nuevo y cambia el perfil
/// (si algo falla, el perfil queda como estaba). El progreso va por `install-progress`.
#[tauri::command]
pub async fn version_change_apply(app: AppHandle, state: State<'_, AppState>, plan: crate::mc::vchange::VPlan) -> Res<()> {
    let id = plan.profile_id.clone();
    claim(&state, &id)?;
    emit_state(&app, GameState { id: id.clone(), state: "installing", code: None, error: None, started_ms: None });
    let emit = install_emitter(&app);
    let pid = id.clone();
    let on = move |stage: &'static str, done: u64, total: u64| {
        // Etapas propias: el front las muestra por pasos (no por bytes).
        let stage = match stage {
            "backup" => "vbackup",
            "download" => "vdownload",
            _ => "vcommit",
        };
        emit(install::InstallEvent { id: pid.clone(), stage, progress: crate::mc::download::Progress { bytes_done: 0, bytes_total: 0, files_done: done, files_total: total } });
    };
    let result = crate::mc::vchange::apply(&state.modrinth, &state.paths, &plan, &on).await;
    state.busy.lock().unwrap().remove(&id);
    let error = result.as_ref().err().map(err_ref);
    emit_state(&app, GameState { id: id.clone(), state: "stopped", code: None, error: error.clone(), started_ms: None });
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Copias de mundos
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupProgress {
    profile_id: String,
    world: String,
    done: u64,
    total: u64,
}

#[tauri::command]
pub fn backups_list(state: State<AppState>, profile_id: String) -> Vec<crate::mc::backups::Backup> {
    let mut l = crate::mc::backups::list(&state.paths, &profile_id);
    for b in &mut l {
        b.note = b.note.as_deref().map(crate::i18n::localize);
    }
    l
}

/// Copia un mundo ahora (con el juego cerrado: si no, el mundo puede estar a medio guardar).
#[tauri::command]
pub async fn backup_create(app: AppHandle, state: State<'_, AppState>, profile_id: String, world: String) -> Res<crate::mc::backups::Backup> {
    // Reservado mientras copia: que no se pueda abrir el juego con el mundo a medio copiar.
    claim(&state, &profile_id)?;
    let paths = state.paths.clone();
    let id = profile_id.clone();
    let r = tokio::task::spawn_blocking(move || {
        let (pid, w) = (profile_id.clone(), world.clone());
        crate::mc::backups::create(&paths, &profile_id, &world, "manual", None, &|done, total| {
            let _ = app.emit("backup-progress", BackupProgress { profile_id: pid.clone(), world: w.clone(), done, total });
        })
        .map_err(err)
    })
    .await
    .map_err(|e| e.to_string());
    state.busy.lock().unwrap().remove(&id);
    r?
}

/// Restaura una copia como mundo nuevo, en el mismo perfil o en otro. Devuelve la carpeta nueva.
#[tauri::command]
pub async fn backup_restore(state: State<'_, AppState>, profile_id: String, world: String, id: String, to_profile: Option<String>) -> Res<String> {
    let to = to_profile.unwrap_or_else(|| profile_id.clone());
    claim(&state, &to)?;
    let (paths, to2) = (state.paths.clone(), to.clone());
    let r = tokio::task::spawn_blocking(move || crate::mc::backups::restore(&paths, &profile_id, &world, &id, &to2).map_err(err))
        .await
        .map_err(|e| e.to_string());
    state.busy.lock().unwrap().remove(&to);
    r?
}

#[tauri::command]
pub async fn backup_delete(state: State<'_, AppState>, profile_id: String, world: String, id: String) -> Res<()> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || crate::mc::backups::delete(&paths, &profile_id, &world, &id).map_err(err))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_backup_dir(state: State<AppState>, profile_id: String, world: String, id: String) -> Res<()> {
    let dir = crate::mc::backups::dir_of(&state.paths, &profile_id, &world, &id).map_err(err)?;
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Borra las copias de perfiles que ya no existen. Devuelve los bytes liberados.
#[tauri::command]
pub async fn backups_clear_orphans(state: State<'_, AppState>) -> Res<u64> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || {
        let mut freed = 0;
        for id in crate::mc::backups::orphans(&paths) {
            freed += crate::mc::backups::total_size(&paths, Some(&id));
            crate::mc::backups::delete_all(&paths, &id).map_err(err)?;
        }
        Ok(freed)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_screenshots_dir(state: State<AppState>, profile_id: String) -> Res<()> {
    shots::safe(&profile_id).map_err(err)?;
    let dir = state.paths.game_dir(&profile_id).join("screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Modpacks (Modrinth y .mrpack local)
// ---------------------------------------------------------------------------

use crate::mc::{modpacks, mrpack};

const MAX_PACK_BYTES: usize = 300 * 1024 * 1024;

fn decode_pack(data: &str) -> Res<Vec<u8>> {
    use base64::Engine;
    if data.len() > MAX_PACK_BYTES / 3 * 4 + 4 {
        return Err(loc("El modpack pesa más de 300 MB".into()));
    }
    base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|_| "El archivo está dañado".to_string())
}

#[tauri::command]
pub async fn modpack_search(state: State<'_, AppState>, query: String, offset: Option<u64>, filters: Option<modpacks::PackFilters>, source: Option<String>) -> Res<modpacks::PackPage> {
    if source.as_deref() == Some("curseforge") {
        return cfpack::search(&state.modrinth_cache, &query, offset.unwrap_or(0), &filters.unwrap_or_default()).await.map_err(err);
    }
    modpacks::search(&state.modrinth, &state.modrinth_cache, &query, offset.unwrap_or(0), &filters.unwrap_or_default()).await.map_err(err)
}

#[tauri::command]
pub async fn modpack_detail(state: State<'_, AppState>, project_id: String) -> Res<modpacks::PackDetail> {
    if curseforge::is_cf(&project_id) {
        return cfpack::detail(&state.modrinth_cache, &project_id).await.map_err(err);
    }
    modpacks::detail(&state.modrinth, &state.modrinth_cache, &project_id).await.map_err(err)
}

#[tauri::command]
pub async fn modpack_summary(state: State<'_, AppState>, project_id: Option<String>, version_id: String) -> Res<modpacks::PackSummary> {
    if let Some(pid) = project_id.as_deref().filter(|p| curseforge::is_cf(p)) {
        let bytes = cfpack::zip_bytes(&state.paths, pid, &version_id).await.map_err(err)?;
        let plan = cfpack::plan(&bytes).await.map_err(err)?;
        return Ok(cfpack::summarize(&plan));
    }
    let bytes = modpacks::mrpack_bytes(&state.modrinth, &state.paths, project_id.as_deref(), &version_id).await.map_err(err)?;
    let index = mrpack::read_index(&bytes).map_err(err)?;
    Ok(modpacks::summarize(&index))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSummary {
    /// Con esto se instala después, sin volver a mandar el archivo.
    pub token: String,
    pub summary: modpacks::PackSummary,
}

/// Lee un `.mrpack` local (base64) fuera del hilo principal y lo deja guardado para instalarlo.
#[tauri::command]
pub async fn modpack_file_summary(state: State<'_, AppState>, data: String) -> Res<FileSummary> {
    let (bytes, summary) = tokio::task::spawn_blocking(move || -> Res<_> {
        let bytes = decode_pack(&data)?;
        if cfpack::is_cf_pack(&bytes) {
            return Ok((bytes, None));
        }
        let index = mrpack::read_index(&bytes).map_err(err)?;
        Ok((bytes, Some(modpacks::summarize(&index))))
    })
    .await
    .map_err(|e| e.to_string())??;
    // Un zip de CurseForge se resuelve contra su API.
    let summary = match summary {
        Some(s) => s,
        None => cfpack::summarize(&cfpack::plan(&bytes).await.map_err(err)?),
    };
    let token = format!("{:016x}", rand::random::<u64>());
    *state.pack_file.lock().unwrap() = Some((token.clone(), Arc::new(bytes)));
    Ok(FileSummary { token, summary })
}

#[derive(serde::Deserialize)]
pub struct ServerRef {
    pub name: String,
    pub address: String,
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PackSource {
    #[serde(rename_all = "camelCase")]
    Modrinth { project_id: String, version_id: String },
    File { token: String },
}

/// Crea el perfil del modpack y lo instala en segundo plano (el progreso llega por eventos,
/// como cualquier instalación). El perfil queda reservado desde que se crea y marcado
/// `pack_pending` hasta que bajan todos sus archivos; si algo falla, se borra.
#[tauri::command]
pub async fn modpack_install(app: AppHandle, state: State<'_, AppState>, source: PackSource, server: Option<ServerRef>) -> Res<profiles::Profile> {
    let (bytes, title, icon, pack) = match source {
        PackSource::Modrinth { project_id, version_id } if curseforge::is_cf(&project_id) => {
            let d = cfpack::detail(&state.modrinth_cache, &project_id).await.map_err(err)?;
            let bytes = cfpack::zip_bytes(&state.paths, &project_id, &version_id).await.map_err(err)?;
            let pack = profiles::PackRef { source: "curseforge".into(), project_id: Some(project_id), version_id: Some(version_id), version_number: None };
            (Arc::new(bytes), Some(d.title), d.icon_url, pack)
        }
        PackSource::Modrinth { project_id, version_id } => {
            let d = modpacks::detail(&state.modrinth, &state.modrinth_cache, &project_id).await.map_err(err)?;
            let bytes = modpacks::mrpack_bytes(&state.modrinth, &state.paths, Some(&d.project_id), &version_id).await.map_err(err)?;
            let pack = profiles::PackRef { source: "modrinth".into(), project_id: Some(d.project_id.clone()), version_id: Some(version_id), version_number: None };
            (Arc::new(bytes), Some(d.title), d.icon_url, pack)
        }
        PackSource::File { token } => {
            let bytes = match state.pack_file.lock().unwrap().as_ref() {
                Some((t, b)) if *t == token => b.clone(),
                _ => return Err(loc("Volvé a elegir el archivo del modpack".into())),
            };
            (bytes, None, None, profiles::PackRef { source: "file".into(), project_id: None, version_id: None, version_number: None })
        }
    };
    // CurseForge: el plan (archivos resueltos contra la API) se arma antes de crear el perfil.
    let cf_plan = if cfpack::is_cf_pack(&bytes) { Some(Arc::new(cfpack::plan(&bytes).await.map_err(err)?)) } else { None };
    let index = match &cf_plan {
        Some(pl) => pl.index.clone(),
        None => mrpack::read_index(&bytes).map_err(err)?,
    };
    let p = mrpack::create_profile(&state.paths, &index, title, pack).map_err(err)?;
    if let Err(e) = claim(&state, &p.id) {
        let _ = profiles::delete(&state.paths, &p.id);
        return Err(e);
    }
    // El modpack de un servidor: el servidor queda en la lista del juego desde el principio.
    // (Si el pack trae su propio servers.dat en overrides, ese pisa este: también lo tiene.)
    if let Some(sv) = server {
        if let Err(e) = servers::add(&state.paths, &p.id, &sv.name, &sv.address) {
            state.busy.lock().unwrap().remove(&p.id);
            let _ = profiles::delete(&state.paths, &p.id);
            return Err(err(e));
        }
    }
    let id = p.id.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        emit_state(&app2, GameState { id: id.clone(), state: "installing", code: None, error: None, started_ms: None });
        let state = app2.state::<AppState>();
        let result = async {
            if let Some(url) = icon {
                mrpack::apply_icon(&state.http, &state.paths, &id, &url).await;
            }
            // Sin do_prepare: ese marca el perfil como instalado antes de bajar los mods.
            let profile = profiles::get(&state.paths, &id)?;
            install::prepare(&state.http, &state.paths, &profile, install_emitter(&app2)).await?;
            match &cf_plan {
                Some(pl) => cfpack::install_files(&state.http, &state.paths, &id, &bytes, pl, install_emitter(&app2)).await,
                None => mrpack::install_files(&state.http, &state.paths, &id, &bytes, install_emitter(&app2)).await,
            }
        }
        .await;
        let mut error = result.as_ref().err().map(err_ref);
        if let Some(e) = error.as_mut() {
            if profiles::delete(&state.paths, &id).is_err() {
                e.push_str(" · No se pudo borrar el perfil a medio instalar: borralo desde sus ajustes.");
            }
        }
        state.busy.lock().unwrap().remove(&id);
        emit_state(&app2, GameState { id: id.clone(), state: "stopped", code: None, error, started_ms: None });
    });
    Ok(p)
}

/// Mods de un modpack de CurseForge que hay que bajar a mano y todavía no están.
#[tauri::command]
pub fn pack_missing(state: State<AppState>, profile_id: String) -> Res<Vec<cfpack::Missing>> {
    profiles::get(&state.paths, &profile_id).map_err(err)?;
    // Mientras el juego está abierto no se copia nada a su carpeta.
    let dl = if state.busy.lock().unwrap().contains(&profile_id) { None } else { cfpack::downloads_dir() };
    Ok(cfpack::missing(&state.paths, &profile_id, dl.as_deref()))
}

/// Perfiles de otros launchers instalados en la PC (Prism, Modrinth App, CurseForge).
#[tauri::command]
pub async fn import_scan(state: State<'_, AppState>) -> Res<Vec<crate::mc::import::Found>> {
    let extra = state.settings.lock().unwrap().import_dirs.clone();
    tokio::task::spawn_blocking(move || crate::mc::import::scan_with(&extra)).await.map_err(|e| e.to_string())
}

/// Elegir a mano la carpeta de otro launcher (Prism portable, MultiMC, una instancia suelta…).
/// Si tiene perfiles, queda recordada en los ajustes y vuelve la lista completa; `None` si se
/// canceló el diálogo.
#[tauri::command]
pub async fn import_pick_folder(window: tauri::Window, state: State<'_, AppState>) -> Res<Option<Vec<crate::mc::import::Found>>> {
    use crate::mc::import;
    let title = crate::i18n::tr("Carpeta del otro launcher", "Folder of the other launcher");
    let Some(picked) = rfd::AsyncFileDialog::new().set_title(title).set_parent(&window).pick_folder().await else { return Ok(None) };
    let dir = picked.path().to_path_buf();
    let d2 = dir.clone();
    let found = tokio::task::spawn_blocking(move || import::scan_folder(&d2)).await.map_err(|e| e.to_string())?;
    if found.is_empty() {
        return Err(loc(format!("No encontré perfiles de Prism, MultiMC, CurseForge ni la Modrinth App en {}", dir.display())));
    }
    let extra = {
        let mut s = state.settings.lock().unwrap();
        let d = dir.to_string_lossy().into_owned();
        if !s.import_dirs.contains(&d) {
            s.import_dirs.push(d);
            crate::settings::save(&state.paths.root, &s).map_err(err)?;
        }
        s.import_dirs.clone()
    };
    tokio::task::spawn_blocking(move || Some(import::scan_with(&extra))).await.map_err(|e| e.to_string())
}

/// Cuánto pesa cada parte de un perfil de otro launcher (mundos, backups, capturas, el resto).
#[tauri::command]
pub async fn import_sizes(state: State<'_, AppState>, game_dir: String) -> Res<crate::mc::import::Sizes> {
    use crate::mc::import;
    let extra = state.settings.lock().unwrap().import_dirs.clone();
    tokio::task::spawn_blocking(move || {
        // Solo carpetas de perfiles que encontró el escaneo, no cualquier ruta.
        if !import::scan_with(&extra).iter().any(|f| f.game_dir == game_dir) {
            anyhow::bail!("Ese perfil ya no está en el otro launcher");
        }
        import::sizes(std::path::Path::new(&game_dir))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)
}

/// Importa uno de los perfiles que devolvió `import_scan` (se busca de nuevo por su carpeta: no
/// se copia una ruta cualquiera que mande la UI). Crea el perfil y copia la carpeta en segundo
/// plano (etapa `import`); hasta que termina no se puede jugar. Si falla, se borra.
#[tauri::command]
pub async fn import_profile(app: AppHandle, state: State<'_, AppState>, game_dir: String, options: Option<crate::mc::import::Options>) -> Res<profiles::Profile> {
    let opts = options.unwrap_or_default();
    use crate::mc::import;
    let extra = state.settings.lock().unwrap().import_dirs.clone();
    let f = tokio::task::spawn_blocking(move || import::scan_with(&extra))
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|f| f.game_dir == game_dir)
        .ok_or_else(|| loc("Ese perfil ya no está en el otro launcher".into()))?;
    if !f.supported {
        return Err(loc(format!("Quark no soporta el cargador «{}»", f.loader)));
    }
    let lv = match f.loader.as_str() {
        "forge" => f.loader_version.as_deref().map(|v| crate::mc::forge::normalize(&f.mc_version, v)),
        _ => f.loader_version.clone(),
    };
    let mut p = profiles::create(&state.paths, &f.name, &f.mc_version, &f.loader, lv).map_err(err)?;
    p.pack_pending = true;
    p.ram_mb = mrpack::suggested_ram(f.mods);
    profiles::save(&state.paths, &p).map_err(err)?;
    if let Some(icon) = &f.icon {
        if let Ok(bytes) = std::fs::read(icon) {
            if crate::mc::icons::save_custom(&state.paths, &p.id, &bytes).is_ok() {
                p.icon = Some("custom:1".into());
                let _ = profiles::save(&state.paths, &p);
            }
        }
    }
    if let Err(e) = claim(&state, &p.id) {
        let _ = profiles::delete(&state.paths, &p.id);
        return Err(e);
    }
    let id = p.id.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        emit_state(&app2, GameState { id: id.clone(), state: "installing", code: None, error: None, started_ms: None });
        let state = app2.state::<AppState>();
        let (paths, id2, dir, emit) = (state.paths.clone(), id.clone(), std::path::PathBuf::from(&f.game_dir), install_emitter(&app2));
        let result = tokio::task::spawn_blocking(move || {
            import::copy(&paths, &id2, &dir, opts, &|progress| emit(install::InstallEvent { id: id2.clone(), stage: "import", progress }))?;
            let mut p = profiles::get(&paths, &id2)?;
            p.pack_pending = false;
            profiles::save(&paths, &p)
        })
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
        // Los mods importados, a Contenido (por SHA-1 en Modrinth). Sin conexión se hace al abrir
        // Contenido.
        if result.is_ok() && modrinth::adopt(&state.modrinth, &state.paths, &id).await.is_ok() {
            let _ = modrinth::enrich(&state.modrinth, &state.paths, &id).await;
        }
        let mut error = result.as_ref().err().map(err_ref);
        if let Some(e) = error.as_mut() {
            if profiles::delete(&state.paths, &id).is_err() {
                e.push_str(" · No se pudo borrar el perfil a medio importar: borralo desde sus ajustes.");
            }
        }
        state.busy.lock().unwrap().remove(&id);
        emit_state(&app2, GameState { id: id.clone(), state: "stopped", code: None, error, started_ms: None });
    });
    Ok(p)
}

/// Links de las descripciones de Modrinth: siempre en el navegador del sistema.
#[tauri::command]
pub fn open_url(url: String) -> Res<()> {
    let ok = url::Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
    if !ok {
        return Err(loc("Link inválido".into()));
    }
    open::that_detached(url).map_err(|e| e.to_string())
}
