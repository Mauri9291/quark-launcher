//! Cargador NeoForge (Minecraft 1.20.2 en adelante).
//!
//! A diferencia de Fabric, NeoForge no se puede armar solo con un JSON: su instalador trae
//! - `version.json`: el perfil para el launcher (hereda de Vanilla, como el de Fabric);
//! - `install_profile.json`: librerías y "processors", programas Java que parchean el jar de
//!   Minecraft y dejan el resultado en `libraries/`.
//!
//! Quark hace lo mismo que el instalador oficial en modo cliente, pero sin la ventana: baja el
//! instalador, sus librerías, y corre los processors del lado cliente con el Java del perfil.
//! Al terminar deja una marca (`.quark-ok`) para no repetirlo.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;

use super::download::{self, Job};
use super::paths::Paths;
use super::version::maven_path;

const MAVEN: &str = "https://maven.neoforged.net/releases";
const VERSIONS_API: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";

/// Todas las versiones publicadas de NeoForge (en orden de publicación).
pub async fn all_versions(client: &reqwest::Client) -> Result<Vec<String>> {
    let v: Value = client.get(VERSIONS_API).send().await?.error_for_status()?.json().await?;
    Ok(v["versions"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default())
}

/// Prefijo de las versiones de NeoForge para una de Minecraft:
/// `1.21.1` → `21.1.`, `1.21` → `21.0.`, `26.3` → `26.3.0.`, `26.1.2` → `26.1.2.`.
fn prefix_for(mc: &str) -> Option<String> {
    let parts: Vec<&str> = mc.split('.').collect();
    if parts.iter().any(|p| p.parse::<u32>().is_err()) {
        return None; // snapshots y versiones raras
    }
    match parts.as_slice() {
        ["1", minor, rest @ ..] => Some(format!("{minor}.{}.", rest.first().copied().unwrap_or("0"))),
        [year, drop] => Some(format!("{year}.{drop}.0.")),
        [year, drop, patch] => Some(format!("{year}.{drop}.{patch}.")),
        _ => None,
    }
}

/// La versión de Minecraft de una de NeoForge (al revés de `prefix_for`).
pub fn mc_of(neo: &str) -> Option<String> {
    let base = neo.split('-').next()?;
    let parts: Vec<&str> = base.split('.').collect();
    if parts.iter().any(|p| p.parse::<u32>().is_err()) {
        return None;
    }
    match parts.as_slice() {
        // 1.x: `21.1.77` → 1.21.1 (`21.0.x` → 1.21)
        [minor, patch, _] if minor.parse::<u32>().ok()? < 26 => {
            Some(if *patch == "0" { format!("1.{minor}") } else { format!("1.{minor}.{patch}") })
        }
        // Año: `26.3.0.119` → 26.3, `26.1.2.130` → 26.1.2
        [year, drop, patch, _] => Some(if *patch == "0" { format!("{year}.{drop}") } else { format!("{year}.{drop}.{patch}") }),
        _ => None,
    }
}

/// Versiones de Minecraft que tienen NeoForge.
pub fn mc_versions(all: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in all {
        if let Some(mc) = mc_of(v) {
            if !out.contains(&mc) {
                out.push(mc);
            }
        }
    }
    out
}

/// La versión más nueva para esa de Minecraft: estable si hay, si no la beta más nueva.
pub fn pick_latest(all: &[String], mc: &str) -> Option<String> {
    let prefix = prefix_for(mc)?;
    let matching: Vec<&String> = all.iter().filter(|v| v.starts_with(&prefix)).collect();
    matching
        .iter()
        .rev()
        .find(|v| !v.contains('-'))
        .or(matching.last())
        .map(|v| v.to_string())
}

pub async fn latest(client: &reqwest::Client, mc: &str) -> Result<String> {
    let all = all_versions(client).await.context("No se pudo leer la lista de versiones de NeoForge")?;
    pick_latest(&all, mc).ok_or_else(|| anyhow!("NeoForge no está disponible para Minecraft {mc}"))
}

pub fn version_id(neo: &str) -> String {
    format!("neoforge-{neo}")
}

fn installer_path(paths: &Paths, neo: &str) -> PathBuf {
    paths.root.join("cache").join("neoforge").join(format!("neoforge-{neo}-installer.jar"))
}

/// Baja el instalador (una vez; se verifica con el SHA-1 que publica el Maven).
pub async fn ensure_installer(client: &reqwest::Client, paths: &Paths, neo: &str) -> Result<PathBuf> {
    let path = installer_path(paths, neo);
    if path.exists() {
        return Ok(path);
    }
    let url = format!("{MAVEN}/net/neoforged/neoforge/{neo}/neoforge-{neo}-installer.jar");
    let sha1 = client
        .get(format!("{url}.sha1"))
        .send()
        .await
        .ok()
        .filter(|r| r.status().is_success());
    let sha1 = match sha1 {
        Some(r) => r.text().await.ok().map(|t| t.trim().to_string()).filter(|t| t.len() == 40),
        None => None,
    };
    let job = Job { url, path: path.clone(), sha1, size: None };
    download::run(client, vec![job], std::sync::Arc::new(|_| {})).await?;
    Ok(path)
}

fn read_entry(installer: &Path, name: &str) -> Result<Vec<u8>> {
    let file = std::fs::File::open(installer)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut e = zip.by_name(name).with_context(|| format!("El instalador de NeoForge no trae {name}"))?;
    let mut buf = Vec::new();
    e.read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_json(installer: &Path, name: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&read_entry(installer, name)?)?)
}

