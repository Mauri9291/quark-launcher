//! Modrinth: búsqueda e instalación de mods, resource packs y shaders en un perfil.
//! API abierta (sin key). Pide un User-Agent propio y permite ~300 pedidos por minuto.
//! Docs: https://docs.modrinth.com/api/

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::curseforge;
use super::download::{self, Job};
use super::fabricmeta::{self, ModMeta};
use super::paths::Paths;
use super::profiles::{self, Profile};

pub(crate) const API: &str = "https://api.modrinth.com/v2";
const USER_AGENT: &str = concat!("Mauri9291/quark-launcher/", env!("CARGO_PKG_VERSION"), " (github.com/Mauri9291/quark-launcher)");
const CACHE_TTL: Duration = Duration::from_secs(300);

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
        .expect("cliente http de Modrinth")
}

/// mod · resourcepack · shader (los data packs van dentro de un mundo: ver `dir_for`)
pub fn folder_for(kind: &str) -> Option<&'static str> {
    match kind {
        "mod" => Some("mods"),
        "resourcepack" => Some("resourcepacks"),
        "shader" => Some("shaderpacks"),
        _ => None,
    }
}

/// Tipos que se buscan e instalan desde Explorar.
pub fn browsable(kind: &str) -> bool {
    folder_for(kind).is_some() || kind == "datapack"
}

/// Carpeta donde va un contenido: `mods/`, `resourcepacks/`, `shaderpacks/` o, en un data pack,
/// `saves/<mundo>/datapacks/` (Minecraft no tiene data packs para todos los mundos).
pub(crate) fn dir_for(paths: &Paths, profile: &str, kind: &str, world: Option<&str>) -> Result<PathBuf> {
    let game = paths.game_dir(profile);
    if kind == "datapack" {
        let w = world.context("Los data packs van dentro de un mundo: elegí cuál")?;
        let w = safe_name(w)?;
        let save = game.join("saves").join(&w);
        if !save.is_dir() {
            bail!("No existe el mundo «{w}»");
        }
        return Ok(save.join("datapacks"));
    }
    Ok(game.join(folder_for(kind).context("Tipo sin carpeta")?))
}

/// Qué "loader" de Modrinth corresponde a cada tipo de contenido en este perfil.
fn loaders_for(kind: &str, profile: &Profile) -> Result<Vec<String>> {
    match kind {
        "mod" => {
            if profile.loader == "vanilla" {
                bail!("Los mods necesitan un perfil con un cargador de mods (Fabric, Quilt, Forge o NeoForge)");
            }
            // Quilt carga también los mods de Fabric.
            if profile.loader == "quilt" {
                return Ok(vec!["quilt".into(), "fabric".into()]);
            }
            Ok(vec![profile.loader.clone()])
        }
        "resourcepack" => Ok(vec!["minecraft".into()]),
        "datapack" => Ok(vec!["datapack".into()]),
        "shader" => {
            if profile.loader == "vanilla" {
                bail!("Los shaders necesitan un perfil con un cargador de mods (y el mod Iris u OptiFine)");
            }
            Ok(vec!["iris".into(), "optifine".into(), "canvas".into()])
        }
        other => bail!("Tipo de contenido no soportado: {other}"),
    }
}

// ---------------------------------------------------------------------------
// Pedidos (con un reintento si Modrinth pide esperar) y caché corta
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Cache {
    map: HashMap<String, (Instant, Value)>,
}

impl Cache {
    /// Lo guardado para `key` si tiene menos de 5 minutos.
    pub(crate) fn fresh(&self, key: &str) -> Option<Value> {
        self.map.get(key).filter(|(at, _)| at.elapsed() < CACHE_TTL).map(|(_, v)| v.clone())
    }
    pub(crate) fn put(&mut self, key: String, v: Value) {
        if self.map.len() > 300 {
            self.map.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        }
        self.map.insert(key, (Instant::now(), v));
    }
}

pub(crate) async fn get_json(client: &reqwest::Client, url: &str) -> Result<Value> {
    for attempt in 0..2 {
        let resp = client.get(url).send().await.context("No hay conexión con Modrinth")?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && attempt == 0 {
            let wait = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(5)
                .min(30);
            tokio::time::sleep(Duration::from_secs(wait)).await;
            continue;
        }
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            bail!("Modrinth no encontró ese proyecto");
        }
        if !status.is_success() {
            bail!("Modrinth respondió {status}");
        }
        return Ok(resp.json().await?);
    }
    bail!("Modrinth está recibiendo demasiados pedidos: probá en un rato")
}

pub(crate) async fn cached(client: &reqwest::Client, cache: &tokio::sync::Mutex<Cache>, url: String) -> Result<Value> {
    if let Some((at, v)) = cache.lock().await.map.get(&url) {
        if at.elapsed() < CACHE_TTL {
            return Ok(v.clone());
        }
    }
    let v = get_json(client, &url).await?;
    let mut c = cache.lock().await;
    if c.map.len() > 300 {
        c.map.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
    }
    c.map.insert(url, (Instant::now(), v.clone()));
    Ok(v)
}

pub(crate) fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

// ---------------------------------------------------------------------------
// Búsqueda
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub categories: Vec<String>,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    pub total: u64,
    pub offset: u64,
}

/// Filtros de Explorar (sin perfil): categorías (todas a la vez), versión de Minecraft y cargador.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrowseFilters {
    pub categories: Vec<String>,
    pub version: Option<String>,
    pub loader: Option<String>,
}

/// Un valor seguro para un facet (categorías como `512x+`, `8x-`, versiones como `1.20.1`).
fn facet_value(v: &str) -> bool {
    !v.is_empty() && v.len() <= 40 && v.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+ ".contains(c))
}

fn browse_facets(kind: &str, f: &BrowseFilters) -> Vec<Vec<String>> {
    let mut out = vec![vec![format!("project_type:{kind}")]];
    for c in f.categories.iter().filter(|c| facet_value(c)) {
        out.push(vec![format!("categories:{c}")]);
    }
    if let Some(v) = f.version.as_deref().filter(|v| facet_value(v)) {
        out.push(vec![format!("versions:{v}")]);
    }
    // El cargador solo filtra mods (los shaders dicen iris/optifine; los resource packs, nada).
    if kind == "mod" {
        match f.loader.as_deref() {
            // Quilt carga también los mods de Fabric.
            Some("quilt") => out.push(vec!["categories:quilt".into(), "categories:fabric".into()]),
            Some(l @ ("fabric" | "forge" | "neoforge")) => out.push(vec![format!("categories:{l}")]),
            _ => {}
        }
    }
    out
}

