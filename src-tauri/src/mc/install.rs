//! Instalar una versión: JSON, jar del cliente, librerías, nativas, assets, config de logs y Java.
//! Si ya está todo en disco no toca la red (salvo que falte algo), así se puede jugar sin internet.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use serde_json::Value;

use super::download::{self, Job, Progress};
use super::fabric;
use super::forge;
use super::installer;
use super::java;
use super::jdks;
use super::neoforge;
use super::quilt;
use super::profiles::Profile;
use super::paths::Paths;
use super::version::{self, VirtualKind};

/// Lo que hace falta para lanzar, calculado al instalar.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub version: Value,
    pub classpath: Vec<PathBuf>,
    pub java: PathBuf,
    pub natives_dir: PathBuf,
    pub assets_root: PathBuf,
    pub assets_index: String,
    /// Carpeta que usan las versiones viejas (`${game_assets}`).
    pub game_assets: PathBuf,
    /// `-Dlog4j.configurationFile=…` ya resuelto.
    pub logging_arg: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallEvent {
    pub id: String,
    /// meta · download · loader (processors de Forge/NeoForge: files = pasos) · import (copia de
    /// un perfil de otro launcher) · pack (archivos de
    /// un modpack) · extract · done
    pub stage: &'static str,
    pub progress: Progress,
}

pub type Emit = Arc<dyn Fn(InstallEvent) + Send + Sync>;

/// Marca que se escribe al terminar de bajar un Java, para no volver a pedir su manifest.
fn java_marker(paths: &Paths, component: &str) -> PathBuf {
    paths.runtimes().join(component).join(".quark-ok")
}

pub(crate) async fn load_version_json(client: &reqwest::Client, paths: &Paths, id: &str) -> Result<Value> {
    let file = paths.version_json(id);
    if let Ok(bytes) = tokio::fs::read(&file).await {
        if let Ok(v) = serde_json::from_slice(&bytes) {
            return Ok(v);
        }
    }
    let manifest = version::fetch_manifest(client).await.context("No se pudo leer la lista de versiones de Mojang")?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == id)
        .ok_or_else(|| anyhow!("Mojang no tiene la versión {id}"))?;
    download::json_cached(client, &entry.url, &file, Some(&entry.sha1)).await
}

