//! Formato `.mrpack` de Modrinth (un zip): `modrinth.index.json` con los archivos a bajar y
//! las versiones de Minecraft y del cargador, más carpetas `overrides/` y `client-overrides/`
//! que se copian tal cual sobre la carpeta del juego.
//! https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use super::download::{self, Job};
use super::icons;
use super::modicons;
use super::install::{self, InstallEvent};
use super::modrinth::{self, Item};
use super::paths::Paths;
use super::profiles::{self, PackRef, Profile};

/// Dominios de los que el formato permite bajar archivos.
const ALLOWED_HOSTS: &[&str] = &["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"];

#[derive(Debug, Clone)]
pub struct PackIndex {
    pub name: String,
    pub version_id: String,
    pub files: Vec<PackFile>,
    pub deps: PackDeps,
}

#[derive(Debug, Clone)]
pub struct PackFile {
    pub path: String,
    pub sha1: String,
    pub urls: Vec<String>,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct PackDeps {
    pub minecraft: String,
    /// vanilla · fabric · forge · neoforge · quilt
    pub loader: String,
    pub loader_version: Option<String>,
}

impl PackDeps {
    pub fn supported(&self) -> bool {
        matches!(self.loader.as_str(), "vanilla" | "fabric" | "quilt" | "forge" | "neoforge")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIndex {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    files: Vec<RawFile>,
    #[serde(default)]
    dependencies: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFile {
    path: String,
    hashes: std::collections::HashMap<String, String>,
    #[serde(default)]
    env: Option<std::collections::HashMap<String, String>>,
    downloads: Vec<String>,
    #[serde(default)]
    file_size: u64,
}

/// Ruta relativa segura dentro de la carpeta del juego (sin `..`, sin raíz, sin unidad).
pub fn safe_rel(path: &str) -> Result<PathBuf> {
    let p = Path::new(path);
    if path.is_empty() || path.starts_with(['/', '\\']) || path.contains(':') {
        bail!("Ruta inválida en el modpack: {path}");
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => bail!("Ruta inválida en el modpack: {path}"),
        }
    }
    if out.as_os_str().is_empty() {
        bail!("Ruta inválida en el modpack: {path}");
    }
    Ok(out)
}

fn allowed_url(u: &str) -> bool {
    url::Url::parse(u).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h)))
}

fn open(bytes: &[u8]) -> Result<zip::ZipArchive<std::io::Cursor<&[u8]>>> {
    zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("El archivo no es un modpack válido (.mrpack)")
}

pub fn read_index(bytes: &[u8]) -> Result<PackIndex> {
    let mut zip = open(bytes)?;
    let mut json = String::new();
    zip.by_name("modrinth.index.json")
        .context("El archivo no es un modpack de Modrinth (falta modrinth.index.json)")?
        .read_to_string(&mut json)?;
    let raw: RawIndex = serde_json::from_str(&json).context("El índice del modpack está dañado")?;
    // Los overrides también se validan acá: un pack con rutas peligrosas se rechaza en el
    // resumen, antes de crear el perfil (no recién al extraer, con todo ya bajado).
    override_plan(&mut zip)?;

    let mut files = Vec::new();
    for f in raw.files {
        if f.env.as_ref().and_then(|e| e.get("client")).is_some_and(|c| c == "unsupported") {
            continue;
        }
        safe_rel(&f.path)?;
        let sha1 = f.hashes.get("sha1").cloned().context("Un archivo del modpack no tiene SHA-1")?;
        if f.downloads.is_empty() || !f.downloads.iter().all(|u| allowed_url(u)) {
            bail!("El modpack pide bajar {} de un sitio no permitido", f.path);
        }
        files.push(PackFile { path: f.path, sha1, urls: f.downloads, size: f.file_size });
    }

    let d = &raw.dependencies;
    let minecraft = d.get("minecraft").cloned().context("El modpack no dice qué versión de Minecraft usa")?;
    let (loader, loader_version) = [("fabric-loader", "fabric"), ("forge", "forge"), ("neoforge", "neoforge"), ("quilt-loader", "quilt")]
        .iter()
        .find_map(|(k, name)| d.get(*k).map(|v| (name.to_string(), Some(v.clone()))))
        .unwrap_or(("vanilla".into(), None));
    // Forge: algunos packs escriben `1.20.1-47.3.0`; Quark guarda solo `47.3.0`.
    let loader_version = match loader.as_str() {
        "forge" => loader_version.map(|v| super::forge::normalize(&minecraft, &v)),
        _ => loader_version,
    };
    Ok(PackIndex { name: raw.name, version_id: raw.version_id, files, deps: PackDeps { minecraft, loader, loader_version } })
}