/// Buscar en Modrinth sin atarse a un perfil (Explorar): el perfil se elige al instalar.
pub async fn browse(client: &reqwest::Client, cache: &tokio::sync::Mutex<Cache>, query: &str, kind: &str, offset: u64, f: &BrowseFilters) -> Result<SearchPage> {
    if !browsable(kind) {
        bail!("Tipo de contenido no soportado: {kind}");
    }
    let facets = serde_json::to_string(&browse_facets(kind, f))?;
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = format!("{API}/search?query={}&facets={}&index={index}&limit=20&offset={offset}", enc(query.trim()), enc(&facets));
    let v = cached(client, cache, url).await?;
    Ok(parse_page(&v, offset))
}

/// Con qué versiones de Minecraft anda un proyecto, por cargador (`fabric` → [1.21.1, …]).
/// Los resource packs dicen `minecraft`; los shaders, `iris`/`optifine`/`canvas`.
pub async fn compat(client: &reqwest::Client, cache: &tokio::sync::Mutex<Cache>, project_id: &str) -> Result<HashMap<String, Vec<String>>> {
    if project_id.is_empty() || !project_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        bail!("Id inválido");
    }
    let v = cached(client, cache, format!("{API}/project/{project_id}/version")).await?;
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for ver in v.as_array().into_iter().flatten() {
        let games: Vec<String> = ver["game_versions"].as_array().into_iter().flatten().filter_map(|g| g.as_str().map(String::from)).collect();
        for l in ver["loaders"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let e = out.entry(l.to_string()).or_default();
            for g in &games {
                if !e.contains(g) {
                    e.push(g.clone());
                }
            }
        }
    }
    Ok(out)
}

fn parse_page(v: &Value, offset: u64) -> SearchPage {
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    let hits = v["hits"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|h| Hit {
                    project_id: s(&h["project_id"]),
                    slug: s(&h["slug"]),
                    title: s(&h["title"]),
                    author: s(&h["author"]),
                    description: s(&h["description"]),
                    icon_url: h["icon_url"].as_str().filter(|u| !u.is_empty()).map(Into::into),
                    downloads: h["downloads"].as_u64().unwrap_or(0),
                    categories: h["display_categories"]
                        .as_array()
                        .or(h["categories"].as_array())
                        .map(|c| c.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                        .unwrap_or_default(),
                    kind: s(&h["project_type"]),
                })
                .collect()
        })
        .unwrap_or_default();
    SearchPage { hits, total: v["total_hits"].as_u64().unwrap_or(0), offset }
}

// ---------------------------------------------------------------------------
// Contenido instalado en un perfil (`instances/<id>/content.json`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub project_id: String,
    pub version_id: String,
    pub title: String,
    pub version_number: String,
    pub kind: String,
    pub file: String,
    pub icon_url: Option<String>,
    pub enabled: bool,
    /// Se instaló como dependencia de otro.
    #[serde(default)]
    pub dependency: bool,
    /// Usuario de Modrinth dueño del proyecto.
    #[serde(default)]
    pub author: Option<String>,
    /// Fecha de publicación de la versión instalada (AAAA-MM-DD).
    #[serde(default)]
    pub published: Option<String>,
    /// Data packs: carpeta del mundo (dentro de `saves/`) donde está.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    /// Lo apagó un cambio de versión (la versión de Minecraft de antes): se vuelve a prender solo
    /// si en otro cambio de versión vuelve a ser compatible. Lo apagado a mano no lleva marca.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_by_version: Option<String>,
    /// Estaba apagado por el usuario y un cambio de versión lo actualizó (sigue apagado).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub updated_off: bool,
}

impl Item {
    /// Es este proyecto en este lugar (un data pack puede estar en varios mundos del perfil).
    pub fn is(&self, project: &str, world: Option<&str>) -> bool {
        self.project_id == project && self.world.as_deref() == world
    }
}

fn content_file(paths: &Paths, profile: &str) -> PathBuf {
    paths.instance_dir(profile).join("content.json")
}

