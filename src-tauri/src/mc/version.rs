//! Manifest de versiones de Mojang, JSON de cada versión y reglas de librerías y argumentos.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use serde_json::Value;

use super::download::{self, Job};

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const LIBRARIES_URL: &str = "https://libraries.minecraft.net/";
const RESOURCES_URL: &str = "https://resources.download.minecraft.net/";

#[derive(Debug, Clone, Serialize)]
pub struct VersionEntry {
    pub id: String,
    /// release · snapshot · old_beta · old_alpha
    pub kind: String,
    pub release_time: String,
    #[serde(skip)]
    pub url: String,
    #[serde(skip)]
    pub sha1: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Manifest {
    pub latest_release: String,
    pub latest_snapshot: String,
    pub versions: Vec<VersionEntry>,
}

pub async fn fetch_manifest(client: &reqwest::Client) -> Result<Manifest> {
    let v: Value = client.get(MANIFEST_URL).send().await?.error_for_status()?.json().await?;
    let s = |x: &Value| x.as_str().unwrap_or_default().to_string();
    Ok(Manifest {
        latest_release: s(&v["latest"]["release"]),
        latest_snapshot: s(&v["latest"]["snapshot"]),
        versions: v["versions"]
            .as_array()
            .ok_or_else(|| anyhow!("Manifest de Mojang sin versiones"))?
            .iter()
            .map(|e| VersionEntry {
                id: s(&e["id"]),
                kind: s(&e["type"]),
                release_time: s(&e["releaseTime"]),
                url: s(&e["url"]),
                sha1: s(&e["sha1"]),
            })
            .collect(),
    })
}

// ---------------------------------------------------------------------------
// Reglas (`rules`): sistema operativo y "features" del launcher.
// ---------------------------------------------------------------------------

/// Quark corre en Windows x64 y no ofrece demo, resolución propia ni Quick Play (todavía).
fn rule_matches(rule: &Value) -> bool {
    if let Some(os) = rule.get("os") {
        if let Some(name) = os.get("name").and_then(Value::as_str) {
            if name != "windows" {
                return false;
            }
        }
        if let Some(arch) = os.get("arch").and_then(Value::as_str) {
            if arch == "x86" {
                return false;
            }
        }
    }
    if let Some(features) = rule.get("features").and_then(Value::as_object) {
        // Todas las features están apagadas: la regla aplica solo si pide `false`.
        if features.values().any(|v| v.as_bool() == Some(true)) {
            return false;
        }
    }
    true
}

pub fn rules_allow(rules: Option<&Value>) -> bool {
    let Some(rules) = rules.and_then(Value::as_array) else { return true };
    let mut allowed = false;
    for r in rules {
        if rule_matches(r) {
            allowed = r.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

// ---------------------------------------------------------------------------
// Librerías
// ---------------------------------------------------------------------------

/// `grupo:artefacto:versión[:clasificador]` → `grupo/artefacto/versión/artefacto-versión[-clasificador].jar`
pub fn maven_path(name: &str) -> Option<String> {
    // `grupo:artefacto:versión[:clasificador][@extensión]` (NeoForge usa `@zip`, `@txt`).
    let (coord, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let mut parts = coord.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let classifier = parts.next();
    let file = match classifier {
        Some(c) => format!("{artifact}-{version}-{c}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!("{}/{artifact}/{version}/{file}", group.replace('.', "/")))
}

#[derive(Debug, Default)]
pub struct LibraryPlan {
    pub jobs: Vec<Job>,
    /// Van al classpath, en orden.
    pub classpath: Vec<PathBuf>,
    /// Jars con DLL nativas para extraer (con su lista de exclusiones).
    pub natives: Vec<(PathBuf, Vec<String>)>,
}

fn job_from_artifact(a: &Value, libs: &Path) -> Option<Job> {
    let path = a.get("path")?.as_str()?;
    let url = a.get("url")?.as_str()?;
    if url.is_empty() {
        return None;
    }
    Some(Job {
        url: url.into(),
        path: libs.join(path),
        sha1: a.get("sha1").and_then(Value::as_str).map(Into::into),
        size: a.get("size").and_then(Value::as_u64),
    })
}

pub fn plan_libraries(version: &Value, libs: &Path) -> LibraryPlan {
    let mut plan = LibraryPlan::default();
    let Some(list) = version.get("libraries").and_then(Value::as_array) else { return plan };

    for lib in list {
        if !rules_allow(lib.get("rules")) {
            continue;
        }
        let name = lib.get("name").and_then(Value::as_str).unwrap_or_default();
        let excludes: Vec<String> = lib["extract"]["exclude"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(Into::into)).collect())
            .unwrap_or_default();

        // Formato nuevo (1.19+): las nativas vienen como artefacto con clasificador natives-windows.
        // Las de ARM64/x86 quedan en el classpath (como en el launcher oficial; LWJGL elige) pero no
        // se extraen: al aplanar nombres pisarían las DLL de x64.
        let is_native_artifact = name.contains(":natives-windows") && !name.contains("arm64") && !name.contains("x86");

        if let Some(artifact) = lib.get("downloads").and_then(|d| d.get("artifact")) {
            // Sin URL: la trae o la genera el instalador del cargador (Forge, NeoForge). Va al classpath igual.
            if artifact["url"].as_str() == Some("") {
                if let Some(path) = artifact["path"].as_str().map(|p| libs.join(p)) {
                    if !plan.classpath.contains(&path) {
                        plan.classpath.push(path);
                    }
                }
            } else if let Some(job) = job_from_artifact(artifact, libs) {
                let path = job.path.clone();
                plan.jobs.push(job);
                if is_native_artifact {
                    plan.natives.push((path.clone(), excludes.clone()));
                }
                if !plan.classpath.contains(&path) {
                    plan.classpath.push(path);
                }
            }
        } else if lib.get("downloads").is_none() {
            // Formato viejo / de cargadores: solo `name` y quizá `url` base de Maven.
            if let Some(rel) = maven_path(name) {
                let base = lib.get("url").and_then(Value::as_str).unwrap_or(LIBRARIES_URL);
                let base = if base.ends_with('/') { base.to_string() } else { format!("{base}/") };
                let path = libs.join(&rel);
                plan.jobs.push(Job {
                    url: format!("{base}{rel}"),
                    path: path.clone(),
                    sha1: lib.get("sha1").and_then(Value::as_str).map(Into::into),
                    size: lib.get("size").and_then(Value::as_u64),
                });
                if !plan.classpath.contains(&path) {
                    plan.classpath.push(path);
                }
            }
        }

        // Formato viejo de nativas: `natives.windows = "natives-windows-${arch}"` + classifiers.
        if let Some(key) = lib.get("natives").and_then(|n| n.get("windows")).and_then(Value::as_str) {
            let key = key.replace("${arch}", "64");
            if let Some(job) = lib["downloads"]["classifiers"].get(&key).and_then(|a| job_from_artifact(a, libs)) {
                plan.natives.push((job.path.clone(), excludes.clone()));
                plan.jobs.push(job);
            }
        }
    }
    plan
}

// ---------------------------------------------------------------------------
// Assets
// ---------------------------------------------------------------------------

pub struct AssetPlan {
    pub jobs: Vec<Job>,
    pub index_id: String,
    /// Versiones viejas (pre-1.7): los assets se copian con su nombre real.
    pub virtual_copy: Option<(VirtualKind, Vec<(String, String)>)>,
}

pub enum VirtualKind {
    /// `assets/virtual/<id>/`
    Legacy,
    /// `<juego>/resources/`
    Resources,
}

pub async fn plan_assets(client: &reqwest::Client, version: &Value, assets: &Path) -> Result<AssetPlan> {
    let idx = version.get("assetIndex").context("La versión no trae assetIndex")?;
    let id = idx["id"].as_str().unwrap_or("legacy").to_string();
    let url = idx["url"].as_str().context("assetIndex sin url")?;
    let index = download::json_cached(
        client,
        url,
        &assets.join("indexes").join(format!("{id}.json")),
        idx["sha1"].as_str(),
    )
    .await?;

    let mut jobs = Vec::new();
    let mut names = Vec::new();
    if let Some(objects) = index.get("objects").and_then(Value::as_object) {
        for (name, obj) in objects {
            let Some(hash) = obj.get("hash").and_then(Value::as_str) else { continue };
            let prefix = &hash[..2];
            jobs.push(Job {
                url: format!("{RESOURCES_URL}{prefix}/{hash}"),
                path: assets.join("objects").join(prefix).join(hash),
                sha1: Some(hash.into()),
                size: obj.get("size").and_then(Value::as_u64),
            });
            names.push((name.clone(), hash.to_string()));
        }
    }
    let kind = if index.get("map_to_resources").and_then(Value::as_bool) == Some(true) {
        Some(VirtualKind::Resources)
    } else if index.get("virtual").and_then(Value::as_bool) == Some(true) {
        Some(VirtualKind::Legacy)
    } else {
        None
    };
    Ok(AssetPlan { jobs, index_id: id, virtual_copy: kind.map(|k| (k, names)) })
}

// ---------------------------------------------------------------------------
// Cargadores
// ---------------------------------------------------------------------------

/// `grupo:artefacto` de una librería (sin versión), para no cargar dos versiones de lo mismo.
fn lib_key(lib: &Value) -> Option<String> {
    let name = lib["name"].as_str()?;
    let mut p = name.split(':');
    let (g, a) = (p.next()?, p.next()?);
    let classifier = p.nth(1).unwrap_or("");
    Some(format!("{g}:{a}:{classifier}"))
}

/// Vanilla + cargador (Fabric, Quilt, Forge, NeoForge) en un solo JSON: las librerías del cargador ganan sobre
/// las de Vanilla, se cambia la clase principal y se suman los argumentos.
pub fn merge_loader(mut vanilla: Value, fabric: &Value) -> Value {
    let fabric_libs = fabric["libraries"].as_array().cloned().unwrap_or_default();
    let keys: HashSet<String> = fabric_libs.iter().filter_map(lib_key).collect();
    let mut libs = fabric_libs;
    if let Some(v) = vanilla["libraries"].as_array() {
        libs.extend(v.iter().filter(|l| lib_key(l).map(|k| !keys.contains(&k)).unwrap_or(true)).cloned());
    }
    vanilla["libraries"] = Value::Array(libs);

    if let Some(main) = fabric["mainClass"].as_str() {
        vanilla["mainClass"] = Value::String(main.into());
    }
    // Forge hasta 1.12.2: argumentos en el formato viejo, que reemplazan a los de Vanilla (los
    // trae completos, con el `--tweakClass` sumado).
    if let Some(legacy) = fabric["minecraftArguments"].as_str() {
        vanilla["minecraftArguments"] = Value::String(legacy.into());
    }
    for kind in ["jvm", "game"] {
        if let Some(extra) = fabric["arguments"][kind].as_array() {
            let mut list = vanilla["arguments"][kind].as_array().cloned().unwrap_or_default();
            list.extend(extra.iter().cloned());
            if vanilla.get("arguments").is_none() {
                vanilla["arguments"] = serde_json::json!({});
            }
            vanilla["arguments"][kind] = Value::Array(list);
        }
    }
    vanilla
}