/// Lo que hace falta del instalador: el perfil (para lanzar) y el de instalación.
pub struct Installer {
    pub path: PathBuf,
    pub version: Value,
    pub profile: Value,
}

pub async fn load(client: &reqwest::Client, paths: &Paths, neo: &str) -> Result<Installer> {
    let path = ensure_installer(client, paths, neo).await?;
    let p = path.clone();
    let (version, profile) = tokio::task::spawn_blocking(move || -> Result<(Value, Value)> {
        Ok((read_json(&p, "version.json")?, read_json(&p, "install_profile.json")?))
    })
    .await??;
    // Queda guardado como cualquier versión, por si se quiere revisar a mano.
    let id = version_id(neo);
    download::write_atomic(&paths.version_json(&id), &serde_json::to_vec_pretty(&version)?).await?;
    Ok(Installer { path, version, profile })
}

/// Marca de "processors ya corridos" para esta versión.
fn marker(paths: &Paths, neo: &str) -> PathBuf {
    paths.version_dir(&version_id(neo)).join(".quark-ok")
}

pub fn processed(paths: &Paths, neo: &str) -> bool {
    marker(paths, neo).exists()
}

/// Librerías del instalador (las de los processors y las del perfil) que se bajan de internet.
/// Las que no tienen URL vienen adentro del instalador (`maven/…`) o las generan los processors.
pub fn jobs(inst: &Installer, libs: &Path) -> Vec<Job> {
    let mut out = Vec::new();
    for list in [&inst.profile["libraries"], &inst.version["libraries"]] {
        for lib in list.as_array().into_iter().flatten() {
            let a = &lib["downloads"]["artifact"];
            let (Some(path), Some(url)) = (a["path"].as_str(), a["url"].as_str()) else { continue };
            if url.is_empty() {
                continue;
            }
            out.push(Job {
                url: url.into(),
                path: libs.join(path),
                sha1: a["sha1"].as_str().map(Into::into),
                size: a["size"].as_u64(),
            });
        }
    }
    out
}

/// Copia a `libraries/` lo que el instalador trae adentro (`maven/…`) y no está todavía.
fn extract_bundled(installer: &Path, libs: &Path) -> Result<()> {
    let file = std::fs::File::open(installer)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i)?;
        let Some(rel) = e.name().strip_prefix("maven/").map(String::from) else { continue };
        if e.is_dir() || rel.is_empty() || rel.split('/').any(|c| c == ".." || c.contains(':')) {
            continue;
        }
        let out = libs.join(&rel);
        if out.exists() && std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) == e.size() {
            continue;
        }
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut f = std::fs::File::create(&out)?;
        std::io::copy(&mut e, &mut f)?;
    }
    Ok(())
}

fn main_class(jar: &Path) -> Result<String> {
    let file = std::fs::File::open(jar).with_context(|| format!("Falta {}", jar.display()))?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut e = zip.by_name("META-INF/MANIFEST.MF")?;
    let mut text = String::new();
    e.read_to_string(&mut text)?;
    text.lines()
        .find_map(|l| l.strip_prefix("Main-Class:").map(|v| v.trim().to_string()))
        .ok_or_else(|| anyhow!("{} no tiene clase principal", jar.display()))
}

