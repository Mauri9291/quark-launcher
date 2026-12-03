//! Importar perfiles de otros launchers: Prism Launcher (y MultiMC, mismo formato), Modrinth App
//! y CurseForge. Se leen en su lugar de siempre, sin tocar nada; importar crea un perfil de Quark
//! con la misma versión y cargador y **copia** su carpeta del juego (mods, configs, mundos…). El
//! original queda como estaba.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::Value;

use super::download::Progress;
use super::paths::Paths;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// prism · modrinth · curseforge
    pub source: String,
    pub name: String,
    pub mc_version: String,
    /// vanilla · fabric · quilt · forge · neoforge (u otro, que Quark no soporta)
    pub loader: String,
    pub loader_version: Option<String>,
    /// Carpeta del juego (la que se copia).
    pub game_dir: String,
    pub icon: Option<String>,
    /// El ícono como `data:` URL, para mostrarlo (la ventana no lee archivos sueltos).
    pub icon_data: Option<String>,
    /// Milisegundos.
    pub last_played: Option<u64>,
    pub mods: usize,
    pub worlds: usize,
    pub supported: bool,
}

const LOADERS: &[&str] = &["vanilla", "fabric", "quilt", "forge", "neoforge"];

fn found(source: &str, name: String, mc: String, loader: String, lv: Option<String>, game_dir: PathBuf, icon: Option<PathBuf>, last_played: Option<u64>) -> Found {
    let count = |sub: &str, f: &dyn Fn(&std::fs::DirEntry) -> bool| {
        std::fs::read_dir(game_dir.join(sub)).map(|r| r.flatten().filter(|e| f(e)).count()).unwrap_or(0)
    };
    let mods = count("mods", &|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".jar"));
    let worlds = count("saves", &|e| e.path().join("level.dat").is_file());
    let icon_data = icon.as_ref().and_then(|p| icon_data_url(p));
    Found {
        source: source.into(),
        supported: LOADERS.contains(&loader.as_str()) && !mc.is_empty(),
        name,
        mc_version: mc,
        loader,
        loader_version: lv,
        game_dir: game_dir.to_string_lossy().into_owned(),
        icon: icon.filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()),
        icon_data,
        last_played,
        mods,
        worlds,
    }
}