/// `https://cdn.modrinth.com/data/<proyecto>/versions/<versión>/<archivo>` → (proyecto, versión).
pub fn modrinth_ids(u: &str) -> Option<(String, String)> {
    let url = url::Url::parse(u).ok()?;
    if url.host_str()? != "cdn.modrinth.com" {
        return None;
    }
    let seg: Vec<&str> = url.path_segments()?.collect();
    match seg.as_slice() {
        ["data", project, "versions", version, _, ..] => Some((project.to_string(), version.to_string())),
        _ => None,
    }
}

/// Archivos de `overrides/` y `client-overrides/` en el orden en que se copian (el segundo
/// pisa al primero), con su ruta ya validada: (orden, índice en el zip, ruta relativa).
fn override_plan<R: std::io::Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>) -> Result<Vec<(u8, usize, PathBuf)>> {
    let mut plan = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let (order, rest) = if let Some(r) = name.strip_prefix("overrides/") {
            (0, r)
        } else if let Some(r) = name.strip_prefix("client-overrides/") {
            (1, r)
        } else {
            continue;
        };
        plan.push((order, i, safe_rel(rest)?));
    }
    plan.sort_by_key(|(o, i, _)| (*o, *i));
    Ok(plan)
}

/// Copia una carpeta del zip (los overrides de un modpack de CurseForge, que pueden tener otro
/// nombre) a la carpeta del juego. Valida todas las rutas antes de escribir la primera.
pub fn extract_dir(bytes: &[u8], prefix: &str, game_dir: &Path) -> Result<u32> {
    let mut zip = open(bytes)?;
    let prefix = format!("{}/", prefix.trim_end_matches('/'));
    let mut plan = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        if let Some(rest) = f.name().strip_prefix(&prefix) {
            plan.push((i, safe_rel(rest)?));
        }
    }
    for (i, rel) in &plan {
        let mut f = zip.by_index(*i)?;
        let dest = game_dir.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        std::fs::write(&dest, data).with_context(|| format!("No se pudo escribir {}", dest.display()))?;
    }
    Ok(plan.len() as u32)
}

/// Copia `overrides/` y después `client-overrides/` (pisa) a la carpeta del juego.
/// Valida todas las rutas antes de escribir la primera.
pub fn extract_overrides(bytes: &[u8], game_dir: &Path) -> Result<u32> {
    let mut zip = open(bytes)?;
    let plan = override_plan(&mut zip)?;
    let mut written = std::collections::HashSet::new();
    for (_, i, rel) in plan {
        let mut f = zip.by_index(i)?;
        let dest = game_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        std::fs::write(&dest, data).with_context(|| format!("No se pudo escribir {}", dest.display()))?;
        written.insert(rel);
    }
    Ok(written.len() as u32)
}

