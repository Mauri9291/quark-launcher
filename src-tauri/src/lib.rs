pub mod accounts;
pub mod settings;
pub mod i18n;
pub mod skins;
pub mod auth;
mod commands;
pub mod mc;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use tauri::Manager;

use mc::paths::Paths;

pub struct Running {
    pub started_ms: u64,
    pub kill: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct AppState {
    pub http: reqwest::Client,
    pub paths: Paths,
    /// Perfiles con algo en curso (instalando, lanzando o jugando).
    pub busy: Mutex<HashSet<String>>,
    pub running: Mutex<HashMap<String, Running>>,
    pub logs: Mutex<HashMap<String, VecDeque<String>>>,
    pub manifest: tokio::sync::Mutex<Option<(std::time::Instant, mc::version::Manifest)>>,
    /// Token de Minecraft vigente (solo en memoria).
    pub session: tokio::sync::Mutex<HashMap<String, auth::McSession>>,
    pub settings: Mutex<settings::Settings>,
    /// Una escritura de accounts.json a la vez.
    pub accounts_lock: tokio::sync::Mutex<()>,
    /// Para avisar a la UI desde comandos que no la reciben (cuentas que cambian al renovar).
    pub handle: tauri::AppHandle,
    /// Para cancelar un login en curso.
    pub login_cancel: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    pub modrinth: reqwest::Client,
    pub modrinth_cache: tokio::sync::Mutex<mc::modrinth::Cache>,
    /// Último `.mrpack` local leído (token, bytes), para instalarlo sin volver a mandarlo.
    pub pack_file: Mutex<Option<(String, std::sync::Arc<Vec<u8>>)>>,
    /// Lo que cada cuenta tiene puesto en Minecraft (skin, capas), consultado hace poco.
    pub remote_cache: Mutex<skins::RemoteCache>,
}

/// `%20` → espacio, etc. (los nombres de capturas llegan codificados en la URL).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Protocolo `quark://` para las capturas (en Windows: `http://quark.localhost/...`):
/// `/thumb/<perfil>/<archivo>` (miniatura) y `/full/<perfil>/<archivo>` (original).
/// También `/modicon/<proyecto>?src=<url>`: ícono de Modrinth guardado en disco (lo baja de
/// `src` si todavía no está).
fn serve_screenshot(app: &tauri::AppHandle, path: &str, query: &str) -> tauri::http::Response<Vec<u8>> {
    let not_found = || tauri::http::Response::builder().status(404).body(Vec::new()).unwrap();
    let parts: Vec<String> = path.trim_start_matches('/').split('/').map(percent_decode).collect();
    let state = app.state::<AppState>();
    if let ["modicon", project] = parts.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        let src = query.split('&').find_map(|kv| kv.strip_prefix("src=")).map(percent_decode).unwrap_or_default();
        let r = match mc::modicons::cached(&state.paths, project) {
            Some(b) => Ok(b),
            None => tauri::async_runtime::block_on(mc::modicons::get(&state.modrinth, &state.paths, project, &src)),
        };
        return match r {
            Ok(bytes) => tauri::http::Response::builder()
                .header("Content-Type", mc::modicons::mime(&bytes))
                .header("Cache-Control", "max-age=86400")
                .body(bytes)
                .unwrap(),
            Err(_) => not_found(),
        };
    }
    // Ícono de un archivo suelto de Contenido: /localicon/<perfil>?p=<ruta dentro del juego>.
    if let ["localicon", profile] = parts.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        let rel = query.split('&').find_map(|kv| kv.strip_prefix("p=")).map(|v| percent_decode(&v.replace('+', " "))).unwrap_or_default();
        return match mc::local::icon(&state.paths, profile, &rel) {
            Some(bytes) => tauri::http::Response::builder().header("Content-Type", mc::modicons::mime(&bytes)).header("Cache-Control", "max-age=300").body(bytes).unwrap(),
            None => not_found(),
        };
    }
    // Iconos: /mcicon/<textura> y /icon/<perfil> (imagen propia).
    if let [kind, key] = parts.as_slice() {
        let r = match kind.as_str() {
            "mcicon" => mc::icons::mc_icon(&state.paths, key),
            "icon" => mc::icons::custom_icon(&state.paths, key),
            _ => return not_found(),
        };
        return match r {
            Ok(bytes) => tauri::http::Response::builder()
                .header("Content-Type", "image/png")
                .header("Cache-Control", "max-age=86400")
                .body(bytes)
                .unwrap(),
            Err(_) => not_found(),
        };
    }
    // Skins y capas de una cuenta: /skin/<cuenta>/<sha1> y /cape/<cuenta>/<capeId>.
    if let [kind @ ("skin" | "cape"), acc, key] = parts.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !ok(acc) || !ok(key) {
            return not_found();
        }
        let path = if *kind == "skin" { skins::skin_path(&state.paths.root, acc, key) } else { skins::cape_path(&state.paths.root, acc, key) };
        return match std::fs::read(path) {
            Ok(bytes) => tauri::http::Response::builder()
                .header("Content-Type", "image/png")
                .header("Cache-Control", "max-age=86400")
                // La vista 3D y la miniatura dibujan la skin en un canvas (crossOrigin):
                // sin esto WebView2 rechaza la imagen porque la app corre en otro origen.
                .header("Access-Control-Allow-Origin", "*")
                .body(bytes)
                .unwrap(),
            Err(_) => not_found(),
        };
    }
    let [kind, profile, name] = parts.as_slice() else { return not_found() };
    let result = match kind.as_str() {
        "thumb" => mc::shots::thumbnail(&state.paths, profile, name).map(|b| (b, "image/jpeg")),
        "full" => mc::shots::original(&state.paths, profile, name),
        // Ícono de un mundo: /world/<perfil>/<carpeta>
        "world" => mc::worlds::icon(&state.paths, profile, name).map(|b| (b, "image/png")),
        _ => return not_found(),
    };
    match result {
        Ok((bytes, mime)) => tauri::http::Response::builder()
            .header("Content-Type", mime)
            .header("Cache-Control", "max-age=300")
            .body(bytes)
            .unwrap(),
        Err(_) => not_found(),
    }
}