pub fn list(paths: &Paths, profile: &str) -> Vec<Item> {
    std::fs::read(content_file(paths, profile))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Suma entradas al registro sin repetir proyecto (lo instalado por un modpack).
pub fn add_items(paths: &Paths, profile: &str, new: Vec<Item>) -> Result<()> {
    let mut items = list(paths, profile);
    for it in new {
        if !items.iter().any(|i| i.is(&it.project_id, it.world.as_deref())) {
            items.push(it);
        }
    }
    save(paths, profile, &items)
}

pub(crate) fn save(paths: &Paths, profile: &str, items: &[Item]) -> Result<()> {
    std::fs::write(content_file(paths, profile), serde_json::to_vec_pretty(items)?)?;
    Ok(())
}

pub(crate) fn item_path(paths: &Paths, profile: &str, it: &Item) -> Option<PathBuf> {
    let dir = dir_for(paths, profile, &it.kind, it.world.as_deref()).ok()?;
    let name = if it.enabled { it.file.clone() } else { format!("{}.disabled", it.file) };
    Some(dir.join(name))
}

/// Nombre de archivo seguro (sin rutas).
pub(crate) fn safe_name(name: &str) -> Result<String> {
    let n = std::path::Path::new(name).file_name().and_then(|f| f.to_str()).unwrap_or_default();
    if n.is_empty() || n.starts_with('.') {
        bail!("Nombre de archivo inválido: {name}");
    }
    Ok(n.to_string())
}

pub fn remove(paths: &Paths, profile: &str, project_id: &str, world: Option<&str>) -> Result<()> {
    let mut items = list(paths, profile);
    if let Some(pos) = items.iter().position(|i| i.is(project_id, world)) {
        let it = items.remove(pos);
        if let Some(p) = item_path(paths, profile, &it) {
            let _ = std::fs::remove_file(p);
        }
        save(paths, profile, &items)?;
    }
    Ok(())
}

pub fn toggle(paths: &Paths, profile: &str, project_id: &str, world: Option<&str>, enabled: bool) -> Result<()> {
    let mut items = list(paths, profile);
    let Some(it) = items.iter_mut().find(|i| i.is(project_id, world)) else { bail!("No está instalado") };
    if it.enabled == enabled {
        return Ok(());
    }
    let from = item_path(paths, profile, it).context("Tipo sin carpeta")?;
    it.enabled = enabled;
    let to = item_path(paths, profile, it).context("Tipo sin carpeta")?;
    std::fs::rename(&from, &to).with_context(|| format!("No se pudo renombrar {}", from.display()))?;
    // A mano: las marcas del cambio de versión ya no valen.
    it.off_by_version = None;
    it.updated_off = false;
    save(paths, profile, &items)
}

/// Marcas del cambio de versión en un ítem del registro (ver `Item::off_by_version`).
pub fn set_marks(paths: &Paths, profile: &str, project_id: &str, world: Option<&str>, off_by_version: Option<String>, updated_off: bool) -> Result<()> {
    let mut items = list(paths, profile);
    let Some(it) = items.iter_mut().find(|i| i.is(project_id, world)) else { bail!("No está instalado") };
    it.off_by_version = off_by_version;
    it.updated_off = updated_off;
    save(paths, profile, &items)
}

// ---------------------------------------------------------------------------
// Instalación (con dependencias obligatorias y chequeo de compatibilidad)
// ---------------------------------------------------------------------------

/// Cuántas versiones probar como máximo antes de rendirse (cada prueba baja un jar).
pub(crate) const MAX_TRIES: usize = 8;

/// Versiones para la versión de Minecraft y el cargador del perfil, ordenadas para elegir:
/// primero las estables (de la más nueva a la más vieja), después las beta y alfa.
async fn candidates(client: &reqwest::Client, project: &str, kind: &str, profile: &Profile) -> Result<Vec<Value>> {
    let arr = candidate_list(client, project, kind, profile).await?;
    if arr.is_empty() {
        bail!("No hay una versión para Minecraft {} con {}", profile.mc_version, profile.loader);
    }
    Ok(arr)
}

/// Como `candidates`, pero sin versiones no es un error (lista vacía).
pub(crate) async fn candidate_list(client: &reqwest::Client, project: &str, kind: &str, profile: &Profile) -> Result<Vec<Value>> {
    let loaders = serde_json::to_string(&loaders_for(kind, profile)?)?;
    let games = serde_json::to_string(&[&profile.mc_version])?;
    let url = format!("{API}/project/{project}/version?loaders={}&game_versions={}", enc(&loaders), enc(&games));
    let mut arr = get_json(client, &url).await?.as_array().cloned().unwrap_or_default();
    arr.sort_by(|a, b| {
        let rel = |v: &Value| v["version_type"] == "release";
        rel(b).cmp(&rel(a)).then(b["date_published"].as_str().cmp(&a["date_published"].as_str()))
    });
    Ok(arr)
}

/// Archivo principal de una versión de Modrinth: (url, nombre, sha1, tamaño).
pub(crate) fn primary_file(version: &Value) -> Result<(String, String, Option<String>, Option<u64>)> {
    let files = version["files"].as_array().cloned().unwrap_or_default();
    let f = files
        .iter()
        .find(|f| f["primary"].as_bool() == Some(true))
        .or(files.first())
        .ok_or_else(|| anyhow!("La versión no trae archivos"))?;
    Ok((
        f["url"].as_str().context("Archivo sin url")?.into(),
        safe_name(f["filename"].as_str().unwrap_or_default())?,
        f["hashes"]["sha1"].as_str().map(Into::into),
        f["size"].as_u64(),
    ))
}

async fn fetch_file(client: &reqwest::Client, url: String, dest: PathBuf, sha1: Option<String>, size: Option<u64>) -> Result<()> {
    download::run(client, vec![Job { url, path: dest, sha1, size }], std::sync::Arc::new(|_| {})).await
}

/// Baja (o reusa) el jar de una versión en `cache/modrinth/<versión>/`. Devuelve (ruta, nombre).
async fn fetch_cached(client: &reqwest::Client, paths: &Paths, version: &Value) -> Result<(PathBuf, String)> {
    let (url, filename, sha1, size) = primary_file(version)?;
    let vid = safe_name(version["id"].as_str().unwrap_or("sin-id"))?;
    let path = paths.root.join("cache").join("modrinth").join(vid).join(&filename);
    fetch_file(client, url, path.clone(), sha1, size).await?;
    Ok((path, filename))
}

/// Número de una versión (como lo muestra el autor).
pub(crate) async fn version_number_of(client: &reqwest::Client, version_id: &str) -> Result<String> {
    Ok(get_json(client, &format!("{API}/version/{version_id}")).await?["version_number"].as_str().unwrap_or_default().to_string())
}

/// Baja (o reusa) una versión por id: (jar en caché, nombre de archivo, número de versión, fecha).
pub(crate) async fn fetch_version(client: &reqwest::Client, paths: &Paths, version_id: &str) -> Result<(PathBuf, String, String, Option<String>)> {
    let version = get_json(client, &format!("{API}/version/{version_id}")).await?;
    let (path, file) = fetch_cached(client, paths, &version).await?;
    Ok((
        path,
        file,
        version["version_number"].as_str().unwrap_or_default().into(),
        version["date_published"].as_str().map(|d| d.chars().take(10).collect()),
    ))
}

/// Metadatos de los mods activos del perfil (también los copiados a mano), de cualquier cargador,
/// salvo el archivo `skip` (el del mod que se está cambiando).
/// También incluye el cargador del perfil, para revisar lo que piden los mods.
pub(crate) fn installed_metas(paths: &Paths, profile_id: &str, skip: Option<&str>) -> Vec<ModMeta> {
    let mut out: Vec<ModMeta> = profiles::get(paths, profile_id)
        .ok()
        .and_then(|p| fabricmeta::loader_meta_for(&p.loader, p.loader_version.as_deref()?))
        .into_iter()
        .collect();
    let dir = paths.game_dir(profile_id).join("mods");
    let Ok(rd) = std::fs::read_dir(&dir) else { return out };
    out.extend(
        rd.flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".jar"))
            .filter(|e| skip.is_none_or(|s| e.file_name().to_string_lossy() != s))
            .filter_map(|e| fabricmeta::read_jar(&e.path())),
    );
    out
}

/// Motivo por el que una versión (ya bajada) no anda con el perfil, si lo hay.
pub(crate) fn conflict_of(jar: &std::path::Path, installed: &[ModMeta]) -> Option<String> {
    fabricmeta::read_jar(jar).and_then(|m| fabricmeta::conflict(&m, installed))
}

/// Elige la versión más nueva (estable primero) que no choque con lo instalado.
/// Devuelve la versión, el jar en caché y su nombre de archivo.
async fn pick_version(
    client: &reqwest::Client,
    paths: &Paths,
    profile: &Profile,
    project: &str,
    kind: &str,
    title: &str,
) -> Result<(Value, PathBuf, String)> {
    let list = candidates(client, project, kind, profile).await.map_err(|e| anyhow!("{title}: {e:#}"))?;
    if kind != "mod" {
        let (p, f) = fetch_cached(client, paths, &list[0]).await?;
        return Ok((list[0].clone(), p, f));
    }
    let installed = installed_metas(paths, &profile.id, None);
    let mut first_reason = None;
    for v in list.iter().take(MAX_TRIES) {
        let (p, f) = fetch_cached(client, paths, v).await?;
        match conflict_of(&p, &installed) {
            None => return Ok((v.clone(), p, f)),
            Some(r) => {
                first_reason.get_or_insert(format!("{} {r}", v["version_number"].as_str().unwrap_or("?")));
            }
        }
    }
    bail!(
        "{title}: ninguna versión para {} anda con tus mods ({}). Cambiá ese mod a otra versión desde Contenido.",
        profile.mc_version,
        first_reason.unwrap_or_default()
    )
}