/// Crea el perfil de un modpack (todavía sin bajar nada): versión y cargador del pack y RAM
/// según la cantidad de mods. Queda `pack_pending` hasta que `install_files` termina. Falla
/// antes de crear nada si el pack pide un cargador que Quark no soporta.
pub fn create_profile(paths: &Paths, index: &PackIndex, title: Option<String>, pack: PackRef) -> Result<Profile> {
    if !index.deps.supported() {
        bail!("Este modpack necesita {}: Quark todavía no lo soporta", index.deps.loader);
    }
    let name = title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| index.name.clone());
    let name = if name.trim().is_empty() { "Modpack".to_string() } else { name };
    let mut p = profiles::create(paths, &name, &index.deps.minecraft, &index.deps.loader, index.deps.loader_version.clone())?;
    let mods = index.files.iter().filter(|f| f.path.starts_with("mods/")).count();
    p.ram_mb = suggested_ram(mods);
    // Lo que el pack trae preconfigurado queda propio (la memoria: la que pide por sus mods);
    // lo que no define (Java) usa lo general.
    p.mem_global = false;
    p.java_global = true;
    let mut pack = pack;
    if pack.version_number.is_none() && !index.version_id.trim().is_empty() {
        pack.version_number = Some(index.version_id.clone());
    }
    p.pack = Some(pack);
    p.pack_pending = true;
    profiles::save(paths, &p)?;
    Ok(p)
}

/// Usa el ícono del pack como imagen propia del perfil. Si no baja, queda la textura al azar.
pub async fn apply_icon(client: &reqwest::Client, paths: &Paths, profile_id: &str, url: &str) {
    let Ok(resp) = client.get(url).send().await.and_then(|r| r.error_for_status()) else { return };
    let Ok(bytes) = resp.bytes().await else { return };
    if icons::save_custom(paths, profile_id, &bytes).is_ok() {
        if let Ok(mut p) = profiles::get(paths, profile_id) {
            p.icon = Some("custom:1".into());
            let _ = profiles::save(paths, &p);
        }
    }
}

/// Baja los archivos del pack a la carpeta del juego (SHA-1 verificado), copia los overrides y
/// registra en Contenido lo que viene de Modrinth. Devuelve cuántos archivos tiene el pack.
pub async fn install_files(client: &reqwest::Client, paths: &Paths, profile_id: &str, bytes: &[u8], emit: install::Emit) -> Result<usize> {
    let index = read_index(bytes)?;
    let game = paths.game_dir(profile_id);
    let mut jobs = Vec::new();
    let mut items = Vec::new();
    for f in &index.files {
        let rel = safe_rel(&f.path)?;
        jobs.push(Job { url: f.urls[0].clone(), path: game.join(&rel), sha1: Some(f.sha1.clone()), size: (f.size > 0).then_some(f.size) });
        let mut parts = f.path.splitn(2, '/');
        let (folder, file) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let kind = match folder {
            "mods" => "mod",
            "resourcepacks" => "resourcepack",
            "shaderpacks" => "shader",
            _ => continue,
        };
        if file.contains('/') {
            continue;
        }
        if let Some((project_id, version_id)) = modrinth_ids(&f.urls[0]) {
            let title = file.trim_end_matches(".jar").trim_end_matches(".zip").to_string();
            items.push(Item {
                project_id,
                version_id,
                title,
                version_number: String::new(),
                kind: kind.into(),
                file: file.into(),
                icon_url: None,
                enabled: true,
                dependency: false,
                author: None,
                published: None,
                world: None, off_by_version: None, updated_off: false,
            });
        }
    }
    let total = jobs.len();
    let id = profile_id.to_string();
    let e = emit.clone();
    // Etapa propia: la descarga de Minecraft ya llegó a 100 % y esta arranca de cero.
    download::run(client, jobs, Arc::new(move |progress| e(InstallEvent { id: id.clone(), stage: "pack", progress }))).await?;
    emit(InstallEvent { id: profile_id.into(), stage: "extract", progress: Default::default() });
    extract_overrides(bytes, &game)?;
    modrinth::add_items(paths, profile_id, items)?;
    // Título, ícono, versión y autor de cada mod para la pestaña Contenido. Si falla (sin red),
    // se completa al abrir Contenido.
    if let Ok(items) = modrinth::enrich(client, paths, profile_id).await {
        // Íconos a disco para que Contenido los muestre aunque no haya conexión
        modicons::prefetch(client, paths, &items).await;
    }
    let mut p = profiles::get(paths, profile_id)?;
    p.pack_pending = false;
    p.installed = true;
    profiles::save(paths, &p)?;
    emit(InstallEvent { id: profile_id.into(), stage: "done", progress: Default::default() });
    Ok(total)
}

