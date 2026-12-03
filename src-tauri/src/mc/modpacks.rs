//! Modpacks de Modrinth: búsqueda, ficha (descripción saneada, galería, versiones) y
//! resumen de lo que trae un `.mrpack` antes de instalarlo.

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

use super::download::{self, Job};
use super::modrinth::{API, Cache, author_of, cached, enc, get_json, primary_file, safe_name};
use super::mrpack::{self, PackIndex};
use super::paths::Paths;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub loaders: Vec<String>,
    /// Las dos versiones de Minecraft más nuevas que soporta.
    pub mc_versions: Vec<String>,
    pub supported: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPage {
    pub hits: Vec<PackHit>,
    pub total: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackVersion {
    pub id: String,
    pub name: String,
    pub number: String,
    pub date: String,
    pub mc_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub stable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImage {
    pub url: String,
    pub raw_url: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetail {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub author: String,
    pub updated: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub body_html: String,
    pub gallery: Vec<GalleryImage>,
    pub versions: Vec<PackVersion>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSummary {
    pub name: String,
    pub minecraft: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub supported: bool,
    /// Nombres de archivo de `mods/`.
    pub mods: Vec<String>,
    pub files: usize,
    pub download_bytes: u64,
    pub ram_mb: u32,
    /// CurseForge: mods que el autor no deja bajar desde launchers (hay que bajarlos a mano).
    pub blocked: Vec<String>,
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}
fn is_loader(c: &str) -> bool {
    matches!(c, "fabric" | "forge" | "neoforge" | "quilt")
}
/// Todos los cargadores que publica Modrinth para modpacks ya se pueden instalar.
fn loaders_supported(_loaders: &[String]) -> bool {
    true
}
/// Versiones de Minecraft "normales" (sin snapshots tipo 24w10a).
fn is_release(v: &str) -> bool {
    v.chars().next().is_some_and(|c| c.is_ascii_digit()) && !v.contains('w') && !v.contains('-')
}

/// Categorías de modpacks de Modrinth (`/v2/tag/category`, `project_type: modpack`).
pub const CATEGORIES: &[&str] =
    &["adventure", "challenging", "combat", "kitchen-sink", "lightweight", "magic", "multiplayer", "optimization", "quests", "technology"];

/// Filtros de la búsqueda: categorías (todas tienen que estar), versión de Minecraft y cargador.
#[derive(Debug, Default, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PackFilters {
    pub categories: Vec<String>,
    pub version: Option<String>,
    pub loader: Option<String>,
}

/// Facets de Modrinth: AND entre listas, OR adentro de cada una. Lo desconocido se ignora.
fn facets(f: &PackFilters) -> Vec<Vec<String>> {
    let mut out = vec![vec!["project_type:modpack".to_string()]];
    for c in &f.categories {
        if CATEGORIES.contains(&c.as_str()) {
            out.push(vec![format!("categories:{c}")]);
        }
    }
    if let Some(v) = f.version.as_deref().filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_ ".contains(c))) {
        out.push(vec![format!("versions:{v}")]);
    }
    if let Some(l) = f.loader.as_deref().filter(|l| is_loader(l)) {
        out.push(vec![format!("categories:{l}")]);
    }
    out
}

pub async fn search(client: &reqwest::Client, cache: &tokio::sync::Mutex<Cache>, query: &str, offset: u64, filters: &PackFilters) -> Result<PackPage> {
    let facets = serde_json::to_string(&facets(filters))?;
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = format!("{API}/search?query={}&facets={}&index={index}&limit=20&offset={offset}", enc(query.trim()), enc(&facets));
    let v = cached(client, cache, url).await?;
    let hits = v["hits"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|h| {
                    let loaders: Vec<String> = strs(&h["categories"]).into_iter().filter(|c| is_loader(c)).collect();
                    let mut mc: Vec<String> = strs(&h["versions"]).into_iter().filter(|v| is_release(v)).collect();
                    mc.reverse();
                    mc.truncate(2);
                    PackHit {
                        project_id: s(&h["project_id"]),
                        slug: s(&h["slug"]),
                        title: s(&h["title"]),
                        author: s(&h["author"]),
                        description: s(&h["description"]),
                        icon_url: h["icon_url"].as_str().filter(|u| !u.is_empty()).map(Into::into),
                        downloads: h["downloads"].as_u64().unwrap_or(0),
                        supported: loaders_supported(&loaders),
                        loaders,
                        mc_versions: mc,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(PackPage { hits, total: v["total_hits"].as_u64().unwrap_or(0), offset })
}

pub async fn detail(client: &reqwest::Client, cache: &tokio::sync::Mutex<Cache>, project: &str) -> Result<PackDetail> {
    let p = cached(client, cache, format!("{API}/project/{}", enc(project))).await?;
    if p["project_type"].as_str() != Some("modpack") {
        anyhow::bail!("Ese proyecto de Modrinth no es un modpack");
    }
    let id = s(&p["id"]);
    let vs = cached(client, cache, format!("{API}/project/{}/version", enc(&id))).await?;
    let mut gallery: Vec<(i64, GalleryImage)> = p["gallery"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|g| {
                    let img = GalleryImage {
                        url: s(&g["url"]),
                        raw_url: g["raw_url"].as_str().map(String::from).unwrap_or_else(|| s(&g["url"])),
                        title: g["title"].as_str().filter(|t| !t.is_empty()).map(Into::into),
                    };
                    (g["ordering"].as_i64().unwrap_or(0), img)
                })
                .collect()
        })
        .unwrap_or_default();
    gallery.sort_by_key(|(o, _)| *o);
    let versions = vs
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| PackVersion {
                    id: s(&v["id"]),
                    name: s(&v["name"]),
                    number: s(&v["version_number"]),
                    date: v["date_published"].as_str().map(|d| d.chars().take(10).collect()).unwrap_or_default(),
                    mc_versions: strs(&v["game_versions"]),
                    loaders: strs(&v["loaders"]),
                    stable: v["version_type"].as_str() == Some("release"),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(PackDetail {
        author: author_of(client, &id).await.unwrap_or_default(),
        project_id: id,
        slug: s(&p["slug"]),
        title: s(&p["title"]),
        updated: s(&p["updated"]),
        downloads: p["downloads"].as_u64().unwrap_or(0),
        icon_url: p["icon_url"].as_str().filter(|u| !u.is_empty()).map(Into::into),
        categories: strs(&p["categories"]),
        body_html: render_body(p["body"].as_str().unwrap_or_default()),
        gallery: gallery.into_iter().map(|(_, g)| g).collect(),
        versions,
    })
}

/// Baja (o reusa) el `.mrpack` de una versión: `cache/modrinth/packs/<versión>.mrpack`.
/// `client` es el de Modrinth (User-Agent propio). Con `project_id`, se niega si la versión es
/// de otro proyecto (si no, la ficha de un pack podría instalar el `.mrpack` de otro).
pub async fn mrpack_bytes(client: &reqwest::Client, paths: &Paths, project_id: Option<&str>, version_id: &str) -> Result<Vec<u8>> {
    let vid = safe_name(version_id)?;
    let v = get_json(client, &format!("{API}/version/{vid}")).await?;
    if let Some(p) = project_id {
        if v["project_id"].as_str() != Some(p) {
            anyhow::bail!("Esa versión no es de este modpack");
        }
    }
    let (url, _name, sha1, size) = primary_file(&v)?;
    let path = paths.root.join("cache").join("modrinth").join("packs").join(format!("{vid}.mrpack"));
    download::run(client, vec![Job { url, path: path.clone(), sha1, size }], std::sync::Arc::new(|_| {})).await?;
    std::fs::read(&path).context("No se pudo leer el modpack bajado")
}

pub fn summarize(index: &PackIndex) -> PackSummary {
    let mods: Vec<String> = index
        .files
        .iter()
        .filter_map(|f| f.path.strip_prefix("mods/").filter(|r| !r.contains('/')).map(String::from))
        .collect();
    PackSummary {
        name: index.name.clone(),
        minecraft: index.deps.minecraft.clone(),
        loader: index.deps.loader.clone(),
        loader_version: index.deps.loader_version.clone(),
        supported: index.deps.supported(),
        ram_mb: mrpack::suggested_ram(mods.len()),
        mods,
        files: index.files.len(),
        download_bytes: index.files.iter().map(|f| f.size).sum(),
        blocked: Vec::new(),
    }
}

/// Markdown/HTML de Modrinth → HTML seguro (sin scripts, iframes ni atributos de eventos).
pub fn render_body(markdown: &str) -> String {
    use pulldown_cmark::{Options, Parser, html};
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(markdown, opts));
    ammonia::Builder::default().add_generic_attributes(["align"]).clean(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc::mrpack::{PackDeps, PackFile, PackIndex};

    #[test]
    fn render_sanea() {
        let html = render_body("# Hola\n\n<script>x()</script><img src=x onerror=y><iframe src=z></iframe>\n\n[l](https://a.b)");
        assert!(html.contains("<h1>Hola</h1>"), "{html}");
        assert!(html.contains("href=\"https://a.b\""), "{html}");
        for bad in ["script", "onerror", "iframe"] {
            assert!(!html.contains(bad), "quedó {bad}: {html}");
        }
    }

    #[test]
    fn summary_cuenta_mods() {
        let f = |p: &str, size| PackFile { path: p.into(), sha1: "a".repeat(40), urls: vec![], size };
        let idx = PackIndex {
            name: "P".into(),
            version_id: "1".into(),
            files: vec![f("mods/a.jar", 10), f("mods/b.jar", 20), f("mods/c.jar", 30), f("config/x.json", 5)],
            deps: PackDeps { minecraft: "1.21.10".into(), loader: "fabric".into(), loader_version: Some("0.17.3".into()) },
        };
        let s = summarize(&idx);
        assert_eq!(s.mods, vec!["a.jar", "b.jar", "c.jar"]);
        assert_eq!(s.files, 4);
        assert_eq!(s.download_bytes, 65);
        assert_eq!(s.ram_mb, 4096);
        assert!(s.supported);
        assert_eq!(s.loader_version.as_deref(), Some("0.17.3"));
    }

    #[test]
    fn filtros_a_facets() {
        let f = PackFilters {
            categories: vec!["magic".into(), "inventada".into(), "quests".into()],
            version: Some("1.20.1".into()),
            loader: Some("forge".into()),
        };
        let got = facets(&f);
        let want: Vec<Vec<String>> = [["project_type:modpack"], ["categories:magic"], ["categories:quests"], ["versions:1.20.1"], ["categories:forge"]]
            .iter()
            .map(|x| x.iter().map(|s| s.to_string()).collect())
            .collect();
        assert_eq!(got, want);
        // Valores raros no llegan a la URL.
        let raro = PackFilters { version: Some("1.20\"]".into()), loader: Some("liteloader".into()), ..Default::default() };
        assert_eq!(facets(&raro).len(), 1);
    }
}
