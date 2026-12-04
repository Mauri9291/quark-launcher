//! Modpacks de CurseForge: búsqueda, ficha, y el zip con `manifest.json` (Minecraft, cargador y
//! la lista de archivos por proyecto/archivo de CurseForge, más `overrides/`).
//!
//! Los archivos se resuelven contra la API (un pedido para todos) y se instalan como un `.mrpack`
//! más. Los que el autor no deja bajar desde launchers no tienen link: se avisan antes de
//! instalar y quedan anotados en `instances/<id>/missing.json` para bajarlos a mano.

use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::curseforge::{self, API};
use super::download::{self, Job};
use super::install::{self, InstallEvent};
use super::modpacks::{GalleryImage, PackDetail, PackFilters, PackHit, PackPage, PackVersion};
use super::modrinth::{self, Cache, Item};
use super::mrpack::{self, PackDeps, PackFile, PackIndex};
use super::paths::Paths;
use super::{forge, modicons, profiles};

const CLASS: u32 = 4471;

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn digit_version(g: &str) -> bool {
    g.chars().next().is_some_and(|c| c.is_ascii_digit()) && !g.contains("Snapshot")
}

/// Cargadores que nombra un archivo de CurseForge en `gameVersions` ("Forge", "NeoForge"…).
fn loaders_of(file: &Value) -> Vec<String> {
    file["gameVersions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_lowercase)
        .filter(|g| matches!(g.as_str(), "forge" | "fabric" | "neoforge" | "quilt"))
        .collect()
}

/// `1.20.10` > `1.20.9`
fn version_key(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

// ---------------------------------------------------------------------------
// Búsqueda y ficha (mismas formas que los de Modrinth, con ids `cf:<número>`)
// ---------------------------------------------------------------------------

pub async fn search(cache: &tokio::sync::Mutex<Cache>, query: &str, offset: u64, f: &PackFilters) -> Result<PackPage> {
    let bf = modrinth::BrowseFilters { categories: f.categories.clone(), version: f.version.clone(), loader: None };
    let offset = offset.min(9_980);
    let sort = if query.trim().is_empty() { 6 } else { 2 };
    let mut url = format!("{API}/mods/search?gameId=432&classId={CLASS}&sortField={sort}&sortOrder=desc&index={offset}&pageSize=20");
    if !query.trim().is_empty() {
        url.push_str(&format!("&searchFilter={}", modrinth::enc(query.trim())));
    }
    if let Some(v) = bf.version.as_deref().filter(|v| v.len() <= 20 && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))) {
        url.push_str(&format!("&gameVersion={v}"));
    }
    if let Some(t) = f.loader.as_deref().and_then(|l| match l {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }) {
        url.push_str(&format!("&modLoaderType={t}"));
    }
    let ids: Vec<u64> = f.categories.iter().filter_map(|c| c.parse().ok()).take(10).collect();
    if !ids.is_empty() {
        url.push_str(&format!("&categoryIds={}", modrinth::enc(&serde_json::to_string(&ids)?)));
    }
    let v = curseforge::cached(cache, url).await?;
    let hits = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let ix = m["latestFilesIndexes"].as_array().cloned().unwrap_or_default();
            let mut loaders: Vec<String> = Vec::new();
            for l in ix.iter().filter_map(|x| x["modLoader"].as_u64()).filter_map(curseforge::loader_name) {
                if !loaders.iter().any(|x| x == l) {
                    loaders.push(l.into());
                }
            }
            let mut mc: Vec<String> = ix.iter().filter_map(|x| x["gameVersion"].as_str()).filter(|g| digit_version(g)).map(String::from).collect();
            mc.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
            mc.dedup();
            mc.truncate(2);
            Some(PackHit {
                project_id: format!("cf:{}", m["id"].as_u64()?),
                slug: s(&m["slug"]),
                title: s(&m["name"]),
                author: s(&m["authors"][0]["name"]),
                description: s(&m["summary"]),
                icon_url: m["logo"]["thumbnailUrl"].as_str().filter(|u| !u.is_empty()).map(Into::into),
                downloads: m["downloadCount"].as_f64().unwrap_or(0.0) as u64,
                loaders,
                mc_versions: mc,
                supported: true,
            })
        })
        .collect();
    Ok(PackPage { hits, total: v["pagination"]["totalCount"].as_u64().unwrap_or(0).min(10_000), offset })
}