fn client_processors(inst: &Installer) -> Vec<Value> {
    inst.profile["processors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["sides"].as_array().is_none_or(|s| s.iter().any(|x| x == "client")))
        .cloned()
        .collect()
}

/// Cuántos pasos (processors) corre la instalación en el cliente.
pub fn client_steps(inst: &Installer) -> u64 {
    client_processors(inst).len() as u64
}

/// Corre los processors del lado cliente. Bloqueante: llamarlo con `spawn_blocking`.
pub fn run_processors(paths: &Paths, inst: &Installer, neo: &str, mc: &str, client_jar: &Path, java: &Path, log: &dyn Fn(&str)) -> Result<()> {
    let libs = paths.libraries();
    extract_bundled(&inst.path, &libs)?;

    // Archivos de `/data/…` del instalador: se sacan a una carpeta temporal.
    let tmp = paths.root.join("cache").join("neoforge").join(format!("tmp-{neo}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;

    let lib_path = |coord: &str| -> Result<String> {
        let rel = maven_path(coord).ok_or_else(|| anyhow!("Coordenada inválida: {coord}"))?;
        Ok(libs.join(rel).to_string_lossy().into_owned())
    };

    let mut data: HashMap<String, String> = HashMap::new();
    data.insert("SIDE".into(), "client".into());
    data.insert("MINECRAFT_JAR".into(), client_jar.to_string_lossy().into_owned());
    data.insert("MINECRAFT_VERSION".into(), mc.into());
    data.insert("ROOT".into(), paths.root.to_string_lossy().into_owned());
    data.insert("INSTALLER".into(), inst.path.to_string_lossy().into_owned());
    data.insert("LIBRARY_DIR".into(), libs.to_string_lossy().into_owned());
    if let Some(map) = inst.profile["data"].as_object() {
        for (k, v) in map {
            let Some(val) = v["client"].as_str() else { continue };
            let resolved = if let Some(c) = val.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
                lib_path(c)?
            } else if let Some(lit) = val.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
                lit.to_string()
            } else if let Some(inner) = val.strip_prefix('/') {
                let out = tmp.join(inner.replace('/', std::path::MAIN_SEPARATOR_STR));
                if let Some(dir) = out.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&out, read_entry(&inst.path, inner)?)?;
                out.to_string_lossy().into_owned()
            } else {
                val.to_string()
            };
            data.insert(k.clone(), resolved);
        }
    }

    // `{CLAVE}` → dato, `[coordenada]` → ruta en libraries.
    let fill = |arg: &str| -> Result<String> {
        if let Some(c) = arg.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            return lib_path(c);
        }
        let mut out = String::new();
        let mut rest = arg;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            };
            let key = &after[..end];
            match data.get(key) {
                Some(v) => out.push_str(v),
                None => bail!("El instalador de NeoForge usa un dato desconocido: {key}"),
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    };

    let client_side = client_processors(inst);
    for (i, p) in client_side.iter().enumerate() {
        let jar_coord = p["jar"].as_str().context("Processor sin jar")?;
        let jar = PathBuf::from(lib_path(jar_coord)?);
        let mut cp = vec![jar.to_string_lossy().into_owned()];
        for c in p["classpath"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            cp.push(lib_path(c)?);
        }
        let args: Vec<String> = p["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(fill)
            .collect::<Result<_>>()?;
        let task = args.iter().position(|a| a == "--task").and_then(|k| args.get(k + 1)).cloned();
        log(&format!(
            "NeoForge: paso {} de {} ({})",
            i + 1,
            client_side.len(),
            task.unwrap_or_else(|| jar_coord.split(':').nth(1).unwrap_or(jar_coord).to_string())
        ));

        let mut cmd = std::process::Command::new(java);
        cmd.arg("-cp").arg(cp.join(";")).arg(main_class(&jar)?).args(&args).current_dir(&tmp);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // sin ventana de consola
        }
        let out = cmd.output().with_context(|| format!("No se pudo correr Java ({})", java.display()))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let std = String::from_utf8_lossy(&out.stdout);
            let tail: Vec<&str> = err.lines().chain(std.lines()).filter(|l| !l.trim().is_empty()).collect();
            let tail = tail[tail.len().saturating_sub(6)..].join("\n");
            bail!("Falló la instalación de NeoForge {neo} (paso {}):\n{tail}", i + 1);
        }

        // Si el instalador dice qué tiene que salir, se verifica.
        if let Some(outputs) = p["outputs"].as_object() {
            for (file, hash) in outputs {
                let file = fill(file)?;
                let hash = fill(hash.as_str().unwrap_or_default())?;
                let bytes = std::fs::read(&file).with_context(|| format!("NeoForge no generó {file}"))?;
                if !download::sha1_hex(&bytes).eq_ignore_ascii_case(&hash) {
                    bail!("NeoForge generó {file} distinto de lo esperado");
                }
            }
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(paths.version_dir(&version_id(neo)))?;
    std::fs::write(marker(paths, neo), b"ok")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<String> {
        ["20.2.93", "21.0.167", "21.1.77", "21.1.268", "21.2.1-beta", "26.1.0.19-beta", "26.1.2.130", "26.3.0.118", "26.3.0.119", "0.25w14craftmine.5-beta"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn prefijos() {
        assert_eq!(prefix_for("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(prefix_for("1.21").as_deref(), Some("21.0."));
        assert_eq!(prefix_for("26.3").as_deref(), Some("26.3.0."));
        assert_eq!(prefix_for("26.1.2").as_deref(), Some("26.1.2."));
        assert_eq!(prefix_for("25w14a"), None);
    }

    #[test]
    fn elige_estable_y_si_no_beta() {
        assert_eq!(pick_latest(&all(), "1.21.1").as_deref(), Some("21.1.268"));
        assert_eq!(pick_latest(&all(), "1.21.2").as_deref(), Some("21.2.1-beta"));
        assert_eq!(pick_latest(&all(), "26.3").as_deref(), Some("26.3.0.119"));
        assert_eq!(pick_latest(&all(), "26.1").as_deref(), Some("26.1.0.19-beta"));
        assert_eq!(pick_latest(&all(), "1.20.1"), None);
    }

    #[test]
    fn versiones_de_mc() {
        assert_eq!(mc_versions(&all()), ["1.20.2", "1.21", "1.21.1", "1.21.2", "26.1", "26.1.2", "26.3"]);
    }
}