/// Ícono chico como `data:` URL (los de los launchers pesan pocos KB; más de 1 MB, no).
fn icon_data_url(path: &Path) -> Option<String> {
    use base64::Engine;
    let bytes = std::fs::read(path).ok().filter(|b| b.len() <= 1 << 20)?;
    let mime = match path.extension()?.to_string_lossy().to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// ---------------------------------------------------------------------------
// Prism Launcher / MultiMC: instances/<carpeta>/{instance.cfg, mmc-pack.json, .minecraft}
// ---------------------------------------------------------------------------

/// `clave=valor` de un .cfg de Prism (INI simple; las secciones no importan acá).
fn ini_get(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

/// Versión de Minecraft y cargador de un `mmc-pack.json`.
fn prism_components(pack: &Value) -> (String, String, Option<String>) {
    let mut mc = String::new();
    let mut loader = ("vanilla".to_string(), None);
    for c in pack["components"].as_array().into_iter().flatten() {
        let v = c["version"].as_str().map(String::from);
        match c["uid"].as_str().unwrap_or_default() {
            "net.minecraft" => mc = v.unwrap_or_default(),
            "net.fabricmc.fabric-loader" => loader = ("fabric".into(), v),
            "org.quiltmc.quilt-loader" => loader = ("quilt".into(), v),
            "net.minecraftforge" => loader = ("forge".into(), v),
            "net.neoforged" => loader = ("neoforge".into(), v),
            "com.mumfrey.liteloader" => loader = ("liteloader".into(), v),
            _ => {}
        }
    }
    (mc, loader.0, loader.1)
}

fn scan_prism(root: &Path, source: &str) -> Vec<Found> {
    // La carpeta de instancias se puede cambiar en los ajustes de Prism.
    let cfg = std::fs::read_to_string(root.join("prismlauncher.cfg")).or_else(|_| std::fs::read_to_string(root.join("multimc.cfg"))).unwrap_or_default();
    let inst_dir = ini_get(&cfg, "InstanceDir").filter(|s| !s.is_empty()).map(|d| {
        let p = PathBuf::from(&d);
        if p.is_absolute() { p } else { root.join(p) }
    });
    let inst_dir = inst_dir.unwrap_or_else(|| root.join("instances"));
    let icons_dir = ini_get(&cfg, "IconsDir").filter(|s| !s.is_empty()).map(|d| root.join(d)).unwrap_or_else(|| root.join("icons"));
    let Ok(rd) = std::fs::read_dir(&inst_dir) else { return vec![] };
    rd.flatten().filter_map(|e| prism_instance(&e.path(), &icons_dir, source)).collect()
}

/// Una instancia de Prism o MultiMC (`instance.cfg` + `mmc-pack.json`).
fn prism_instance(dir: &Path, icons_dir: &Path, source: &str) -> Option<Found> {
    let cfg = std::fs::read_to_string(dir.join("instance.cfg")).ok()?;
    let pack = serde_json::from_slice::<Value>(&std::fs::read(dir.join("mmc-pack.json")).ok()?).ok()?;
    let (mc, loader, lv) = prism_components(&pack);
    let game = [".minecraft", "minecraft"].iter().map(|d| dir.join(d)).find(|d| d.is_dir()).unwrap_or_else(|| dir.join(".minecraft"));
    let folder = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let name = ini_get(&cfg, "name").unwrap_or(folder);
    let icon = ini_get(&cfg, "iconKey").and_then(|k| {
        ["png", "jpg", "jpeg", "gif", "ico"].iter().map(|x| icons_dir.join(format!("{k}.{x}"))).find(|p| p.is_file())
    });
    let last = ini_get(&cfg, "lastLaunchTime").and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0);
    Some(found(source, name, mc, loader, lv, game, icon, last))
}

/// Perfiles en una carpeta elegida a mano: la de un Prism o MultiMC (portable o no), una
/// instancia suya, la carpeta `Instances` de CurseForge o un perfil suyo, o la de la Modrinth App.
pub fn scan_folder(dir: &Path) -> Vec<Found> {
    let has = |f: &str| dir.join(f).exists();
    if has("prismlauncher.cfg") {
        return scan_prism(dir, "prism");
    }
    if has("multimc.cfg") {
        return scan_prism(dir, "multimc");
    }
    if has("instance.cfg") && has("mmc-pack.json") {
        // Una instancia sola: los íconos están en la carpeta del launcher (dos niveles arriba).
        let icons = dir.parent().and_then(Path::parent).map(|r| r.join("icons")).unwrap_or_default();
        let src = if dir.parent().and_then(Path::parent).is_some_and(|r| r.join("multimc.cfg").exists()) { "multimc" } else { "prism" };
        return prism_instance(dir, &icons, src).into_iter().collect();
    }
    if has("app.db") {
        return scan_modrinth(dir).unwrap_or_default();
    }
    if has("minecraftinstance.json") {
        let name = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        return dir.parent().map(scan_curseforge).unwrap_or_default().into_iter().filter(|f| Path::new(&f.game_dir).file_name().is_some_and(|n| n.to_string_lossy() == name)).collect();
    }
    let cf = scan_curseforge(dir);
    if !cf.is_empty() {
        return cf;
    }
    // Una carpeta "instances" de Prism/MultiMC sin el resto del launcher.
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter_map(|e| prism_instance(&e.path(), &dir.join("..").join("icons"), "prism")).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Modrinth App: profiles/<carpeta>/ + base SQLite app.db (instances + instance_content_sets)
// ---------------------------------------------------------------------------

fn scan_modrinth(root: &Path) -> Result<Vec<Found>> {
    let db = root.join("app.db");
    if !db.is_file() {
        return Ok(vec![]);
    }
    // Solo lectura: la app puede estar abierta.
    let conn = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    let mut stmt = conn.prepare(
        "SELECT i.path, i.name, i.icon_path, i.last_played, c.game_version, c.loader, c.loader_version
         FROM instances i LEFT JOIN instance_content_sets c ON c.id = i.applied_content_set_id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<i64>>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, Option<String>>(6)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows.flatten() {
        let (path, name, icon, last, mc, loader, lv) = row;
        let game = root.join("profiles").join(&path);
        if !game.is_dir() {
            continue;
        }
        let loader = loader.unwrap_or_else(|| "vanilla".into()).to_lowercase();
        let lv = lv.filter(|v| !v.is_empty() && loader != "vanilla");
        out.push(found("modrinth", name.unwrap_or(path), mc.unwrap_or_default(), loader, lv, game, icon.map(PathBuf::from), last.filter(|v| *v > 0).map(|v| v as u64 * 1000)));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// CurseForge: Instances/<carpeta>/minecraftinstance.json
// ---------------------------------------------------------------------------

/// `forge-47.2.0` → (forge, 47.2.0); `fabric-0.15.7-1.20.1` → (fabric, 0.15.7).
fn curse_loader(name: &str, mc: &str) -> (String, Option<String>) {
    let Some((kind, rest)) = name.split_once('-') else { return ("vanilla".into(), None) };
    let v = rest.strip_suffix(&format!("-{mc}")).unwrap_or(rest);
    (kind.to_lowercase(), Some(v.to_string()))
}

fn scan_curseforge(root: &Path) -> Vec<Found> {
    let Ok(rd) = std::fs::read_dir(root) else { return vec![] };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let dir = e.path();
        let Ok(bytes) = std::fs::read(dir.join("minecraftinstance.json")) else { continue };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else { continue };
        let mc = v["gameVersion"].as_str().or(v["baseModLoader"]["minecraftVersion"].as_str()).unwrap_or_default().to_string();
        let (loader, lv) = match v["baseModLoader"]["name"].as_str() {
            Some(n) => curse_loader(n, &mc),
            None => ("vanilla".into(), None),
        };
        let name = v["name"].as_str().map(String::from).unwrap_or_else(|| e.file_name().to_string_lossy().into_owned());
        let last = v["lastPlayed"].as_str().and_then(|s| chrono_ms(s));
        out.push(found("curseforge", name, mc, loader, lv, dir.clone(), None, last));
    }
    out
}

/// `2024-05-01T12:34:56.789Z` (o con offset) → milisegundos. Sin la hora exacta alcanza el día.
fn chrono_ms(s: &str) -> Option<u64> {
    let date = s.get(0..10)?;
    let mut p = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    if y < 1971 {
        return None;
    }
    // Días desde 1970 (algoritmo de Howard Hinnant).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400_000) as u64)
}

// ---------------------------------------------------------------------------

/// Los de los launchers instalados más los de las carpetas elegidas a mano (sin repetir).
pub fn scan_with(extra: &[String]) -> Vec<Found> {
    let mut out = scan();
    for d in extra {
        for f in scan_folder(Path::new(d)) {
            if !out.iter().any(|o| o.game_dir == f.game_dir) {
                out.push(f);
            }
        }
    }
    out.sort_by(|a, b| b.last_played.unwrap_or(0).cmp(&a.last_played.unwrap_or(0)));
    out
}

/// Todos los perfiles de los launchers instalados en esta PC, el último jugado primero.
pub fn scan() -> Vec<Found> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let mut out = Vec::new();
    if let Some(a) = &appdata {
        out.extend(scan_prism(&a.join("PrismLauncher"), "prism"));
        out.extend(scan_modrinth(&a.join("ModrinthApp")).unwrap_or_default());
    }
    if let Some(h) = &home {
        out.extend(scan_curseforge(&h.join("curseforge").join("minecraft").join("Instances")));
    }
    out.sort_by(|a, b| b.last_played.unwrap_or(0).cmp(&a.last_played.unwrap_or(0)));
    out
}

/// Lo que no se copia nunca: lo regenera el juego o un mod, o es basura de otro launcher.
/// Bobby, Voxy, Diorama y Distant Horizons guardan cachés de chunks que pesan gigas.
fn skip(rel: &Path) -> bool {
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    let first = parts.first().map(String::as_str).unwrap_or_default();
    let cache_dir = matches!(
        first,
        "logs" | "crash-reports" | "debug" | "cache" | ".cache" | ".fabric" | ".mixin.out" | "natives" | ".bobby" | ".voxy" | "distant_horizons_server_data"
    );
    // Diorama: sus ajustes (archivos sueltos) sí; las carpetas de cada mundo/servidor, no.
    let diorama_cache = first == "diorama" && parts.len() > 2;
    cache_dir
        || diorama_cache
        || rel.file_name().is_some_and(|n| {
            let n = n.to_string_lossy();
            n == "minecraftinstance.json" || n == "profile.json" || n == "command_history.txt" || n.ends_with(".part")
        })
}

/// Partes opcionales de la copia (se eligen al importar).
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub worlds: bool,
    pub backups: bool,
    pub screenshots: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { worlds: true, backups: false, screenshots: true }
    }
}

/// A qué parte opcional pertenece un archivo (`None`: va siempre).
fn part_of(rel: &Path) -> Option<&'static str> {
    let first = rel.components().next()?.as_os_str().to_string_lossy().to_lowercase();
    match first.as_str() {
        "saves" => Some("worlds"),
        "backups" => Some("backups"),
        "screenshots" => Some("screenshots"),
        _ => None,
    }
}