pub async fn detail(cache: &tokio::sync::Mutex<Cache>, project: &str) -> Result<PackDetail> {
    let id = curseforge::mod_id(project)?;
    let m = curseforge::cached(cache, format!("{API}/mods/{id}")).await?["data"].clone();
    if m["classId"].as_u64() != Some(CLASS as u64) {
        bail!("Ese proyecto de CurseForge no es un modpack");
    }
    let desc = curseforge::cached(cache, format!("{API}/mods/{id}/description")).await.ok();
    let body = desc.as_ref().and_then(|d| d["data"].as_str()).unwrap_or_default();
    let files = curseforge::cached(cache, format!("{API}/mods/{id}/files?pageSize=50")).await?;
    let mut list: Vec<Value> = files["data"].as_array().cloned().unwrap_or_default();
    list.retain(|f| f["isServerPack"].as_bool() != Some(true));
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    let versions = list
        .iter()
        .map(|f| PackVersion {
            id: f["id"].as_u64().unwrap_or(0).to_string(),
            name: s(&f["displayName"]),
            number: s(&f["displayName"]),
            date: s(&f["fileDate"]).chars().take(10).collect(),
            mc_versions: f["gameVersions"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|g| digit_version(g)).map(String::from).collect(),
            // Sin cargador marcado (packs viejos): Forge.
            loaders: Some(loaders_of(f)).filter(|l| !l.is_empty()).unwrap_or_else(|| vec!["forge".into()]),
            stable: f["releaseType"] == 1,
        })
        .collect();
    Ok(PackDetail {
        project_id: project.to_string(),
        slug: s(&m["slug"]),
        title: s(&m["name"]),
        author: s(&m["authors"][0]["name"]),
        updated: s(&m["dateModified"]),
        downloads: m["downloadCount"].as_f64().unwrap_or(0.0) as u64,
        icon_url: m["logo"]["thumbnailUrl"].as_str().filter(|u| !u.is_empty()).map(Into::into),
        categories: m["categories"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(String::from)).collect(),
        // La descripción de CurseForge ya es HTML: solo se sanea.
        body_html: ammonia::Builder::default().add_generic_attributes(["align"]).clean(body).to_string(),
        gallery: m["screenshots"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| GalleryImage { url: s(&g["thumbnailUrl"]), raw_url: s(&g["url"]), title: g["title"].as_str().filter(|t| !t.is_empty()).map(Into::into) })
            .collect(),
        versions,
    })
}

/// Baja (o reusa) el zip de una versión del pack: `cache/curseforge/packs/<archivo>.zip`.
pub async fn zip_bytes(paths: &Paths, project: &str, file_id: &str) -> Result<Vec<u8>> {
    let id = curseforge::mod_id(project)?;
    let fid: u64 = file_id.parse().map_err(|_| anyhow!("Versión inválida"))?;
    let f = curseforge::get(&format!("{API}/mods/{id}/files/{fid}")).await?["data"].clone();
    if f["modId"].as_u64() != Some(id) {
        bail!("Esa versión no es de este modpack");
    }
    let url = f["downloadUrl"].as_str().filter(|u| !u.is_empty()).context("El autor de este modpack no deja bajarlo desde launchers: bajá el zip de CurseForge y usá «Desde archivo»")?;
    let path = paths.root.join("cache").join("curseforge").join("packs").join(format!("{fid}.zip"));
    let sha1 = f["hashes"].as_array().and_then(|h| h.iter().find(|x| x["algo"] == 1)).and_then(|x| x["value"].as_str()).map(String::from);
    download::run(&modrinth::client(), vec![Job { url: url.into(), path: path.clone(), sha1, size: f["fileLength"].as_u64() }], Arc::new(|_| {})).await?;
    std::fs::read(&path).context("No se pudo leer el modpack bajado")
}

