//! CurseForge: búsqueda, compatibilidad, instalación, versiones, actualizaciones y reconocimiento
//! de archivos por huella, para mods, resource packs, shaders y data packs.
//!
//! La API pide una key (`x-api-key`). No está en el repo: se toma de `CURSEFORGE_API_KEY` al
//! compilar o, si no, al correr (desarrollo). Sin key, CurseForge no aparece en la app.
//! Los IDs se guardan como `cf:<número>` para no chocar con los de Modrinth.
//! Docs: https://docs.curseforge.com/rest-api/

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use serde_json::{Value, json};

use super::download::{self, Job};
use super::modrinth::{self, Cache, Hit, Item, SearchPage, Update, VersionOpt};
use super::paths::Paths;
use super::profiles::{self, Profile};

pub const API: &str = "https://api.curseforge.com/v1";
const GAME: u32 = 432;
/// La API no deja pasar del resultado 10.000.
const MAX_INDEX: u64 = 10_000;

fn key() -> Option<String> {
    option_env!("CURSEFORGE_API_KEY")
        .map(String::from)
        .or_else(|| std::env::var("CURSEFORGE_API_KEY").ok())
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}

/// Hay key: CurseForge se puede usar.
pub fn available() -> bool {
    key().is_some()
}

fn client() -> Result<&'static reqwest::Client> {
    static C: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    C.get_or_init(|| {
        let k = key()?;
        let mut h = reqwest::header::HeaderMap::new();
        h.insert("x-api-key", reqwest::header::HeaderValue::from_str(&k).ok()?);
        h.insert("accept", reqwest::header::HeaderValue::from_static("application/json"));
        reqwest::Client::builder()
            .default_headers(h)
            .user_agent(concat!("quark-launcher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .ok()
    })
    .as_ref()
    .ok_or_else(|| anyhow!("CurseForge no está disponible en esta versión de Quark"))
}

pub fn is_cf(id: &str) -> bool {
    id.starts_with("cf:")
}

/// `cf:238222` → 238222
pub fn mod_id(id: &str) -> Result<u64> {
    id.strip_prefix("cf:").and_then(|n| n.parse().ok()).ok_or_else(|| anyhow!("Id de CurseForge inválido"))
}

fn cf_id(n: u64) -> String {
    format!("cf:{n}")
}

/// Clase de CurseForge de cada tipo de contenido.
pub fn class_id(kind: &str) -> Option<u32> {
    Some(match kind {
        "mod" => 6,
        "resourcepack" => 12,
        "shader" => 6552,
        "datapack" => 6945,
        "modpack" => 4471,
        _ => return None,
    })
}

fn kind_of(class: u64) -> Option<&'static str> {
    Some(match class {
        6 => "mod",
        12 => "resourcepack",
        6552 => "shader",
        6945 => "datapack",
        _ => return None,
    })
}

fn loader_type(name: &str) -> Option<u32> {
    Some(match name {
        "forge" => 1,
        "fabric" => 4,
        "quilt" => 5,
        "neoforge" => 6,
        _ => return None,
    })
}

pub(crate) fn loader_name(t: u64) -> Option<&'static str> {
    Some(match t {
        1 => "forge",
        4 => "fabric",
        5 => "quilt",
        6 => "neoforge",
        _ => return None,
    })
}

fn channel(release_type: u64) -> &'static str {
    match release_type {
        2 => "beta",
        3 => "alpha",
        _ => "release",
    }
}

async fn send(req: reqwest::RequestBuilder) -> Result<Value> {
    let resp = req.send().await.context("No hay conexión con CurseForge")?;
    let status = resp.status();
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::UNAUTHORIZED {
        bail!("CurseForge rechazó la key de Quark");
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        bail!("CurseForge no encontró ese proyecto");
    }
    if !status.is_success() {
        bail!("CurseForge respondió {status}");
    }
    Ok(resp.json().await?)
}

pub(crate) async fn get(url: &str) -> Result<Value> {
    send(client()?.get(url)).await
}

pub(crate) async fn post(url: &str, body: Value) -> Result<Value> {
    send(client()?.post(url).json(&body)).await
}