/// Cuánto pesa cada parte, para elegir qué copiar.
#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sizes {
    pub base: u64,
    pub worlds: u64,
    pub backups: u64,
    pub screenshots: u64,
    /// Cachés que no se copian.
    pub skipped: u64,
}

/// Recorre la carpeta (sin seguir accesos directos, que podrían salir de ella) y llama a `f` con
/// cada archivo: ruta relativa, tamaño y si se saltea.
fn walk(game_dir: &Path, f: &mut dyn FnMut(PathBuf, u64, bool)) -> Result<()> {
    let mut stack = vec![(PathBuf::new(), false)];
    while let Some((rel, skipped)) = stack.pop() {
        let dir = game_dir.join(&rel);
        for e in std::fs::read_dir(&dir).with_context(|| format!("No se pudo leer {}", dir.display()))?.flatten() {
            let r = rel.join(e.file_name());
            let sk = skipped || skip(&r);
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push((r, sk));
            } else if ft.is_file() {
                f(r, e.metadata().map(|m| m.len()).unwrap_or(0), sk);
            }
        }
    }
    Ok(())
}

pub fn sizes(game_dir: &Path) -> Result<Sizes> {
    let mut s = Sizes::default();
    walk(game_dir, &mut |rel, len, skipped| {
        let slot = if skipped {
            &mut s.skipped
        } else {
            match part_of(&rel) {
                Some("worlds") => &mut s.worlds,
                Some("backups") => &mut s.backups,
                Some("screenshots") => &mut s.screenshots,
                _ => &mut s.base,
            }
        };
        *slot += len;
    })?;
    Ok(s)
}