// ---------------------------------------------------------------------------
// manifest.json
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    minecraft: ManifestMc,
    #[serde(default)]
    files: Vec<ManifestFile>,
    #[serde(default)]
    overrides: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestMc {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ManifestLoader>,
}

#[derive(Deserialize)]
struct ManifestLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "yes")]
    required: bool,
}

fn yes() -> bool {
    true
}

/// ¿Es un modpack de CurseForge (zip con `manifest.json` y sin `modrinth.index.json`)?
pub fn is_cf_pack(bytes: &[u8]) -> bool {
    zip::ZipArchive::new(std::io::Cursor::new(bytes)).is_ok_and(|z| z.index_for_name("manifest.json").is_some() && z.index_for_name("modrinth.index.json").is_none())
}

fn read_manifest(bytes: &[u8]) -> Result<Manifest> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("El archivo no es un modpack válido")?;
    let mut json = String::new();
    zip.by_name("manifest.json").context("El zip no es un modpack de CurseForge (falta manifest.json)")?.read_to_string(&mut json)?;
    serde_json::from_str(&json).context("El manifest.json del modpack está dañado")
}

/// `forge-47.2.0`, `neoforge-21.1.77`, `fabric-0.16.9`, `quilt-0.26.0` → (cargador, versión).
fn loader_of(m: &Manifest) -> (String, Option<String>) {
    let l = m.minecraft.mod_loaders.iter().find(|l| l.primary).or(m.minecraft.mod_loaders.first());
    let Some((name, ver)) = l.and_then(|l| l.id.split_once('-')) else { return ("vanilla".into(), None) };
    let name = name.to_lowercase();
    let ver = match name.as_str() {
        "forge" => forge::normalize(&m.minecraft.version, ver),
        _ => ver.to_string(),
    };
    (name, Some(ver))
}

/// Un archivo que hay que bajar a mano (el autor no deja bajarlo desde launchers).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub title: String,
    pub file: String,
    /// mods · resourcepacks · shaderpacks
    pub folder: String,
    /// Página de descarga de ese archivo en CurseForge.
    pub url: String,
    /// Para reconocerlo en Descargas.
    #[serde(default)]
    pub sha1: Option<String>,
}

/// El pack resuelto: el índice (como uno de Modrinth), lo que va a Contenido y lo bloqueado.
pub struct Plan {
    pub index: PackIndex,
    pub items: Vec<Item>,
    pub missing: Vec<Missing>,
    overrides: String,
}

fn folder_of(class: u64) -> Option<(&'static str, &'static str)> {
    Some(match class {
        6 => ("mods", "mod"),
        12 => ("resourcepacks", "resourcepack"),
        6552 => ("shaderpacks", "shader"),
        _ => return None,
    })
}

const ALLOWED_HOSTS: &[&str] = &["edge.forgecdn.net", "mediafilez.forgecdn.net", "media.forgecdn.net"];