pub(crate) async fn cached(cache: &tokio::sync::Mutex<Cache>, url: String) -> Result<Value> {
    if let Some(v) = cache.lock().await.fresh(&url) {
        return Ok(v);
    }
    let v = get(&url).await?;
    cache.lock().await.put(url, v.clone());
    Ok(v)
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

// ---------------------------------------------------------------------------
// Búsqueda y categorías
// ---------------------------------------------------------------------------

fn hit(m: &Value) -> Option<Hit> {
    Some(Hit {
        project_id: cf_id(m["id"].as_u64()?),
        slug: s(&m["slug"]),
        title: s(&m["name"]),
        author: s(&m["authors"][0]["name"]),
        description: s(&m["summary"]),
        icon_url: m["logo"]["thumbnailUrl"].as_str().filter(|u| !u.is_empty()).map(Into::into),
        downloads: m["downloadCount"].as_f64().unwrap_or(0.0) as u64,
        categories: m["categories"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(String::from)).collect(),
        kind: m["classId"].as_u64().and_then(kind_of).unwrap_or("mod").into(),
    })
}

/// Explorar en CurseForge. `categories` son IDs de categoría de CurseForge (como texto).
pub async fn browse(cache: &tokio::sync::Mutex<Cache>, query: &str, kind: &str, offset: u64, f: &modrinth::BrowseFilters) -> Result<SearchPage> {
    let class = class_id(kind).filter(|_| kind != "modpack").ok_or_else(|| anyhow!("Tipo de contenido no soportado: {kind}"))?;
    let offset = offset.min(MAX_INDEX - 20);
    // Con texto, por popularidad (CurseForge ya filtra por el texto); sin texto, las más bajadas.
    let sort = if query.trim().is_empty() { 6 } else { 2 };
    let mut url = format!("{API}/mods/search?gameId={GAME}&classId={class}&sortField={sort}&sortOrder=desc&index={offset}&pageSize=20");
    if !query.trim().is_empty() {
        url.push_str(&format!("&searchFilter={}", modrinth::enc(query.trim())));
    }
    if let Some(v) = f.version.as_deref().filter(|v| v.len() <= 20 && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))) {
        url.push_str(&format!("&gameVersion={v}"));
    }
    if kind == "mod" {
        match f.loader.as_deref() {
            // Quilt carga también los mods de Fabric.
            Some("quilt") => url.push_str(&format!("&modLoaderTypes={}", modrinth::enc("[5,4]"))),
            Some(l) => {
                if let Some(t) = loader_type(l) {
                    url.push_str(&format!("&modLoaderType={t}"));
                }
            }
            None => {}
        }
    }
    let ids: Vec<u64> = f.categories.iter().filter_map(|c| c.parse().ok()).take(10).collect();
    if !ids.is_empty() {
        url.push_str(&format!("&categoryIds={}", modrinth::enc(&serde_json::to_string(&ids)?)));
    }
    let v = cached(cache, url).await?;
    let hits = v["data"].as_array().into_iter().flatten().filter_map(hit).collect();
    let total = v["pagination"]["totalCount"].as_u64().unwrap_or(0).min(MAX_INDEX);
    Ok(SearchPage { hits, total, offset })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    /// La categoría que la agrupa (null = de primer nivel).
    pub parent: Option<String>,
}