pub async fn prepare(
    client: &reqwest::Client,
    paths: &Paths,
    profile: &Profile,
    emit: Emit,
) -> Result<Prepared> {
    let profile_id = profile.id.as_str();
    let mc_version = profile.mc_version.as_str();
    let pid = profile_id.to_string();
    let send = {
        let emit = emit.clone();
        move |stage: &'static str, progress: Progress| emit(InstallEvent { id: pid.clone(), stage, progress })
    };
    send("meta", Progress::default());

    let mut version = load_version_json(client, paths, mc_version).await?;
    if profile.loader == "fabric" || profile.loader == "quilt" {
        let quilt = profile.loader == "quilt";
        let name = if quilt { "Quilt" } else { "Fabric" };
        let lv = profile.loader_version.as_deref().ok_or_else(|| anyhow!("El perfil no tiene versión de {name}"))?;
        let fj = if quilt {
            quilt::profile_json(client, paths, mc_version, lv).await
        } else {
            fabric::profile_json(client, paths, mc_version, lv).await
        }
        .map_err(|e| anyhow!("No se pudo bajar {name} {lv}: {e:#}"))?;
        version = version::merge_loader(version, &fj);
    }
    let mut jobs: Vec<Job> = Vec::new();

    // Forge y NeoForge: el perfil sale del instalador; sus librerías se bajan con todo lo demás
    // y los processors corren después, cuando ya están el jar de Minecraft y Java.
    let mut forge_like: Option<installer::Installer> = None;
    if profile.loader == "neoforge" || profile.loader == "forge" {
        let name = if profile.loader == "forge" { "Forge" } else { "NeoForge" };
        let lv = profile.loader_version.clone().ok_or_else(|| anyhow!("El perfil no tiene versión de {name}"))?;
        let inst = if profile.loader == "forge" {
            forge::load(client, paths, mc_version, &lv).await
        } else {
            neoforge::load(client, paths, &lv).await
        }
        .map_err(|e| anyhow!("No se pudo bajar {name} {lv}: {e:#}"))?;
        version = version::merge_loader(version, &inst.version);
        jobs.extend(installer::jobs(&inst, &paths.libraries()));
        forge_like = Some(inst);
    }

    // Jar del cliente
    let client_dl = &version["downloads"]["client"];
    let client_jar = paths.client_jar(mc_version);
    jobs.push(Job {
        url: client_dl["url"].as_str().context("La versión no trae el jar del cliente")?.into(),
        path: client_jar.clone(),
        sha1: client_dl["sha1"].as_str().map(Into::into),
        size: client_dl["size"].as_u64(),
    });

    // Librerías y nativas
    let libs = version::plan_libraries(&version, &paths.libraries());
    jobs.extend(libs.jobs.iter().cloned());

    // Assets
    let assets_root = paths.assets();
    let assets = version::plan_assets(client, &version, &assets_root).await?;
    jobs.extend(assets.jobs.iter().cloned());

    // Config de logs (log4j)
    let mut logging_arg = None;
    let log = &version["logging"]["client"];
    if let (Some(arg), Some(fid), Some(url)) = (log["argument"].as_str(), log["file"]["id"].as_str(), log["file"]["url"].as_str()) {
        let path = assets_root.join("log_configs").join(fid);
        jobs.push(Job {
            url: url.into(),
            path: path.clone(),
            sha1: log["file"]["sha1"].as_str().map(Into::into),
            size: log["file"]["size"].as_u64(),
        });
        logging_arg = Some(arg.replace("${path}", &path.to_string_lossy()));
    }

    // Java: el de Mojang (por defecto), una distribución que baja Quark o uno de la PC.
    let component = java::component_for(&version);
    let marker = java_marker(paths, &component);
    let required = java::required_major(&version);
    let too_old = |major: u32| anyhow!("Minecraft {mc_version} necesita Java {required} o más nuevo, y el perfil usa Java {major}. Cambialo en Ajustes → Java.");
    let mut java_ready = true;
    let mut chosen_java: Option<PathBuf> = None;
    match profile.java_source.as_str() {
        "path" if profile.java_path.as_deref().is_none_or(str::is_empty) => {
            // "Instalado en la PC" sin ruta (heredado de lo general): el más cercano a lo que pide MC.
            let found = tokio::task::spawn_blocking(jdks::detect).await?;
            let pick = jdks::nearest(&found, required).ok_or_else(|| {
                anyhow!("No hay un Java {required} o más nuevo instalado en la PC. Instalá uno o elegí otra distribución en Ajustes → Java y memoria.")
            })?;
            chosen_java = Some(PathBuf::from(&pick.path));
        }
        "path" => {
            let p = profile.java_path.as_deref().filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("Elegí qué Java de la PC usar en Ajustes → Java."))?;
            let found = jdks::inspect(Path::new(p)).ok_or_else(|| anyhow!("No se encontró Java en {p}. Elegí otro en Ajustes → Java."))?;
            if found.major < required {
                return Err(too_old(found.major));
            }
            chosen_java = Some(PathBuf::from(p));
        }
        "temurin" | "zulu" | "graalvm" => {
            let major = profile.java_major.unwrap_or(required);
            if major < required {
                return Err(too_old(major));
            }
            let s = send.clone();
            chosen_java = Some(jdks::ensure(paths, &profile.java_source, major, Arc::new(move |p| s("download", p))).await?);
        }
        _ => {
            java_ready = marker.exists();
            if !java_ready {
                let (java_jobs, _) = java::plan(client, &paths.runtimes(), &component).await?;
                jobs.extend(java_jobs);
            }
        }
    }

    // Bajar todo lo que falte
    {
        let send = send.clone();
        download::run(client, jobs, Arc::new(move |p| send("download", p))).await?;
    }
    if !java_ready {
        tokio::fs::write(&marker, b"ok").await?;
    }
    let java_path = chosen_java.unwrap_or_else(|| java::java_exe(&paths.runtimes(), &component));

    if let Some(inst) = forge_like {
        if !installer::processed(paths, &inst.id) {
            let total = installer::client_steps(&inst);
            send("loader", Progress { files_total: total, ..Default::default() });
            let (paths2, mc, jar, java, s) = (paths.clone(), mc_version.to_string(), client_jar.clone(), java_path.clone(), send.clone());
            let step = std::sync::atomic::AtomicU64::new(0);
            tokio::task::spawn_blocking(move || {
                installer::run_processors(&paths2, &inst, &mc, &jar, &java, &|_| {
                    let n = step.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    s("loader", Progress { files_done: n.min(total), files_total: total, ..Default::default() });
                })
            })
            .await??;
        }
    }

    // Extraer nativas y copiar assets virtuales
    send("extract", Progress::default());
    let natives_dir = paths.natives(mc_version);
    let natives = libs.natives.clone();
    let nd = natives_dir.clone();
    tokio::task::spawn_blocking(move || extract_natives(&natives, &nd)).await??;

    let game_dir = paths.game_dir(profile_id);
    let game_assets = match assets.virtual_copy {
        Some((kind, names)) => {
            let target = match kind {
                VirtualKind::Legacy => assets_root.join("virtual").join(&assets.index_id),
                VirtualKind::Resources => game_dir.join("resources"),
            };
            let objects = assets_root.join("objects");
            let t = target.clone();
            tokio::task::spawn_blocking(move || copy_virtual(&objects, &t, &names)).await??;
            target
        }
        None => assets_root.clone(),
    };

    let mut classpath = libs.classpath;
    classpath.push(client_jar);

    send("done", Progress::default());
    Ok(Prepared {
        version,
        classpath,
        java: java_path,
        natives_dir,
        assets_root,
        assets_index: assets.index_id,
        game_assets,
        logging_arg,
    })
}

fn extract_natives(jars: &[(PathBuf, Vec<String>)], dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (jar, excludes) in jars {
        let file = std::fs::File::open(jar).with_context(|| format!("Falta {}", jar.display()))?;
        let mut zip = zip::ZipArchive::new(file)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().to_string();
            if entry.is_dir()
                || name.starts_with("META-INF/")
                || excludes.iter().any(|ex| name.starts_with(ex.as_str()))
            {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".dll") || lower.ends_with(".so") || lower.ends_with(".dylib") || lower.ends_with(".jnilib")) {
                continue;
            }
            // Solo el nombre del archivo: nada de rutas que salgan de la carpeta.
            let Some(fname) = Path::new(&name).file_name() else { continue };
            let out = dir.join(fname);
            if out.exists() && std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) == entry.size() {
                continue;
            }
            let mut f = std::fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut f)?;
        }
    }
    Ok(())
}

fn copy_virtual(objects: &Path, target: &Path, names: &[(String, String)]) -> Result<()> {
    for (name, hash) in names {
        if name.contains("..") {
            continue;
        }
        let dst = target.join(name);
        if dst.exists() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(objects.join(&hash[..2]).join(hash), &dst)?;
    }
    Ok(())
}