/// Lee el manifest y resuelve los archivos contra la API (dos pedidos para todo el pack).
pub async fn plan(bytes: &[u8]) -> Result<Plan> {
    let m = read_manifest(bytes)?;
    let overrides = m.overrides.clone().filter(|o| !o.trim().is_empty()).unwrap_or_else(|| "overrides".into());
    mrpack::safe_rel(&overrides)?;
    let (loader, loader_version) = loader_of(&m);
    let wanted: Vec<&ManifestFile> = m.files.iter().filter(|f| f.required).collect();
    let file_ids: Vec<u64> = wanted.iter().map(|f| f.file_id).collect();
    let mod_ids: Vec<u64> = wanted.iter().map(|f| f.project_id).collect();
    let mut files: HashMap<u64, Value> = HashMap::new();
    let mut mods: HashMap<u64, Value> = HashMap::new();
    for chunk in file_ids.chunks(500) {
        let v = curseforge::post(&format!("{API}/mods/files"), json!({ "fileIds": chunk })).await?;
        files.extend(v["data"].as_array().into_iter().flatten().filter_map(|f| Some((f["id"].as_u64()?, f.clone()))));
    }
    for chunk in mod_ids.chunks(500) {
        let v = curseforge::post(&format!("{API}/mods"), json!({ "modIds": chunk })).await?;
        mods.extend(v["data"].as_array().into_iter().flatten().filter_map(|m| Some((m["id"].as_u64()?, m.clone()))));
    }

    let mut pack_files = Vec::new();
    let mut items = Vec::new();
    let mut missing = Vec::new();
    for w in wanted {
        let (Some(f), Some(md)) = (files.get(&w.file_id), mods.get(&w.project_id)) else {
            bail!("CurseForge ya no tiene un archivo del modpack (proyecto {}, archivo {})", w.project_id, w.file_id);
        };
        // Mundos, data packs y otros: no se instalan sueltos (los que el pack necesita vienen en overrides).
        let Some((folder, kind)) = md["classId"].as_u64().and_then(folder_of) else { continue };
        let name = modrinth::safe_name(f["fileName"].as_str().unwrap_or_default())?;
        let title = s(&md["name"]);
        match f["downloadUrl"].as_str().filter(|u| !u.is_empty()) {
            Some(url) => {
                let ok = url::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h)));
                if !ok {
                    bail!("El modpack pide bajar {name} de un sitio no permitido");
                }
                let sha1 = f["hashes"].as_array().and_then(|h| h.iter().find(|x| x["algo"] == 1)).and_then(|x| x["value"].as_str()).map(String::from).unwrap_or_default();
                pack_files.push(PackFile { path: format!("{folder}/{name}"), sha1, urls: vec![url.into()], size: f["fileLength"].as_u64().unwrap_or(0) });
            }
            None => {
                let site = md["links"]["websiteUrl"].as_str().unwrap_or("https://www.curseforge.com/minecraft");
                let sha1 = f["hashes"].as_array().and_then(|h| h.iter().find(|x| x["algo"] == 1)).and_then(|x| x["value"].as_str()).map(String::from);
                missing.push(Missing { title: title.clone(), file: name.clone(), folder: folder.into(), url: format!("{}/files/{}", site.trim_end_matches('/'), w.file_id), sha1 });
            }
        }
        items.push(Item {
            project_id: format!("cf:{}", w.project_id),
            version_id: w.file_id.to_string(),
            title,
            version_number: s(&f["displayName"]),
            kind: kind.into(),
            file: name,
            icon_url: md["logo"]["thumbnailUrl"].as_str().filter(|u| !u.is_empty()).map(Into::into),
            enabled: true,
            dependency: false,
            author: md["authors"][0]["name"].as_str().map(String::from),
            published: f["fileDate"].as_str().map(|d| d.chars().take(10).collect()),
            world: None, off_by_version: None, updated_off: false,
        });
    }
    Ok(Plan {
        index: PackIndex { name: m.name, version_id: m.version, files: pack_files, deps: PackDeps { minecraft: m.minecraft.version, loader, loader_version } },
        items,
        missing,
        overrides,
    })
}