/// Dependencias obligatorias de una versión que todavía no están en el perfil.
fn missing_deps(version: &Value, items: &[Item]) -> Vec<String> {
    version["dependencies"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|d| d["dependency_type"] == "required")
        .filter_map(|d| d["project_id"].as_str().map(String::from))
        .filter(|pid| !items.iter().any(|i| &i.project_id == pid))
        .collect()
}

pub(crate) fn date_of(version: &Value) -> Option<String> {
    version["date_published"].as_str().map(|d| d.chars().take(10).collect())
}

/// Usuario dueño del proyecto (o el primero del equipo).
pub(crate) async fn author_of(client: &reqwest::Client, project: &str) -> Option<String> {
    let members = get_json(client, &format!("{API}/project/{project}/members")).await.ok()?;
    let arr = members.as_array()?;
    let pick = arr.iter().find(|m| m["role"] == "Owner" || m["is_owner"] == true).or(arr.first())?;
    pick["user"]["username"].as_str().map(String::from)
}

/// Instala un proyecto y sus dependencias obligatorias. Devuelve los títulos instalados.
/// Con `world`, se instala como data pack en ese mundo (y las dependencias que también son data
/// packs; las que son mods van al perfil). Sin `world`, según el tipo del proyecto (un data pack que
/// también se publica como mod para el cargador del perfil entra como mod).
pub async fn install(client: &reqwest::Client, paths: &Paths, profile_id: &str, project: &str, world: Option<&str>) -> Result<Vec<String>> {
    install_many(client, paths, profile_id, vec![(project.to_string(), None)], world).await
}

/// Si algo de la cola falla (una dependencia que no anda en este perfil), se deshace lo que se
/// instaló en esta misma llamada: no queda un mod o data pack a medias, sin lo que necesita.
async fn install_many(
    client: &reqwest::Client,
    paths: &Paths,
    profile_id: &str,
    queue: Vec<(String, Option<String>)>,
    world: Option<&str>,
) -> Result<Vec<String>> {
    let before: std::collections::HashSet<(String, Option<String>)> = list(paths, profile_id).into_iter().map(|i| (i.project_id, i.world)).collect();
    let res = install_queue(client, paths, profile_id, queue, world).await;
    if res.is_err() {
        for it in list(paths, profile_id).into_iter().filter(|i| !before.contains(&(i.project_id.clone(), i.world.clone()))) {
            let _ = remove(paths, profile_id, &it.project_id, it.world.as_deref());
        }
    }
    res
}

/// Cola de (proyecto, título de quien lo pide si es dependencia).
async fn install_queue(
    client: &reqwest::Client,
    paths: &Paths,
    profile_id: &str,
    mut queue: Vec<(String, Option<String>)>,
    world: Option<&str>,
) -> Result<Vec<String>> {
    let profile = profiles::get(paths, profile_id)?;
    let mut items = list(paths, profile_id);
    let mut installed = Vec::new();
    let mut seen = std::collections::HashSet::new();

    while let Some((pid, parent)) = queue.pop() {
        let is_dep = parent.is_some();
        if !seen.insert(pid.clone()) {
            continue;
        }
        let info = get_json(client, &format!("{API}/project/{pid}")).await?;
        let real_id = info["id"].as_str().unwrap_or(&pid).to_string();
        let title = info["title"].as_str().unwrap_or(&pid).to_string();
        // Modrinth dice "mod" también en los data packs: se distinguen por sus cargadores.
        let loaders: Vec<&str> = info["loaders"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let is_dp = loaders.contains(&"datapack");
        let item_world = world.filter(|_| !is_dep || is_dp);
        // Ya está (en ese mundo, si es un data pack; si no, en el perfil).
        if items.iter().any(|i| i.is(&real_id, item_world)) {
            continue;
        }
        let kind = if item_world.is_some() { "datapack".to_string() } else { info["project_type"].as_str().unwrap_or("mod").to_string() };
        let fits_profile = loaders.iter().any(|l| *l == profile.loader || (profile.loader == "quilt" && *l == "fabric"));
        let need = |e: anyhow::Error| match &parent {
            Some(p) => {
                let msg = format!("{e:#}");
                anyhow!("{p} necesita {title}: {}", msg.strip_prefix(&format!("{title}: ")).unwrap_or(&msg))
            }
            None => e,
        };
        if item_world.is_none() && is_dp && !fits_profile {
            return Err(need(anyhow!("{title}: es un data pack, va dentro de un mundo. Instalalo desde Explorar y elegí el mundo.")));
        }
        if !browsable(&kind) {
            bail!("Quark todavía no instala contenido de tipo «{kind}»");
        }
        let dest_dir = dir_for(paths, profile_id, &kind, item_world)?;

        let (version, cached, filename) = pick_version(client, paths, &profile, &real_id, &kind, &title).await.map_err(need)?;
        std::fs::create_dir_all(&dest_dir)?;
        std::fs::copy(&cached, dest_dir.join(&filename))?;

        items.push(Item {
            project_id: real_id.clone(),
            version_id: version["id"].as_str().unwrap_or_default().into(),
            title: title.clone(),
            version_number: version["version_number"].as_str().unwrap_or_default().into(),
            kind,
            file: filename,
            icon_url: info["icon_url"].as_str().filter(|u| !u.is_empty()).map(Into::into),
            enabled: true,
            dependency: is_dep,
            author: author_of(client, &real_id).await,
            published: date_of(&version),
            world: item_world.map(String::from), off_by_version: None, updated_off: false,
        });
        save(paths, profile_id, &items)?;
        queue.extend(missing_deps(&version, &items).into_iter().map(|d| (d, Some(title.clone()))));
        installed.push(title);
    }
    Ok(installed)
}

/// Le falta algo que se completa desde Modrinth. Lo que trae un modpack entra sin número de
/// versión, título real ni ícono (el índice del pack solo da el nombre del archivo).
fn needs_enrich(it: &Item) -> bool {
    !curseforge::is_cf(&it.project_id) && it.version_number.is_empty() || it.author.is_none() || it.published.is_none()
}

/// Pide `/{endpoint}?ids=[...]` en tandas (la API acepta listas, no hace falta un pedido por mod).
async fn bulk(client: &reqwest::Client, endpoint: &str, ids: &[String]) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for chunk in ids.chunks(100) {
        let v = get_json(client, &format!("{API}/{endpoint}?ids={}", enc(&serde_json::to_string(chunk)?))).await?;
        out.extend(v.as_array().cloned().unwrap_or_default());
    }
    Ok(out)
}