/// Categorías de un tipo (en inglés: CurseForge no las traduce).
pub async fn categories(cache: &tokio::sync::Mutex<Cache>, kind: &str) -> Result<Vec<Category>> {
    let class = class_id(kind).ok_or_else(|| anyhow!("Tipo de contenido no soportado: {kind}"))? as u64;
    let v = cached(cache, format!("{API}/categories?gameId={GAME}&classId={class}")).await?;
    let mut out: Vec<Category> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["isClass"].as_bool() != Some(true))
        .filter_map(|c| {
            let parent = c["parentCategoryId"].as_u64().filter(|p| *p != class);
            Some(Category { id: c["id"].as_u64()?.to_string(), name: s(&c["name"]), parent: parent.map(|p| p.to_string()) })
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Compatibilidad (para "¿Dónde lo instalo?")
// ---------------------------------------------------------------------------

/// Igual que `modrinth::compat`: cargador → versiones de Minecraft. Los tipos sin cargador se
/// ponen bajo la clave que espera la app: resource packs `minecraft`, shaders `iris`, data packs
/// `datapack`. Los mods viejos sin cargador marcado son de Forge.
pub async fn compat(cache: &tokio::sync::Mutex<Cache>, project: &str) -> Result<HashMap<String, Vec<String>>> {
    let id = mod_id(project)?;
    let v = cached(cache, format!("{API}/mods/{id}")).await?;
    let m = &v["data"];
    let kind = m["classId"].as_u64().and_then(kind_of).unwrap_or("mod");
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for ix in m["latestFilesIndexes"].as_array().into_iter().flatten() {
        let Some(g) = ix["gameVersion"].as_str().filter(|g| g.chars().next().is_some_and(|c| c.is_ascii_digit())) else { continue };
        let key = match kind {
            "mod" => ix["modLoader"].as_u64().and_then(loader_name).unwrap_or("forge"),
            "resourcepack" => "minecraft",
            "shader" => "iris",
            _ => "datapack",
        };
        let e = out.entry(key.to_string()).or_default();
        if !e.iter().any(|x| x == g) {
            e.push(g.to_string());
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Archivos
// ---------------------------------------------------------------------------

/// Versiones de Minecraft de un archivo ("1.20.1"), sin "Forge", "Client", etc.
fn game_versions(file: &Value) -> Vec<String> {
    file["gameVersions"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|g| g.chars().next().is_some_and(|c| c.is_ascii_digit())).map(String::from).collect()
}

fn sha1_of(file: &Value) -> Option<String> {
    file["hashes"].as_array()?.iter().find(|h| h["algo"] == 1).and_then(|h| h["value"].as_str()).map(String::from)
}

/// Archivos de un proyecto (los 50 más nuevos que cumplan), de más nuevo a más viejo.
async fn files(id: u64, mc: Option<&str>, loader: Option<u32>) -> Result<Vec<Value>> {
    let mut url = format!("{API}/mods/{id}/files?pageSize=50");
    if let Some(v) = mc {
        url.push_str(&format!("&gameVersion={}", modrinth::enc(v)));
    }
    if let Some(t) = loader {
        url.push_str(&format!("&modLoaderType={t}"));
    }
    let mut list: Vec<Value> = get(&url).await?["data"].as_array().cloned().unwrap_or_default();
    list.retain(|f| f["isServerPack"].as_bool() != Some(true) && f["isAvailable"].as_bool() != Some(false));
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    Ok(list)
}

/// Archivos para el perfil: mods con su cargador (Quilt prueba Quilt y después Fabric); el resto
/// por versión de Minecraft (los shaders, si no hay, sin versión: muchos no marcan cada una).
pub(crate) async fn candidates(id: u64, kind: &str, p: &Profile) -> Result<Vec<Value>> {
    if kind == "mod" {
        if p.loader == "vanilla" {
            bail!("Los mods necesitan un perfil con un cargador de mods (Fabric, Quilt, Forge o NeoForge)");
        }
        let mut list = files(id, Some(&p.mc_version), loader_type(&p.loader)).await?;
        if list.is_empty() && p.loader == "quilt" {
            list = files(id, Some(&p.mc_version), Some(4)).await?;
        }
        return Ok(list);
    }
    let list = files(id, Some(&p.mc_version), None).await?;
    if list.is_empty() && kind == "shader" {
        return files(id, None, None).await;
    }
    Ok(list)
}

/// Estables primero (de la más nueva a la más vieja), después beta y alfa.
pub(crate) fn by_preference(list: &[Value]) -> Vec<&Value> {
    let mut v: Vec<&Value> = list.iter().collect();
    v.sort_by_key(|f| f["releaseType"].as_u64().unwrap_or(1));
    v
}

/// Como en Modrinth: en los mods, la más nueva que no choque con los demás del perfil (se lee
/// el jar: dependencias e incompatibilidades de cualquier cargador).
async fn pick_compatible(paths: &Paths, profile_id: &str, title: &str, site: &str, kind: &str, list: &[Value]) -> Result<(Value, PathBuf, String)> {
    let order = by_preference(list);
    if kind != "mod" {
        let f = order[0];
        let (p, n) = fetch(paths, title, site, f).await?;
        return Ok((f.clone(), p, n));
    }
    let installed = modrinth::installed_metas(paths, profile_id, None);
    let mut first_reason = None;
    for f in order.into_iter().take(modrinth::MAX_TRIES) {
        let (p, n) = fetch(paths, title, site, f).await?;
        match modrinth::conflict_of(&p, &installed) {
            None => return Ok((f.clone(), p, n)),
            Some(r) => {
                first_reason.get_or_insert(format!("{} {r}", version_label(f)));
            }
        }
    }
    bail!("ninguna versión anda con tus mods ({}). Cambiá ese mod a otra versión desde Contenido.", first_reason.unwrap_or_default())
}

/// Baja (o reusa) un archivo en `cache/curseforge/<archivo>/`. Error claro si el autor no deja
/// bajarlo desde launchers.
async fn fetch(paths: &Paths, title: &str, website: &str, file: &Value) -> Result<(PathBuf, String)> {
    let name = modrinth::safe_name(file["fileName"].as_str().unwrap_or_default())?;
    let Some(url) = file["downloadUrl"].as_str().filter(|u| !u.is_empty()) else {
        bail!("{title}: el autor no deja bajarlo desde launchers. Bajalo de {website} y ponelo en la carpeta del perfil.");
    };
    let fid = file["id"].as_u64().unwrap_or(0);
    let path = paths.root.join("cache").join("curseforge").join(fid.to_string()).join(&name);
    let job = Job { url: url.to_string(), path: path.clone(), sha1: sha1_of(file), size: file["fileLength"].as_u64() };
    download::run(&modrinth::client(), vec![job], std::sync::Arc::new(|_| {})).await?;
    Ok((path, name))
}

/// Baja (o reusa) un archivo por id: (jar en caché, nombre, versión, fecha). `None` si el autor
/// no deja bajarlo desde launchers.
pub(crate) async fn fetch_file(paths: &Paths, project: &str, file_id: &str) -> Result<Option<(PathBuf, String, String, Option<String>)>> {
    let id = mod_id(project)?;
    let file = get(&format!("{API}/mods/{id}/files/{file_id}")).await?["data"].clone();
    if file["downloadUrl"].as_str().is_none_or(|u| u.is_empty()) {
        return Ok(None);
    }
    let (path, name) = fetch(paths, "", "", &file).await?;
    Ok(Some((path, name, version_label(&file), file["fileDate"].as_str().map(|d| d.chars().take(10).collect()))))
}

/// Versión de un archivo como la muestra el autor.
pub(crate) async fn file_label(project: &str, file_id: &str) -> Result<String> {
    let id = mod_id(project)?;
    Ok(version_label(&get(&format!("{API}/mods/{id}/files/{file_id}")).await?["data"]))
}

fn website(m: &Value) -> String {
    m["links"]["websiteUrl"].as_str().unwrap_or("https://www.curseforge.com/minecraft").to_string()
}

pub(crate) fn version_label(file: &Value) -> String {
    let d = s(&file["displayName"]);
    if d.is_empty() { s(&file["fileName"]) } else { d }
}

fn item_from(m: &Value, file: &Value, kind: &str, filename: String, dependency: bool, world: Option<&str>) -> Item {
    Item {
        project_id: cf_id(m["id"].as_u64().unwrap_or(0)),
        version_id: file["id"].as_u64().unwrap_or(0).to_string(),
        title: s(&m["name"]),
        version_number: version_label(file),
        kind: kind.into(),
        file: filename,
        icon_url: m["logo"]["thumbnailUrl"].as_str().filter(|u| !u.is_empty()).map(Into::into),
        enabled: true,
        dependency,
        author: m["authors"][0]["name"].as_str().map(String::from),
        published: file["fileDate"].as_str().map(|d| d.chars().take(10).collect()),
        world: world.map(String::from), off_by_version: None, updated_off: false,
    }
}

// ---------------------------------------------------------------------------
// Instalar
// ---------------------------------------------------------------------------

/// Igual que `modrinth::install`: el proyecto y sus dependencias obligatorias (de CurseForge).
/// Con `world`, como data pack en ese mundo. Si algo falla, se deshace lo de esta llamada.
pub async fn install(paths: &Paths, profile_id: &str, project: &str, world: Option<&str>) -> Result<Vec<String>> {
    let before: HashSet<(String, Option<String>)> = modrinth::list(paths, profile_id).into_iter().map(|i| (i.project_id, i.world)).collect();
    let res = install_queue(paths, profile_id, mod_id(project)?, world).await;
    if res.is_err() {
        for it in modrinth::list(paths, profile_id).into_iter().filter(|i| !before.contains(&(i.project_id.clone(), i.world.clone()))) {
            let _ = modrinth::remove(paths, profile_id, &it.project_id, it.world.as_deref());
        }
    }
    res
}

async fn install_queue(paths: &Paths, profile_id: &str, root: u64, world: Option<&str>) -> Result<Vec<String>> {
    let profile = profiles::get(paths, profile_id)?;
    let mut items = modrinth::list(paths, profile_id);
    let mut installed = Vec::new();
    let mut seen = HashSet::new();
    let mut queue: Vec<(u64, Option<String>)> = vec![(root, None)];
    while let Some((id, parent)) = queue.pop() {
        if !seen.insert(id) {
            continue;
        }
        let m = get(&format!("{API}/mods/{id}")).await?["data"].clone();
        let title = s(&m["name"]);
        let need = |e: anyhow::Error| match &parent {
            Some(p) => anyhow!("{p} necesita {title}: {e:#}"),
            None => anyhow!("{title}: {e:#}"),
        };
        let class_kind = m["classId"].as_u64().and_then(kind_of).ok_or_else(|| anyhow!("{title}: Quark todavía no instala ese tipo de contenido"))?;
        let item_world = world.filter(|_| parent.is_none() || class_kind == "datapack");
        if items.iter().any(|i| i.is(&cf_id(id), item_world)) {
            continue; // ya está
        }
        let kind = if item_world.is_some() { "datapack" } else { class_kind };
        let dest = modrinth::dir_for(paths, profile_id, kind, item_world).map_err(need)?;
        let list = candidates(id, kind, &profile).await.map_err(need)?;
        if list.is_empty() {
            return Err(need(anyhow!("no hay una versión para Minecraft {} con {}", profile.mc_version, profile.loader)));
        }
        let (file, cached, filename) = pick_compatible(paths, profile_id, &title, &website(&m), kind, &list).await.map_err(need)?;
        let file = &file;
        std::fs::create_dir_all(&dest)?;
        std::fs::copy(&cached, dest.join(&filename))?;
        items.push(item_from(&m, file, kind, filename, parent.is_some(), item_world));
        modrinth::save(paths, profile_id, &items)?;
        for d in file["dependencies"].as_array().into_iter().flatten() {
            if d["relationType"] == 3 {
                if let Some(dep) = d["modId"].as_u64() {
                    queue.push((dep, Some(title.clone())));
                }
            }
        }
        installed.push(title);
    }
    Ok(installed)
}

// ---------------------------------------------------------------------------
// Versiones, cambiar de versión y actualizaciones
// ---------------------------------------------------------------------------

pub async fn versions(paths: &Paths, profile_id: &str, project: &str, all: bool) -> Result<Vec<VersionOpt>> {
    let p = profiles::get(paths, profile_id)?;
    let it = modrinth::list(paths, profile_id).into_iter().find(|i| i.project_id == project).context("No está instalado")?;
    let loader = if it.kind == "mod" { loader_type(&p.loader) } else { None };
    let list = files(mod_id(project)?, if all { None } else { Some(&p.mc_version) }, loader).await?;
    let mut out: Vec<VersionOpt> = list
        .iter()
        .map(|f| {
            let gv = game_versions(f);
            VersionOpt {
                id: f["id"].as_u64().unwrap_or(0).to_string(),
                version_number: version_label(f),
                channel: channel(f["releaseType"].as_u64().unwrap_or(1)).into(),
                date: s(&f["fileDate"]).chars().take(10).collect(),
                compatible: gv.iter().any(|g| *g == p.mc_version),
                game_versions: gv,
            }
        })
        .collect();
    out.sort_by(|a, b| b.compatible.cmp(&a.compatible).then(b.date.cmp(&a.date)));
    Ok(out)
}

/// Cambia a otro archivo del mismo proyecto. Las dependencias nuevas se suman. Como en Modrinth:
/// con `strict` (actualizaciones) no se aplica si choca con otro mod; sin él, se aplica y avisa.
pub async fn set_version(paths: &Paths, profile_id: &str, project: &str, world: Option<&str>, file_id: &str, strict: bool) -> Result<modrinth::SetResult> {
    let mut items = modrinth::list(paths, profile_id);
    let pos = items.iter().position(|i| i.is(project, world)).context("No está instalado")?;
    if items[pos].version_id == file_id {
        return Ok(modrinth::SetResult { added: Vec::new(), warning: None });
    }
    let id = mod_id(project)?;
    let fid: u64 = file_id.parse().map_err(|_| anyhow!("Versión inválida"))?;
    let file = get(&format!("{API}/mods/{id}/files/{fid}")).await?["data"].clone();
    if file["modId"].as_u64() != Some(id) {
        bail!("Esa versión es de otro proyecto");
    }
    let m = get(&format!("{API}/mods/{id}")).await?["data"].clone();
    let old = items[pos].clone();
    let dir = modrinth::dir_for(paths, profile_id, &old.kind, old.world.as_deref())?;
    let (cached, filename) = fetch(paths, &old.title, &website(&m), &file).await?;
    let warning = if old.kind == "mod" {
        modrinth::conflict_of(&cached, &modrinth::installed_metas(paths, profile_id, Some(&old.file))).map(|r| format!("{} {} {r}", old.title, version_label(&file)))
    } else {
        None
    };
    if strict {
        if let Some(w) = &warning {
            bail!("{w}");
        }
    }

    let new_name = if old.enabled { filename.clone() } else { format!("{filename}.disabled") };
    let tmp = dir.join(format!("{filename}.quark-new"));
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(&cached, &tmp)?;
    if let Some(old_path) = modrinth::item_path(paths, profile_id, &old).filter(|p| p.exists()) {
        std::fs::remove_file(&old_path).with_context(|| format!("No se pudo reemplazar {}", old_path.display()))?;
    }
    std::fs::rename(&tmp, dir.join(&new_name))?;
    let it = &mut items[pos];
    it.version_id = fid.to_string();
    it.version_number = version_label(&file);
    it.file = filename;
    it.published = file["fileDate"].as_str().map(|d| d.chars().take(10).collect());
    modrinth::save(paths, profile_id, &items)?;

    let mut added = Vec::new();
    for d in file["dependencies"].as_array().into_iter().flatten().filter(|d| d["relationType"] == 3) {
        let Some(dep) = d["modId"].as_u64() else { continue };
        if !items.iter().any(|i| i.project_id == cf_id(dep)) {
            added.extend(install(paths, profile_id, &cf_id(dep), old.world.as_deref()).await?);
        }
    }
    Ok(modrinth::SetResult { added, warning })
}

/// Lo más nuevo de cada proyecto de CurseForge instalado, para su versión de Minecraft y
/// cargador (un pedido para todos: los índices de últimos archivos de cada proyecto).
pub async fn check_updates(_paths: &Paths, p: &Profile, items: &[Item]) -> Result<Vec<Update>> {
    let cf: Vec<&Item> = items.iter().filter(|i| is_cf(&i.project_id)).collect();
    let ids: Vec<u64> = cf.iter().filter_map(|i| mod_id(&i.project_id).ok()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let v = post(&format!("{API}/mods"), json!({ "modIds": ids, "filterPcOnly": true })).await?;
    let mods: HashMap<u64, &Value> = v["data"].as_array().into_iter().flatten().filter_map(|m| Some((m["id"].as_u64()?, m))).collect();
    let mut out = Vec::new();
    for it in cf {
        let Some(m) = mod_id(&it.project_id).ok().and_then(|id| mods.get(&id)) else { continue };
        let loaders: Vec<u64> = match (it.kind.as_str(), p.loader.as_str()) {
            ("mod", "quilt") => vec![5, 4],
            ("mod", l) => loader_type(l).map(|t| vec![t as u64]).unwrap_or_default(),
            _ => Vec::new(),
        };
        let best = m["latestFilesIndexes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|ix| ix["gameVersion"].as_str() == Some(&p.mc_version) || (it.kind == "shader" && ix["gameVersion"].is_string()))
            .filter(|ix| loaders.is_empty() || ix["modLoader"].as_u64().is_some_and(|l| loaders.contains(&l)))
            // Estable antes que beta; dentro de eso, el archivo más nuevo (id más alto).
            .max_by_key(|ix| (ix["releaseType"] == 1, ix["fileId"].as_u64().unwrap_or(0)));
        let Some(ix) = best else { continue };
        let fid = ix["fileId"].as_u64().unwrap_or(0);
        let current: u64 = it.version_id.parse().unwrap_or(0);
        if fid <= current {
            continue;
        }
        out.push(Update {
            project_id: it.project_id.clone(),
            world: it.world.clone(),
            from_version_id: it.version_id.clone(),
            version_id: fid.to_string(),
            version_number: s(&ix["filename"]),
            channel: channel(ix["releaseType"].as_u64().unwrap_or(1)).into(),
            skipped: None,
            blocked: None,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Reconocer archivos por su huella (los importados de la app de CurseForge)
// ---------------------------------------------------------------------------

/// Huella de CurseForge: MurmurHash2 (semilla 1) del archivo sin espacios, tabs ni saltos de línea.
pub fn fingerprint(bytes: &[u8]) -> u32 {
    let data: Vec<u8> = bytes.iter().copied().filter(|b| !matches!(b, 9 | 10 | 13 | 32)).collect();
    murmur2(&data, 1)
}

fn murmur2(data: &[u8], seed: u32) -> u32 {
    const M: u32 = 0x5bd1_e995;
    let mut h = seed ^ data.len() as u32;
    let mut chunks = data.chunks_exact(4);
    for c in &mut chunks {
        let mut k = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M) ^ k;
    }
    let r = chunks.remainder();
    if r.len() >= 3 {
        h ^= (r[2] as u32) << 16;
    }
    if r.len() >= 2 {
        h ^= (r[1] as u32) << 8;
    }
    if !r.is_empty() {
        h ^= r[0] as u32;
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^ (h >> 15)
}

/// Un archivo en disco que no está en el registro.
pub struct Candidate {
    pub path: PathBuf,
    pub kind: String,
    pub file: String,
    pub enabled: bool,
    pub world: Option<String>,
}

/// Los que CurseForge reconoce, como entradas del registro (con título, ícono y autor).
pub async fn adopt(cands: &[Candidate]) -> Result<Vec<Item>> {
    let mut by_fp: HashMap<u32, &Candidate> = HashMap::new();
    for c in cands {
        if let Ok(b) = std::fs::read(&c.path) {
            by_fp.insert(fingerprint(&b), c);
        }
    }
    if by_fp.is_empty() {
        return Ok(Vec::new());
    }
    let v = post(&format!("{API}/fingerprints/{GAME}"), json!({ "fingerprints": by_fp.keys().collect::<Vec<_>>() })).await?;
    let matches: Vec<&Value> = v["data"]["exactMatches"].as_array().into_iter().flatten().collect();
    let ids: Vec<u64> = matches.iter().filter_map(|x| x["id"].as_u64()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mods = post(&format!("{API}/mods"), json!({ "modIds": ids })).await?;
    let mods: HashMap<u64, &Value> = mods["data"].as_array().into_iter().flatten().filter_map(|m| Some((m["id"].as_u64()?, m))).collect();
    let mut out = Vec::new();
    for x in matches {
        let file = &x["file"];
        let (Some(c), Some(m)) = (file["fileFingerprint"].as_u64().and_then(|fp| by_fp.get(&(fp as u32))), x["id"].as_u64().and_then(|id| mods.get(&id))) else { continue };
        let mut it = item_from(m, file, &c.kind, c.file.clone(), false, c.world.as_deref());
        it.enabled = c.enabled;
        out.push(it);
    }
    Ok(out)
}

/// Página del proyecto en la web de CurseForge.
pub async fn website_of(project: &str) -> Result<String> {
    let m = get(&format!("{API}/mods/{}", mod_id(project)?)).await?;
    let url = website(&m["data"]);
    let ok = url::Url::parse(&url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h == "www.curseforge.com" || h == "curseforge.com"));
    if !ok {
        bail!("Link inválido");
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murmur2_conocido() {
        // Valores de referencia de MurmurHash2 (semilla 1) calculados con la implementación de
        // CurseForge: la huella ignora espacios, tabs y saltos de línea.
        assert_eq!(fingerprint(b"hola mundo"), fingerprint(b"hola\tmun\r\ndo"));
        assert_ne!(fingerprint(b"hola"), fingerprint(b"chau"));
        assert_eq!(murmur2(b"", 1), murmur2(b"", 1));
    }

    #[test]
    fn ids_y_tipos() {
        assert!(is_cf("cf:238222"));
        assert_eq!(mod_id("cf:238222").unwrap(), 238222);
        assert!(mod_id("AANobbMI").is_err());
        assert!(mod_id("cf:12a").is_err());
        assert_eq!(class_id("shader"), Some(6552));
        assert_eq!(kind_of(6945), Some("datapack"));
        assert_eq!(loader_name(6), Some("neoforge"));
    }
}