/// Resumen para la ficha: como el de Modrinth, más los mods que hay que bajar a mano.
pub fn summarize(plan: &Plan) -> super::modpacks::PackSummary {
    let mut sum = super::modpacks::summarize(&plan.index);
    sum.mods.extend(plan.missing.iter().filter(|m| m.folder == "mods").map(|m| m.file.clone()));
    sum.mods.sort_by_key(|m| m.to_lowercase());
    sum.ram_mb = mrpack::suggested_ram(sum.mods.len());
    sum.blocked = plan.missing.iter().map(|m| m.title.clone()).collect();
    sum
}

/// Lo mismo que `mrpack::install_files`: baja todo (SHA-1 verificado), copia los overrides,
/// registra el contenido y anota lo que hay que bajar a mano.
pub async fn install_files(client: &reqwest::Client, paths: &Paths, profile_id: &str, bytes: &[u8], plan: &Plan, emit: install::Emit) -> Result<usize> {
    let game = paths.game_dir(profile_id);
    let mut jobs = Vec::new();
    for f in &plan.index.files {
        let rel = mrpack::safe_rel(&f.path)?;
        jobs.push(Job { url: f.urls[0].clone(), path: game.join(&rel), sha1: (!f.sha1.is_empty()).then(|| f.sha1.clone()), size: (f.size > 0).then_some(f.size) });
    }
    let total = jobs.len();
    let id = profile_id.to_string();
    let e = emit.clone();
    download::run(client, jobs, Arc::new(move |progress| e(InstallEvent { id: id.clone(), stage: "pack", progress }))).await?;
    emit(InstallEvent { id: profile_id.into(), stage: "extract", progress: Default::default() });
    mrpack::extract_dir(bytes, &plan.overrides, &game)?;
    // Lo que falta bajar a mano no va a Contenido hasta que aparezca (lo suma `adopt`).
    let missing: std::collections::HashSet<&str> = plan.missing.iter().map(|m| m.file.as_str()).collect();
    let items: Vec<Item> = plan.items.iter().filter(|i| !missing.contains(i.file.as_str())).cloned().collect();
    modrinth::add_items(paths, profile_id, items.clone())?;
    modicons::prefetch(client, paths, &items).await;
    save_missing(paths, profile_id, &plan.missing)?;
    let mut p = profiles::get(paths, profile_id)?;
    p.pack_pending = false;
    p.installed = true;
    profiles::save(paths, &p)?;
    emit(InstallEvent { id: profile_id.into(), stage: "done", progress: Default::default() });
    Ok(total)
}

/// Copia el archivo de Descargas si es el mismo (mismo nombre y, si se sabe, mismo SHA-1).
fn take_download(downloads: &std::path::Path, dest_dir: &std::path::Path, m: &Missing) -> bool {
    let Ok(name) = modrinth::safe_name(&m.file) else { return false };
    let Ok(bytes) = std::fs::read(downloads.join(&name)) else { return false };
    if m.sha1.as_deref().is_some_and(|h| !download::sha1_hex(&bytes).eq_ignore_ascii_case(h)) {
        return false;
    }
    std::fs::create_dir_all(dest_dir).is_ok() && std::fs::write(dest_dir.join(&name), &bytes).is_ok()
}

/// La carpeta Descargas del usuario.
pub fn downloads_dir() -> Option<std::path::PathBuf> {
    let d = std::path::PathBuf::from(std::env::var_os("USERPROFILE")?).join("Downloads");
    d.is_dir().then_some(d)
}

fn missing_file(paths: &Paths, profile: &str) -> std::path::PathBuf {
    paths.instance_dir(profile).join("missing.json")
}

fn save_missing(paths: &Paths, profile: &str, list: &[Missing]) -> Result<()> {
    let f = missing_file(paths, profile);
    if list.is_empty() {
        let _ = std::fs::remove_file(f);
        return Ok(());
    }
    std::fs::write(f, serde_json::to_vec_pretty(list)?)?;
    Ok(())
}