pub fn run() {
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("quark", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            let query = request.uri().query().unwrap_or_default().to_string();
            // Generar miniaturas (o bajar un ícono) lleva un rato: fuera del hilo de la UI.
            std::thread::spawn(move || responder.respond(serve_screenshot(&app, &path, &query)));
        })
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            std::fs::create_dir_all(&root)?;
            let paths = Paths::new(root);
            let mut settings = settings::load(&paths.root);
            // Primera vez: el idioma de Windows.
            if settings.language.is_none() {
                settings.language = Some(i18n::system_language().into());
                let _ = settings::save(&paths.root, &settings);
            }
            i18n::set(settings.language.as_deref().unwrap_or("es"));
            // Un cambio de versión que quedó a medias (Quark se cerró en el medio): se deshace.
            for p in mc::profiles::list(&paths) {
                let _ = mc::vchange::recover(&paths, &p.id);
            }
            app.manage(AppState {
                http: mc::download::client(),
                paths,
                busy: Mutex::new(HashSet::new()),
                running: Mutex::new(HashMap::new()),
                logs: Mutex::new(HashMap::new()),
                manifest: tokio::sync::Mutex::new(None),
                session: tokio::sync::Mutex::new(HashMap::new()),
                login_cancel: Mutex::new(None),
                settings: Mutex::new(settings),
                accounts_lock: tokio::sync::Mutex::new(()),
                handle: app.handle().clone(),
                modrinth: mc::modrinth::client(),
                modrinth_cache: tokio::sync::Mutex::new(Default::default()),
                pack_file: Mutex::new(None),
                remote_cache: Mutex::new(Default::default()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_versions,
            commands::list_profiles,
            commands::create_profile,
            commands::loader_mc_versions,
            commands::update_profile,
            commands::delete_profile,
            commands::list_mc_icons,
            commands::set_profile_icon,
            commands::upload_profile_icon,
            commands::install_profile,
            commands::launch_profile,
            commands::stop_profile,
            commands::get_logs,
            commands::running_profiles,
            commands::open_game_dir,
            commands::accounts_get,
            commands::account_switch,
            commands::aspects_get,
            commands::aspect_create,
            commands::aspect_update,
            commands::aspect_duplicate,
            commands::aspect_delete,
            commands::aspect_apply,
            commands::settings_get,
            commands::settings_set,
            commands::storage_usage,
            commands::storage_clear_cache,
            commands::open_data_dir,
            commands::account_login,
            commands::account_cancel,
            commands::account_refresh,
            commands::account_logout,
            commands::modrinth_install,
            commands::modrinth_browse,
            commands::modrinth_compat,
            commands::curseforge_available,
            commands::curseforge_categories,
            commands::pack_missing,
            commands::content_list,
            commands::content_remove,
            commands::content_toggle,
            commands::content_versions,
            commands::content_enrich,
            commands::content_set_version,
            commands::content_check_updates,
            commands::java_options,
            commands::open_modrinth,
            commands::list_screenshots,
            commands::profile_stats,
            commands::modpack_search,
            commands::modpack_detail,
            commands::worlds_list,
            commands::open_worlds_dir,
            commands::worlds_pin,
            commands::packs_backfill,
            commands::version_change_plan,
            commands::version_change_apply,
            commands::backups_list,
            commands::backup_create,
            commands::backup_restore,
            commands::backup_delete,
            commands::open_backup_dir,
            commands::backups_clear_orphans,
            commands::servers_list,
            commands::server_add,
            commands::server_remove,
            commands::server_ping,
            commands::servers_search,
            commands::modpack_summary,
            commands::modpack_file_summary,
            commands::modpack_install,
            commands::import_scan,
            commands::import_pick_folder,
            commands::import_sizes,
            commands::import_profile,
            commands::open_url,
            commands::open_screenshots_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Quark");
}