/// Completa título, ícono, número de versión, autor y fecha de lo que no los tiene
/// (contenido de modpacks y lo instalado antes de que existieran esos campos).
/// Tres pedidos en total: proyectos, versiones y equipos.
/// Archivos de contenido que están en disco pero no en el registro (importados de otro launcher o
/// copiados a mano): se buscan en Modrinth por SHA-1 y los que aparecen se suman a Contenido.
/// Los que Modrinth no conoce quedan en disco (el juego los carga igual) pero no se listan.
pub async fn adopt(client: &reqwest::Client, paths: &Paths, profile_id: &str) -> Result<usize> {
    let known: std::collections::HashSet<String> = list(paths, profile_id).into_iter().map(|i| i.file).collect();
    // sha1 → (tipo, archivo, activo, mundo, ruta)
    let mut by_hash: HashMap<String, (String, String, bool, Option<String>, PathBuf)> = HashMap::new();
    let game = paths.game_dir(profile_id);
    let mut dirs: Vec<(PathBuf, &str, Option<String>)> =
        [("mods", "mod"), ("resourcepacks", "resourcepack"), ("shaderpacks", "shader")].into_iter().map(|(f, k)| (game.join(f), k, None)).collect();
    // Los data packs de cada mundo.
    if let Ok(rd) = std::fs::read_dir(game.join("saves")) {
        for e in rd.flatten().filter(|e| e.path().join("datapacks").is_dir()) {
            dirs.push((e.path().join("datapacks"), "datapack", Some(e.file_name().to_string_lossy().into_owned())));
        }
    }
    for (dir, kind, world) in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let (file, enabled) = match name.strip_suffix(".disabled") {
                Some(f) => (f.to_string(), false),
                None => (name.clone(), true),
            };
            let lower = file.to_lowercase();
            // Solo jars y zips: los .txt/.rpo de al lado son ajustes de otros mods.
            if known.contains(&file) || !(lower.ends_with(".jar") || lower.ends_with(".zip")) {
                continue;
            }
            let Ok(bytes) = std::fs::read(e.path()) else { continue };
            by_hash.insert(download::sha1_hex(&bytes), (kind.to_string(), file, enabled, world.clone(), e.path()));
        }
    }
    if by_hash.is_empty() {
        return Ok(0);
    }
    let hashes: Vec<&String> = by_hash.keys().collect();
    let found: HashMap<String, Value> = client
        .post(format!("{API}/version_files"))
        .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| anyhow!("No hay conexión con Modrinth"))?
        .json()
        .await?;
    let mut items = Vec::new();
    // Lo que Modrinth no conoce se busca en CurseForge por su huella (si hay key).
    let rest: Vec<curseforge::Candidate> = by_hash
        .iter()
        .filter(|(h, _)| !found.contains_key(*h))
        .map(|(_, (kind, file, enabled, world, path))| curseforge::Candidate { path: path.clone(), kind: kind.clone(), file: file.clone(), enabled: *enabled, world: world.clone() })
        .collect();
    if !rest.is_empty() && curseforge::available() {
        if let Ok(mut cf) = curseforge::adopt(&rest).await {
            items.append(&mut cf);
        }
    }
    for (hash, v) in found {
        let (Some((kind, file, enabled, world, _)), Some(project_id), Some(version_id)) = (by_hash.get(&hash), v["project_id"].as_str(), v["id"].as_str()) else { continue };
        items.push(Item {
            project_id: project_id.into(),
            version_id: version_id.into(),
            title: file.trim_end_matches(".jar").trim_end_matches(".zip").to_string(),
            version_number: String::new(),
            kind: kind.clone(),
            file: file.clone(),
            icon_url: None,
            enabled: *enabled,
            dependency: false,
            author: None,
            published: None,
            world: world.clone(), off_by_version: None, updated_off: false,
        });
    }
    if items.is_empty() {
        return Ok(0);
    }
    // Lo que de verdad se sumó (un proyecto que está como mod y como data pack cuenta una vez).
    let before = list(paths, profile_id).len();
    add_items(paths, profile_id, items)?;
    Ok(list(paths, profile_id).len() - before)
}

pub async fn enrich(client: &reqwest::Client, paths: &Paths, profile_id: &str) -> Result<Vec<Item>> {
    let mut items = list(paths, profile_id);
    let missing: Vec<usize> = (0..items.len()).filter(|&i| needs_enrich(&items[i])).collect();
    if missing.is_empty() {
        return Ok(items);
    }
    let pids: Vec<String> = missing.iter().map(|&i| items[i].project_id.clone()).collect();
    let vids: Vec<String> = missing.iter().map(|&i| items[i].version_id.clone()).collect();
    let projects: HashMap<String, Value> =
        bulk(client, "projects", &pids).await?.into_iter().filter_map(|p| Some((p["id"].as_str()?.to_string(), p))).collect();
    let versions: HashMap<String, Value> =
        bulk(client, "versions", &vids).await?.into_iter().filter_map(|v| Some((v["id"].as_str()?.to_string(), v))).collect();

    // Autor = dueño del equipo de cada proyecto (o el primer miembro)
    let mut teams: Vec<String> = projects.values().filter_map(|p| p["team"].as_str().map(String::from)).collect();
    teams.sort();
    teams.dedup();
    let owners: HashMap<String, String> = bulk(client, "teams", &teams)
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|members| {
            let arr = members.as_array()?;
            let pick = arr.iter().find(|m| m["role"] == "Owner" || m["is_owner"] == true).or(arr.first())?;
            Some((pick["team_id"].as_str()?.to_string(), pick["user"]["username"].as_str()?.to_string()))
        })
        .collect();

    for &i in &missing {
        let it = &mut items[i];
        if let Some(p) = projects.get(&it.project_id) {
            if let Some(t) = p["title"].as_str().filter(|t| !t.is_empty()) {
                it.title = t.into();
            }
            if it.icon_url.is_none() {
                it.icon_url = p["icon_url"].as_str().filter(|u| !u.is_empty()).map(Into::into);
            }
            if it.author.is_none() {
                it.author = p["team"].as_str().and_then(|t| owners.get(t)).cloned();
            }
        }
        if let Some(v) = versions.get(&it.version_id) {
            if it.version_number.is_empty() {
                it.version_number = v["version_number"].as_str().unwrap_or_default().into();
            }
            if it.published.is_none() {
                it.published = date_of(v);
            }
        }
    }
    save(paths, profile_id, &items)?;
    Ok(items)
}

// ---------------------------------------------------------------------------
// Versiones y actualizaciones
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionOpt {
    pub id: String,
    pub version_number: String,
    /// release · beta · alpha
    pub channel: String,
    pub date: String,
    /// Versiones de Minecraft para las que está publicada.
    pub game_versions: Vec<String>,
    /// Está publicada para la versión de Minecraft del perfil.
    pub compatible: bool,
}