/// Lo que todavía falta bajar a mano: los que ya están en su carpeta (activos o no) salen solos.
/// Con `downloads` (la carpeta Descargas), los que estén ahí con el mismo nombre y SHA-1 se
/// copian a su carpeta: así alcanza con bajarlos desde el link.
pub fn missing(paths: &Paths, profile: &str, downloads: Option<&std::path::Path>) -> Vec<Missing> {
    let all: Vec<Missing> = std::fs::read(missing_file(paths, profile)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let game = paths.game_dir(profile);
    let left: Vec<Missing> = all
        .iter()
        .filter(|m| {
            let dir = game.join(&m.folder);
            if dir.join(&m.file).exists() || dir.join(format!("{}.disabled", m.file)).exists() {
                return false;
            }
            !downloads.is_some_and(|d| take_download(d, &dir, m))
        })
        .cloned()
        .collect();
    if left.len() != all.len() {
        let _ = save_missing(paths, profile, &left);
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(files: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, c) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(c.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn manifest_y_cargador() {
        let m = r#"{"minecraft":{"version":"1.20.1","modLoaders":[{"id":"forge-47.2.0","primary":true}]},"manifestType":"minecraftModpack","name":"P","version":"1.0","files":[{"projectID":1,"fileID":2,"required":true},{"projectID":3,"fileID":4,"required":false}],"overrides":"overrides"}"#;
        let z = zip_with(&[("manifest.json", m), ("overrides/config/a.txt", "x")]);
        assert!(is_cf_pack(&z));
        let man = read_manifest(&z).unwrap();
        assert_eq!(loader_of(&man), ("forge".into(), Some("47.2.0".into())));
        assert_eq!(man.files.iter().filter(|f| f.required).count(), 1);
        let neo = r#"{"minecraft":{"version":"1.21.1","modLoaders":[{"id":"neoforge-21.1.77"}]},"files":[]}"#;
        assert_eq!(loader_of(&read_manifest(&zip_with(&[("manifest.json", neo)])).unwrap()), ("neoforge".into(), Some("21.1.77".into())));
        let mr = zip_with(&[("manifest.json", "{}"), ("modrinth.index.json", "{}")]);
        assert!(!is_cf_pack(&mr));
    }

    #[test]
    fn faltantes_salen_solos() {
        let root = std::env::temp_dir().join(format!("quark-missing-{}", profiles::now_ms()));
        let paths = Paths::new(root.clone());
        std::fs::create_dir_all(paths.instance_dir("p")).unwrap();
        std::fs::create_dir_all(paths.game_dir("p").join("mods")).unwrap();
        let m = |f: &str, sha1: Option<String>| Missing { title: f.into(), file: f.into(), folder: "mods".into(), url: "https://www.curseforge.com/minecraft/mc-mods/x/files/1".into(), sha1 };
        save_missing(&paths, "p", &[m("a.jar", None), m("b.jar", None), m("c.jar", Some(download::sha1_hex(b"bueno")))]).unwrap();
        assert_eq!(missing(&paths, "p", None).len(), 3);
        std::fs::write(paths.game_dir("p").join("mods").join("a.jar"), b"x").unwrap();
        assert_eq!(missing(&paths, "p", None).iter().map(|m| m.file.as_str()).collect::<Vec<_>>(), ["b.jar", "c.jar"]);
        std::fs::write(paths.game_dir("p").join("mods").join("b.jar.disabled"), b"x").unwrap();
        // En Descargas: uno con otro contenido no se toma; el bueno sí.
        let dl = root.join("Descargas");
        std::fs::create_dir_all(&dl).unwrap();
        std::fs::write(dl.join("c.jar"), b"otro").unwrap();
        assert_eq!(missing(&paths, "p", Some(&dl)).len(), 1);
        std::fs::write(dl.join("c.jar"), b"bueno").unwrap();
        assert!(missing(&paths, "p", Some(&dl)).is_empty());
        assert!(paths.game_dir("p").join("mods").join("c.jar").exists());
        assert!(!missing_file(&paths, "p").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