pub fn suggested_ram(mods: usize) -> u32 {
    match mods {
        0..=50 => 4096,
        51..=150 => 6144,
        _ => 8192,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pack(index: serde_json::Value, extra: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("modrinth.index.json", o).unwrap();
            z.write_all(index.to_string().as_bytes()).unwrap();
            for (name, body) in extra {
                z.start_file(*name, o).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    fn file(path: &str, url: &str, client: &str) -> serde_json::Value {
        serde_json::json!({
            "path": path,
            "hashes": { "sha1": "a".repeat(40), "sha512": "b".repeat(128) },
            "env": { "client": client, "server": "required" },
            "downloads": [url],
            "fileSize": 100
        })
    }

    fn index(files: Vec<serde_json::Value>, deps: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "formatVersion": 1, "game": "minecraft", "versionId": "1.0", "name": "Pack", "files": files, "dependencies": deps })
    }

    const CDN: &str = "https://cdn.modrinth.com/data/AANobbMI/versions/abc123/sodium.jar";

    #[test]
    fn lee_indice_fabric() {
        let b = pack(index(vec![file("mods/sodium.jar", CDN, "required")], serde_json::json!({"minecraft":"1.21.10","fabric-loader":"0.17.3"})), &[]);
        let i = read_index(&b).unwrap();
        assert_eq!(i.name, "Pack");
        assert_eq!(i.deps.minecraft, "1.21.10");
        assert_eq!(i.deps.loader, "fabric");
        assert_eq!(i.deps.loader_version.as_deref(), Some("0.17.3"));
        assert!(i.deps.supported());
        assert_eq!(i.files[0].size, 100);
    }

    #[test]
    fn saltea_unsupported_en_cliente() {
        let b = pack(
            index(vec![file("mods/a.jar", CDN, "required"), file("mods/b.jar", CDN, "unsupported"), file("mods/c.jar", CDN, "optional")], serde_json::json!({"minecraft":"1.21.10"})),
            &[],
        );
        let i = read_index(&b).unwrap();
        assert_eq!(i.files.len(), 2);
        assert_eq!(i.deps.loader, "vanilla");
        assert!(i.deps.supported());
    }

    #[test]
    fn cargadores_soportados() {
        for (k, name, v) in [("forge", "forge", "47.3.0"), ("quilt-loader", "quilt", "0.30.2")] {
            let b = pack(index(vec![], serde_json::json!({"minecraft":"1.20.1", k: v})), &[]);
            let i = read_index(&b).unwrap();
            assert_eq!((i.deps.loader.as_str(), i.deps.loader_version.as_deref()), (name, Some(v)));
            assert!(i.deps.supported());
        }
        let b = pack(index(vec![], serde_json::json!({"minecraft":"1.20.1", "forge": "1.20.1-47.3.0"})), &[]);
        assert_eq!(read_index(&b).unwrap().deps.loader_version.as_deref(), Some("47.3.0"));
        let b = pack(index(vec![], serde_json::json!({"minecraft":"1.21.1", "neoforge": "21.1.77"})), &[]);
        let i = read_index(&b).unwrap();
        assert_eq!((i.deps.loader.as_str(), i.deps.loader_version.as_deref()), ("neoforge", Some("21.1.77")));
        assert!(i.deps.supported());
    }

    #[test]
    fn rechaza_rutas_peligrosas() {
        for bad in ["../x.jar", "C:/x.jar", "/x.jar", "mods/../../x.jar", "\\x.jar"] {
            let b = pack(index(vec![file(bad, CDN, "required")], serde_json::json!({"minecraft":"1.21.10"})), &[]);
            assert!(read_index(&b).is_err(), "aceptó {bad}");
        }
    }

    #[test]
    fn rechaza_dominio_raro() {
        let b = pack(index(vec![file("mods/x.jar", "https://evil.example/x.jar", "required")], serde_json::json!({"minecraft":"1.21.10"})), &[]);
        assert!(read_index(&b).is_err());
        let b = pack(index(vec![file("mods/x.jar", "http://cdn.modrinth.com/x.jar", "required")], serde_json::json!({"minecraft":"1.21.10"})), &[]);
        assert!(read_index(&b).is_err(), "aceptó http sin s");
    }

    #[test]
    fn ids_desde_cdn() {
        assert_eq!(modrinth_ids(CDN), Some(("AANobbMI".into(), "abc123".into())));
        assert_eq!(modrinth_ids("https://github.com/a/b/releases/download/1/x.jar"), None);
    }

    #[test]
    fn overrides_y_client_pisan() {
        let dir = std::env::temp_dir().join(format!("quark-test-{}", std::process::id()));
        let game = dir.join("game");
        let _ = std::fs::remove_dir_all(&dir);
        let idx = index(vec![], serde_json::json!({"minecraft":"1.21.10"}));
        let b = pack(idx.clone(), &[("overrides/config/a.txt", "1"), ("client-overrides/config/a.txt", "2"), ("overrides/options.txt", "x")]);
        assert_eq!(extract_overrides(&b, &game).unwrap(), 2); // config/a.txt cuenta una vez aunque se pise
        assert_eq!(std::fs::read_to_string(game.join("config/a.txt")).unwrap(), "2");

        let evil = pack(idx, &[("overrides/../evil.txt", "mal")]);
        assert!(extract_overrides(&evil, &game).is_err());
        assert!(!dir.join("evil.txt").exists());
        // Y se rechaza ya al leer el índice (antes de crear el perfil).
        assert!(read_index(&evil).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ram_por_mods() {
        assert_eq!(suggested_ram(50), 4096);
        assert_eq!(suggested_ram(51), 6144);
        assert_eq!(suggested_ram(150), 6144);
        assert_eq!(suggested_ram(151), 8192);
    }
}

#[cfg(test)]
mod install_tests {
    use super::*;

    fn tmp_paths(tag: &str) -> Paths {
        let dir = std::env::temp_dir().join(format!("quark-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Paths::new(dir)
    }

    fn idx(loader: &str) -> PackIndex {
        PackIndex {
            name: "Pack de prueba".into(),
            version_id: "1".into(),
            files: vec![],
            deps: PackDeps { minecraft: "1.21.10".into(), loader: loader.into(), loader_version: Some("0.17.3".into()) },
        }
    }

    #[test]
    fn perfil_nuevo_queda_pendiente_y_no_se_puede_jugar() {
        let paths = tmp_paths("pend");
        let pack = PackRef { source: "file".into(), project_id: None, version_id: None, version_number: None };
        let p = create_profile(&paths, &idx("fabric"), None, pack).unwrap();
        let saved = profiles::get(&paths, &p.id).unwrap();
        assert!(saved.pack_pending);
        // El número visible del pack sale del índice.
        assert_eq!(saved.pack.as_ref().and_then(|r| r.version_number.as_deref()), Some("1"));
        assert!(!saved.installed);
        assert!(profiles::ensure_ready(&saved).is_err());
        // Modpack nuevo: memoria propia (la del pack), Java general.
        assert!(!saved.mem_global && saved.java_global);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn cargador_desconocido_no_crea_perfil() {
        let paths = tmp_paths("raro");
        let pack = PackRef { source: "file".into(), project_id: None, version_id: None, version_number: None };
        let e = create_profile(&paths, &idx("liteloader"), None, pack).unwrap_err().to_string();
        assert!(e.contains("liteloader"), "{e}");
        assert!(profiles::list(&paths).is_empty());
        let _ = std::fs::remove_dir_all(&paths.root);
    }
}