fn version_opt(v: &Value, mc: &str) -> VersionOpt {
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    let game_versions: Vec<String> = v["game_versions"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    VersionOpt {
        id: s(&v["id"]),
        version_number: s(&v["version_number"]),
        channel: v["version_type"].as_str().unwrap_or("release").into(),
        date: s(&v["date_published"]).chars().take(10).collect(),
        compatible: game_versions.iter().any(|g| g == mc),
        game_versions,
    }
}

/// Versiones de un proyecto para el cargador del perfil, de la más nueva a la más vieja.
/// `all = false`: solo las publicadas para la versión de Minecraft del perfil.
/// `all = true`: todas (las de otras versiones de Minecraft vienen con `compatible = false`).
pub async fn versions(client: &reqwest::Client, paths: &Paths, profile_id: &str, project: &str, all: bool) -> Result<Vec<VersionOpt>> {
    let profile = profiles::get(paths, profile_id)?;
    let it = list(paths, profile_id).into_iter().find(|i| i.project_id == project).context("No está instalado")?;
    let loaders = serde_json::to_string(&loaders_for(&it.kind, &profile)?)?;
    let mut url = format!("{API}/project/{project}/version?loaders={}", enc(&loaders));
    if !all {
        url.push_str(&format!("&game_versions={}", enc(&serde_json::to_string(&[&profile.mc_version])?)));
    }
    let arr = get_json(client, &url).await?;
    let mut out: Vec<VersionOpt> =
        arr.as_array().map(|a| a.iter().map(|v| version_opt(v, &profile.mc_version)).collect()).unwrap_or_default();
    // Primero las de esta versión de Minecraft; dentro de cada grupo, la más nueva arriba.
    out.sort_by(|a, b| b.compatible.cmp(&a.compatible).then(b.date.cmp(&a.date)));
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetResult {
    /// Dependencias que se agregaron.
    pub added: Vec<String>,
    /// La versión elegida choca con otro mod (se aplica igual: la eligió el usuario).
    pub warning: Option<String>,
}

/// Cambia un proyecto instalado a otra versión (más nueva o más vieja) y suma dependencias nuevas.
/// `strict` (actualizaciones): si la versión choca con lo que hay ahora, no se aplica y da error.
/// Sin `strict` (elegir a mano): se aplica igual y vuelve el aviso.
pub async fn set_version(client: &reqwest::Client, paths: &Paths, profile_id: &str, project: &str, world: Option<&str>, version_id: &str, strict: bool) -> Result<SetResult> {
    let mut items = list(paths, profile_id);
    let pos = items.iter().position(|i| i.is(project, world)).context("No está instalado")?;
    if items[pos].version_id == version_id {
        return Ok(SetResult { added: Vec::new(), warning: None });
    }
    let version = get_json(client, &format!("{API}/version/{version_id}")).await?;
    if version["project_id"].as_str() != Some(project) {
        bail!("Esa versión es de otro proyecto");
    }
    let old = items[pos].clone();
    let dir = dir_for(paths, profile_id, &old.kind, old.world.as_deref())?;
    let (cached, filename) = fetch_cached(client, paths, &version).await.map_err(|e| anyhow!("{}: {e:#}", old.title))?;

    let warning = if old.kind == "mod" {
        conflict_of(&cached, &installed_metas(paths, profile_id, Some(&old.file)))
            .map(|r| format!("{} {} {r}", old.title, version["version_number"].as_str().unwrap_or("")))
    } else {
        None
    };
    if strict {
        if let Some(w) = &warning {
            bail!("{w}");
        }
    }

    // Se copia la nueva y recién después se borra la vieja.
    let new_name = if old.enabled { filename.clone() } else { format!("{filename}.disabled") };
    let old_path = item_path(paths, profile_id, &old).context("Tipo sin carpeta")?;
    let tmp = dir.join(format!("{filename}.quark-new"));
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(&cached, &tmp)?;
    if old_path.exists() {
        std::fs::remove_file(&old_path).with_context(|| format!("No se pudo reemplazar {}", old_path.display()))?;
    }
    std::fs::rename(&tmp, dir.join(&new_name))?;

    let it = &mut items[pos];
    it.version_id = version["id"].as_str().unwrap_or(version_id).into();
    it.version_number = version["version_number"].as_str().unwrap_or_default().into();
    it.file = filename;
    it.published = date_of(&version);
    save(paths, profile_id, &items)?;

    let deps = missing_deps(&version, &items);
    let added = if deps.is_empty() {
        Vec::new()
    } else {
        install_many(client, paths, profile_id, deps.into_iter().map(|d| (d, Some(old.title.clone()))).collect(), old.world.as_deref()).await?
    };
    Ok(SetResult { added, warning })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub project_id: String,
    /// Data packs: el mundo de la entrada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    /// Versión instalada cuando se comprobó: si cambió (se actualizó o se eligió otra), el aviso
    /// guardado ya no vale.
    #[serde(default)]
    pub from_version_id: String,
    pub version_id: String,
    pub version_number: String,
    pub channel: String,
    /// Se saltó una versión más nueva porque chocaba: "0.9.3 no anda con Iris 1.11.7".
    pub skipped: Option<String>,
    /// No hay ninguna más nueva que ande: no se ofrece actualizar.
    pub blocked: Option<String>,
}

/// Cada cuánto se vuelve a comprobar solo al abrir Contenido (el botón fuerza la comprobación).
pub const UPDATES_TTL_MS: u64 = 6 * 60 * 60 * 1000;

/// Resultado guardado de la última comprobación (`instances/<id>/updates.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub checked_at: u64,
    pub updates: Vec<Update>,
    /// Proyectos que había al comprobar: si apareció uno nuevo (instalado después), se vuelve a
    /// comprobar aunque no haya pasado el tiempo.
    #[serde(default)]
    pub checked: Vec<String>,
    /// Salió de lo guardado (no se consultó Modrinth ahora).
    #[serde(default, skip_deserializing)]
    pub cached: bool,
}

fn updates_file(paths: &Paths, profile: &str) -> PathBuf {
    paths.instance_dir(profile).join("updates.json")
}

/// Saca los avisos de lo que ya no está o cambió de versión desde la comprobación.
fn still_valid(paths: &Paths, profile: &str, updates: Vec<Update>) -> Vec<Update> {
    let items = list(paths, profile);
    updates
        .into_iter()
        .filter(|u| items.iter().any(|i| i.is(&u.project_id, u.world.as_deref()) && i.version_id == u.from_version_id))
        .collect()
}

/// Actualizaciones con caché: si la última comprobación tiene menos de `UPDATES_TTL_MS` (y no se
/// fuerza), devuelve lo guardado sin tocar la red; si no, comprueba y guarda.
pub async fn updates(client: &reqwest::Client, paths: &Paths, profile_id: &str, force: bool) -> Result<UpdateCheck> {
    let file = updates_file(paths, profile_id);
    let items = list(paths, profile_id);
    if !force {
        let saved: Option<UpdateCheck> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let fresh = |c: &UpdateCheck| {
            profiles::now_ms().saturating_sub(c.checked_at) < UPDATES_TTL_MS && items.iter().all(|i| c.checked.contains(&i.project_id))
        };
        if let Some(c) = saved.filter(fresh) {
            return Ok(UpdateCheck { updates: still_valid(paths, profile_id, c.updates), cached: true, ..c });
        }
    }
    let (updates, complete) = check_updates(client, paths, profile_id).await?;
    let c = UpdateCheck { checked_at: profiles::now_ms(), updates, checked: items.into_iter().map(|i| i.project_id).collect(), cached: false };
    // Si algo no se pudo revisar, no se guarda: la próxima vez se vuelve a intentar.
    if complete {
        std::fs::write(&file, serde_json::to_vec_pretty(&c)?)?;
    } else {
        let _ = std::fs::remove_file(&file);
    }
    Ok(c)
}

/// La versión más nueva de todo lo instalado (un pedido por tipo, con el SHA-1 de cada archivo,
/// igual que MC Manager). En los mods además se revisa que no rompa a los demás: si la más nueva
/// choca, se busca la más nueva que no choque; si ninguna sirve, queda bloqueada.
/// El `bool` dice si se pudo revisar todo (si algún jar no bajó, falta revisar y no se guarda).
pub async fn check_updates(client: &reqwest::Client, paths: &Paths, profile_id: &str) -> Result<(Vec<Update>, bool)> {
    let profile = profiles::get(paths, profile_id)?;
    let items = list(paths, profile_id);
    let mut out = Vec::new();
    let mut complete = true;

    for kind in ["mod", "resourcepack", "shader", "datapack"] {
        let Ok(loaders) = loaders_for(kind, &profile) else { continue };
        // Un mismo archivo puede estar en varios mundos (data packs): cada uno es una entrada.
        let mut by_hash: HashMap<String, Vec<&Item>> = HashMap::new();
        // Lo de CurseForge se revisa aparte (abajo), contra CurseForge.
        for it in items.iter().filter(|i| i.kind == kind && !curseforge::is_cf(&i.project_id)) {
            if let Some(p) = item_path(paths, profile_id, it) {
                if let Ok(bytes) = std::fs::read(&p) {
                    by_hash.entry(download::sha1_hex(&bytes)).or_default().push(it);
                }
            }
        }
        if by_hash.is_empty() {
            continue;
        }
        let mut body = serde_json::json!({
            "hashes": by_hash.keys().collect::<Vec<_>>(),
            "algorithm": "sha1",
            "loaders": loaders,
            "game_versions": [profile.mc_version],
        });
        // Los shaders no dependen de la versión de Minecraft (los corre Iris) y muchos autores no
        // marcan cada versión nueva: filtrar por versión escondía actualizaciones.
        if kind == "shader" {
            body.as_object_mut().unwrap().remove("game_versions");
        }
        let resp = client
            .post(format!("{API}/version_files/update"))
            .json(&body)
            .send()
            .await
            .context("No hay conexión con Modrinth")?;
        if !resp.status().is_success() {
            bail!("Modrinth respondió {}", resp.status());
        }
        let found: Value = resp.json().await?;
        let mut pairs: Vec<(String, &Item)> = Vec::new();
        for (h, v) in by_hash {
            pairs.extend(v.into_iter().map(|i| (h.clone(), i)));
        }
        for (hash, it) in pairs {
            let Some(latest) = found.get(&hash) else { continue };
            if latest["id"].as_str().is_none_or(|id| id == it.version_id) {
                continue;
            }
            let mk = |v: &Value, skipped: Option<String>, blocked: Option<String>| Update {
                project_id: it.project_id.clone(),
                world: it.world.clone(),
                from_version_id: it.version_id.clone(),
                version_id: v["id"].as_str().unwrap_or_default().into(),
                version_number: v["version_number"].as_str().unwrap_or_default().into(),
                channel: v["version_type"].as_str().unwrap_or("release").into(),
                skipped,
                blocked,
            };
            if kind != "mod" {
                out.push(mk(latest, None, None));
                continue;
            }
            let installed = installed_metas(paths, profile_id, Some(&it.file));
            // Si no se puede bajar para revisarla, no se ofrece (antes se ofrecía sin revisar).
            let Ok((jar, _)) = fetch_cached(client, paths, latest).await else {
                complete = false;
                continue;
            };
            let Some(reason) = conflict_of(&jar, &installed) else {
                out.push(mk(latest, None, None));
                continue;
            };
            let skipped = format!("{} {reason}", latest["version_number"].as_str().unwrap_or("?"));

            // Buscar una intermedia: más nueva que la instalada y que no choque.
            let mut alt = None;
            if let Ok(list) = candidates(client, &it.project_id, kind, &profile).await {
                // Fecha de la instalada (del registro o de la lista de Modrinth); sin fecha no se adivina.
                let current_date = it.published.clone().or_else(|| {
                    list.iter().find(|v| v["id"].as_str() == Some(it.version_id.as_str())).and_then(date_of)
                });
                let current_date = current_date.unwrap_or_else(|| "9999".into());
                let newer = list.iter().filter(|v| {
                    v["id"] != latest["id"]
                        && v["id"].as_str() != Some(it.version_id.as_str())
                        && v["date_published"].as_str().unwrap_or("") > current_date.as_str()
                });
                for v in newer.take(MAX_TRIES / 2) {
                    if let Ok((jar, _)) = fetch_cached(client, paths, v).await {
                        if conflict_of(&jar, &installed).is_none() {
                            alt = Some(v.clone());
                            break;
                        }
                    }
                }
            }
            match alt {
                Some(v) => out.push(mk(&v, Some(skipped), None)),
                None => out.push(mk(latest, None, Some(skipped))),
            }
        }
    }
    if items.iter().any(|i| curseforge::is_cf(&i.project_id)) {
        match curseforge::check_updates(paths, &profile, &items).await {
            Ok(mut u) => out.append(&mut u),
            Err(_) => complete = false,
        }
    }
    Ok((out, complete))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marcas_se_guardan_y_toggle_las_borra() {
        let root = std::env::temp_dir().join(format!("quark-marcas-{}", crate::mc::profiles::now_ms()));
        let paths = Paths::new(root);
        let p = crate::mc::profiles::create(&paths, "M", "1.21.1", "fabric", Some("0.16.9".into())).unwrap();
        let mods = paths.game_dir(&p.id).join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("a.jar.disabled"), b"x").unwrap();
        let mut it = item("a", "v1");
        it.enabled = false;
        save(&paths, &p.id, &[it]).unwrap();
        set_marks(&paths, &p.id, "a", None, Some("1.21.1".into()), true).unwrap();
        let l = list(&paths, &p.id);
        assert_eq!((l[0].off_by_version.as_deref(), l[0].updated_off), (Some("1.21.1"), true));
        toggle(&paths, &p.id, "a", None, true).unwrap();
        let l = list(&paths, &p.id);
        assert!(l[0].enabled);
        assert_eq!((l[0].off_by_version.as_deref(), l[0].updated_off), (None, false));
        assert!(mods.join("a.jar").is_file());
    }

    fn item(pid: &str, vid: &str) -> Item {
        Item {
            project_id: pid.into(), version_id: vid.into(), title: pid.into(), version_number: "1".into(), kind: "mod".into(),
            file: format!("{pid}.jar"), icon_url: None, enabled: true, dependency: false, author: None, published: None, world: None, off_by_version: None, updated_off: false,
        }
    }
    fn upd(pid: &str, from: &str) -> Update {
        Update { project_id: pid.into(), world: None, from_version_id: from.into(), version_id: "nueva".into(), version_number: "2".into(), channel: "release".into(), skipped: None, blocked: None }
    }

    /// Sin red: si la caché vale, `updates` no toca Modrinth (el cliente apunta a ningún lado).
    #[tokio::test]
    async fn cache_filtra_lo_actualizado_y_se_invalida_con_algo_nuevo() {
        let dir = std::env::temp_dir().join(format!("quark-test-{}", profiles::now_ms()));
        let paths = Paths::new(dir.clone());
        std::fs::create_dir_all(paths.instance_dir("p")).unwrap();
        // "a" se actualizó desde la comprobación (v1 → v2); "b" sigue igual.
        save(&paths, "p", &[item("a", "v2"), item("b", "v1")]).unwrap();
        let saved = UpdateCheck { checked_at: profiles::now_ms(), updates: vec![upd("a", "v1"), upd("b", "v1")], checked: vec!["a".into(), "b".into()], cached: false };
        std::fs::write(updates_file(&paths, "p"), serde_json::to_vec(&saved).unwrap()).unwrap();

        let offline = reqwest::Client::builder().timeout(Duration::from_millis(1)).build().unwrap();
        let c = updates(&offline, &paths, "p", false).await.unwrap();
        assert!(c.cached);
        assert_eq!(c.updates.iter().map(|u| u.project_id.as_str()).collect::<Vec<_>>(), ["b"]);

        // Apareció "c" (instalado después): hay que volver a comprobar → sin red, falla.
        save(&paths, "p", &[item("a", "v2"), item("b", "v1"), item("c", "v1")]).unwrap();
        assert!(updates(&offline, &paths, "p", false).await.is_err());

        // Vieja (más de 6 h): también vuelve a comprobar.
        save(&paths, "p", &[item("b", "v1")]).unwrap();
        let old = UpdateCheck { checked_at: profiles::now_ms() - UPDATES_TTL_MS - 1, ..saved };
        std::fs::write(updates_file(&paths, "p"), serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(updates(&offline, &paths, "p", false).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn facets_de_explorar() {
        let f = BrowseFilters { categories: vec!["magic".into(), "512x+".into(), "x\"]".into()], version: Some("1.20.1".into()), loader: Some("quilt".into()) };
        let got = browse_facets("mod", &f);
        assert_eq!(got.len(), 5);
        assert_eq!(got[2], vec!["categories:512x+".to_string()]);
        assert_eq!(got[4], vec!["categories:quilt".to_string(), "categories:fabric".to_string()]);
        // En shaders y data packs el cargador no filtra.
        assert_eq!(browse_facets("shader", &f).len(), 4);
        assert_eq!(browse_facets("datapack", &f)[0], vec!["project_type:datapack".to_string()]);
        assert_eq!(browse_facets("datapack", &f).len(), 4);
    }

    #[test]
    fn mismo_data_pack_en_dos_mundos() {
        let dir = std::env::temp_dir().join(format!("quark-dp2-{}", profiles::now_ms()));
        let paths = Paths::new(dir.clone());
        std::fs::create_dir_all(paths.instance_dir("p")).unwrap();
        let mk = |w: &str| {
            let d = paths.game_dir("p").join("saves").join(w).join("datapacks");
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("x.zip"), b"x").unwrap();
            Item { kind: "datapack".into(), file: "x.zip".into(), world: Some(w.into()), ..item("x", "v1") }
        };
        add_items(&paths, "p", vec![mk("A"), mk("B")]).unwrap();
        add_items(&paths, "p", vec![mk("A")]).unwrap();
        assert_eq!(list(&paths, "p").len(), 2);
        toggle(&paths, "p", "x", Some("B"), false).unwrap();
        assert!(paths.game_dir("p").join("saves").join("B").join("datapacks").join("x.zip.disabled").exists());
        assert!(paths.game_dir("p").join("saves").join("A").join("datapacks").join("x.zip").exists());
        remove(&paths, "p", "x", Some("A")).unwrap();
        let l = list(&paths, "p");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].world.as_deref(), Some("B"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn data_packs_van_en_un_mundo() {
        let dir = std::env::temp_dir().join(format!("quark-dp-{}", profiles::now_ms()));
        let paths = Paths::new(dir.clone());
        std::fs::create_dir_all(paths.game_dir("p").join("saves").join("Mi mundo")).unwrap();
        let got = dir_for(&paths, "p", "datapack", Some("Mi mundo")).unwrap();
        assert_eq!(got, paths.game_dir("p").join("saves").join("Mi mundo").join("datapacks"));
        assert!(dir_for(&paths, "p", "datapack", None).is_err());
        assert!(dir_for(&paths, "p", "datapack", Some("No existe")).is_err());
        // Sin salir de saves/.
        assert!(dir_for(&paths, "p", "datapack", Some("..")).is_err());
        assert_eq!(dir_for(&paths, "p", "mod", None).unwrap(), paths.game_dir("p").join("mods"));
        let mut it = Item {
            project_id: "x".into(), version_id: "v".into(), title: "X".into(), version_number: "1".into(), kind: "datapack".into(),
            file: "x.zip".into(), icon_url: None, enabled: false, dependency: false, author: None, published: None, world: Some("Mi mundo".into()), off_by_version: None, updated_off: false,
        };
        assert_eq!(item_path(&paths, "p", &it).unwrap(), got.join("x.zip.disabled"));
        it.world = Some("Borrado".into());
        assert!(item_path(&paths, "p", &it).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