/// Archivos a copiar (rutas relativas) y cuánto pesan.
pub fn plan(game_dir: &Path, opts: Options) -> Result<(Vec<PathBuf>, u64)> {
    let mut files = Vec::new();
    let mut bytes = 0;
    walk(game_dir, &mut |rel, len, skipped| {
        let wanted = match part_of(&rel) {
            Some("worlds") => opts.worlds,
            Some("backups") => opts.backups,
            Some("screenshots") => opts.screenshots,
            _ => true,
        };
        if !skipped && wanted {
            bytes += len;
            files.push(rel);
        }
    })?;
    Ok((files, bytes))
}

/// Copia la carpeta del juego al perfil nuevo. Bloqueante: llamarlo con `spawn_blocking`.
pub fn copy(paths: &Paths, profile_id: &str, game_dir: &Path, opts: Options, on_progress: &dyn Fn(Progress)) -> Result<()> {
    if !game_dir.is_dir() {
        bail!("No se encontró la carpeta {}", game_dir.display());
    }
    let (files, bytes_total) = plan(game_dir, opts)?;
    let dest = paths.game_dir(profile_id);
    let files_total = files.len() as u64;
    let (mut bytes_done, mut last) = (0u64, std::time::Instant::now());
    on_progress(Progress { bytes_done: 0, bytes_total, files_done: 0, files_total });
    for (i, rel) in files.iter().enumerate() {
        let to = dest.join(rel);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        bytes_done += std::fs::copy(game_dir.join(rel), &to).with_context(|| format!("No se pudo copiar {}", rel.display()))?;
        if last.elapsed().as_millis() >= 150 || i + 1 == files.len() {
            last = std::time::Instant::now();
            on_progress(Progress { bytes_done: bytes_done.min(bytes_total), bytes_total, files_done: i as u64 + 1, files_total });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carpeta_elegida_a_mano() {
        let root = std::env::temp_dir().join(format!("quark-pick-{}", crate::mc::profiles::now_ms()));
        // Prism portable con la carpeta de instancias cambiada.
        let prism = root.join("PrismPortable");
        let inst = prism.join("mis-instancias").join("Pack");
        std::fs::create_dir_all(inst.join(".minecraft").join("mods")).unwrap();
        std::fs::write(prism.join("prismlauncher.cfg"), "InstanceDir=mis-instancias\n").unwrap();
        std::fs::write(inst.join("instance.cfg"), "name=Mi Pack\n").unwrap();
        std::fs::write(inst.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.77"}]}"#).unwrap();
        let f = scan_folder(&prism);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].name.as_str(), f[0].source.as_str(), f[0].mc_version.as_str()), ("Mi Pack", "prism", "1.21.1"));
        // La instancia sola también.
        assert_eq!(scan_folder(&inst)[0].name, "Mi Pack");
        // MultiMC
        let mmc = root.join("MultiMC");
        std::fs::create_dir_all(mmc.join("instances")).unwrap();
        std::fs::write(mmc.join("multimc.cfg"), "").unwrap();
        let i2 = mmc.join("instances").join("Viejo");
        std::fs::create_dir_all(i2.join("minecraft")).unwrap();
        std::fs::write(i2.join("instance.cfg"), "name=Viejo\n").unwrap();
        std::fs::write(i2.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#).unwrap();
        assert_eq!(scan_folder(&mmc)[0].source, "multimc");
        // Un perfil de CurseForge suelto y su carpeta Instances.
        let cfi = root.join("Instances");
        for n in ["A", "B"] {
            std::fs::create_dir_all(cfi.join(n)).unwrap();
            std::fs::write(cfi.join(n).join("minecraftinstance.json"), format!(r#"{{"name":"{n}","gameVersion":"1.20.1","baseModLoader":{{"name":"forge-47.2.0"}}}}"#)).unwrap();
        }
        assert_eq!(scan_folder(&cfi).len(), 2);
        let one = scan_folder(&cfi.join("B"));
        assert_eq!((one.len(), one[0].name.as_str()), (1, "B"));
        // Una carpeta cualquiera: nada.
        assert!(scan_folder(&root.join("Instances").join("A").join("x")).is_empty());
        let extra = vec![prism.to_string_lossy().into_owned()];
        assert!(scan_with(&extra).iter().any(|f| f.name == "Mi Pack"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn componentes_de_prism() {
        let pack = serde_json::json!({"components": [
            {"uid": "org.lwjgl3", "version": "3.3.1"},
            {"uid": "net.minecraft", "version": "1.20.1"},
            {"uid": "net.fabricmc.intermediary", "version": "1.20.1"},
            {"uid": "net.fabricmc.fabric-loader", "version": "0.15.11"}
        ]});
        assert_eq!(prism_components(&pack), ("1.20.1".into(), "fabric".into(), Some("0.15.11".into())));
        let vanilla = serde_json::json!({"components": [{"uid": "net.minecraft", "version": "1.21.1"}]});
        assert_eq!(prism_components(&vanilla), ("1.21.1".into(), "vanilla".into(), None));
    }

    #[test]
    fn cargador_de_curseforge() {
        assert_eq!(curse_loader("forge-47.2.0", "1.20.1"), ("forge".into(), Some("47.2.0".into())));
        assert_eq!(curse_loader("fabric-0.15.7-1.20.1", "1.20.1"), ("fabric".into(), Some("0.15.7".into())));
        assert_eq!(curse_loader("neoforge-21.1.77", "1.21.1"), ("neoforge".into(), Some("21.1.77".into())));
    }

    #[test]
    fn fecha_iso() {
        assert_eq!(chrono_ms("1970-01-02T00:00:00Z"), None);
        assert_eq!(chrono_ms("2024-05-01T12:00:00Z"), Some(1_714_521_600_000));
    }

    #[test]
    fn ini() {
        let t = "[General]\nname=Mi pack\niconKey=flame\nlastLaunchTime=1714521600000\n";
        assert_eq!(ini_get(t, "name").as_deref(), Some("Mi pack"));
        assert_eq!(ini_get(t, "iconKey").as_deref(), Some("flame"));
        assert_eq!(ini_get(t, "nada"), None);
    }

    #[test]
    fn no_copia_logs_ni_caches() {
        assert!(skip(Path::new("logs/latest.log")));
        assert!(skip(Path::new(".fabric/remappedJars/x.jar")));
        assert!(skip(Path::new("minecraftinstance.json")));
        assert!(skip(Path::new(".bobby/localhost/x.mca")));
        assert!(skip(Path::new("diorama/server-x/data.bin")));
        assert!(!skip(Path::new("diorama/config.json")));
        assert_eq!(part_of(Path::new("saves/Mundo/level.dat")), Some("worlds"));
        assert_eq!(part_of(Path::new("mods/a.jar")), None);
        assert!(!skip(Path::new("mods/sodium.jar")));
        assert!(!skip(Path::new("saves/Mundo/level.dat")));
        assert!(!skip(Path::new("config/sodium.json")));
    }
}
