//! Javas que no son el de Mojang: distribuciones que Quark baja (Eclipse Temurin, Azul Zulu,
//! GraalVM Community) y los que ya hay instalados en la PC.
//!
//! Lo bajado va a `runtimes/<distribución>-<versión>/` (el `.quark-ok` guarda la versión exacta).
//! Cada zip se verifica con el SHA-256 que publica su fuente antes de extraerlo.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::download::{self, Job, Progress};
use super::paths::Paths;

/// De dónde sale el Java de un perfil (`Profile::java_source`).
pub const SOURCES: [&str; 5] = ["mojang", "temurin", "zulu", "graalvm", "path"];

/// Versiones grandes que se ofrecen por distribución. GraalVM Community solo publica las nuevas.
pub fn majors(source: &str) -> &'static [u32] {
    match source {
        "temurin" | "zulu" => &[8, 11, 17, 21, 25],
        "graalvm" => &[21, 25],
        _ => &[],
    }
}

pub fn label(source: &str) -> &'static str {
    match source {
        "temurin" => "Eclipse Temurin",
        "zulu" => "Azul Zulu",
        "graalvm" => "GraalVM Community",
        "path" => "Instalado en la PC",
        _ => "Mojang",
    }
}

/// Cliente para zips grandes (GraalVM pesa ~300 MB): sin tope de tiempo total, solo de lectura.
fn big_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Quark/", env!("CARGO_PKG_VERSION"), " (github.com/Mauri9291/quark-launcher)"))
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .expect("cliente http")
}

/// Versión grande de "1.8.0_402", "21.0.5+11", "25", "17.0.2-ea"…
pub fn major_of(version: &str) -> Option<u32> {
    let v = version.trim().trim_matches('"');
    let mut parts = v.split(|c: char| !c.is_ascii_digit());
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

// ---------------------------------------------------------------------------
// Distribuciones que baja Quark
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Package {
    url: String,
    name: String,
    sha256: String,
    size: Option<u64>,
    version: String,
}

async fn json(client: &reqwest::Client, url: &str) -> Result<Value> {
    Ok(client.get(url).send().await?.error_for_status()?.json().await?)
}

/// El zip más nuevo de esa distribución y versión grande, para Windows x64.
async fn resolve(client: &reqwest::Client, source: &str, major: u32) -> Result<Package> {
    let none = || anyhow!("{} no publica Java {major} para Windows x64", label(source));
    match source {
        "temurin" => {
            // JRE alcanza para jugar; si no hay JRE de esa versión, el JDK.
            for image in ["jre", "jdk"] {
                let url = format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot?os=windows&architecture=x64&image_type={image}");
                let arr = json(client, &url).await?;
                let Some(a) = arr.as_array().and_then(|a| a.first()) else { continue };
                let p = &a["binary"]["package"];
                return Ok(Package {
                    url: p["link"].as_str().context("Temurin sin link")?.into(),
                    name: p["name"].as_str().unwrap_or("temurin.zip").into(),
                    sha256: p["checksum"].as_str().context("Temurin sin checksum")?.into(),
                    size: p["size"].as_u64(),
                    version: a["version"]["openjdk_version"].as_str().unwrap_or("?").into(),
                });
            }
            Err(none())
        }
        "zulu" => {
            let base = "https://api.azul.com/metadata/v1/zulu/packages";
            let mut found = None;
            for kind in ["jre", "jdk"] {
                let url = format!(
                    "{base}/?java_version={major}&os=windows&arch=x64&archive_type=zip&java_package_type={kind}\
                     &javafx_bundled=false&latest=true&release_status=ga&availability_types=CA&page_size=1"
                );
                if let Some(uuid) = json(client, &url).await?.as_array().and_then(|a| a.first()).and_then(|x| x["package_uuid"].as_str().map(String::from)) {
                    found = Some(uuid);
                    break;
                }
            }
            let uuid = found.ok_or_else(none)?;
            let d = json(client, &format!("{base}/{uuid}")).await?;
            let version = d["java_version"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x.to_string()).collect::<Vec<_>>().join(".")).unwrap_or_default();
            Ok(Package {
                url: d["download_url"].as_str().context("Zulu sin link")?.into(),
                name: d["name"].as_str().unwrap_or("zulu.zip").into(),
                sha256: d["sha256_hash"].as_str().context("Zulu sin sha256")?.into(),
                size: d["size"].as_u64(),
                version,
            })
        }
        "graalvm" => {
            let rel = json(client, "https://api.github.com/repos/graalvm/graalvm-ce-builds/releases?per_page=40").await?;
            let prefix = format!("graalvm-community-jdk-{major}");
            for r in rel.as_array().into_iter().flatten().filter(|r| r["prerelease"] != true && r["draft"] != true) {
                for a in r["assets"].as_array().into_iter().flatten() {
                    let name = a["name"].as_str().unwrap_or_default();
                    // "graalvm-community-jdk-25.0.2_windows…" o "graalvm-community-jdk-25i6-25.0.5.1_windows…"
                    let rest = name.strip_prefix(&prefix).unwrap_or("x");
                    let ok_sep = rest.starts_with('.') || rest.starts_with('i') || rest.starts_with('_');
                    if !ok_sep || !name.ends_with("_windows-x64_bin.zip") {
                        continue;
                    }
                    let sha = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).context("GraalVM sin sha256")?;
                    let version = name.trim_end_matches("_windows-x64_bin.zip").rsplit(['-']).next().unwrap_or("?").to_string();
                    return Ok(Package {
                        url: a["browser_download_url"].as_str().context("GraalVM sin link")?.into(),
                        name: name.into(),
                        sha256: sha.into(),
                        size: a["size"].as_u64(),
                        version,
                    });
                }
            }
            Err(none())
        }
        other => bail!("Quark no baja Java de «{other}»"),
    }
}

pub fn dir(paths: &Paths, source: &str, major: u32) -> PathBuf {
    paths.runtimes().join(format!("{source}-{major}"))
}

/// Java bajado por Quark de esa distribución y versión: (java.exe, versión exacta).
pub fn installed(paths: &Paths, source: &str, major: u32) -> Option<(PathBuf, String)> {
    let d = dir(paths, source, major);
    let version = std::fs::read_to_string(d.join(".quark-ok")).ok()?;
    let exe = d.join("bin").join("java.exe");
    exe.exists().then(|| (exe, version.trim().to_string()))
}

/// Extrae el zip sacando la carpeta de arriba (`jdk-21.0.5+11-jre/bin/…` → `bin/…`).
fn extract_stripped(zip_path: &Path, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path)?)?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(rel) = f.enclosed_name() else { continue }; // rutas raras (../) se ignoran
        let rel: PathBuf = rel.components().skip(1).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut buf = Vec::with_capacity(f.size() as usize);
            f.read_to_end(&mut buf)?;
            std::fs::write(&out, buf)?;
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex::encode(h.finalize()))
}

/// Devuelve el java.exe de esa distribución; si no está, lo baja, verifica y extrae.
pub async fn ensure(paths: &Paths, source: &str, major: u32, on_progress: Arc<dyn Fn(Progress) + Send + Sync>) -> Result<PathBuf> {
    if let Some((exe, _)) = installed(paths, source, major) {
        return Ok(exe);
    }
    let client = big_client();
    let pkg = resolve(&client, source, major).await.map_err(|e| anyhow!("No se pudo consultar {}: {e:#}", label(source)))?;
    let zip_path = paths.root.join("cache").join("jdk").join(super::modrinth::safe_name(&pkg.name)?);
    download::run(&client, vec![Job { url: pkg.url.clone(), path: zip_path.clone(), sha1: None, size: pkg.size }], on_progress).await?;

    let zp = zip_path.clone();
    let want = pkg.sha256.to_lowercase();
    let got = tokio::task::spawn_blocking(move || sha256_file(&zp)).await??;
    if got != want {
        let _ = std::fs::remove_file(&zip_path);
        bail!("El Java bajado de {} no coincide con su suma SHA-256: se borró. Probá de nuevo.", label(source));
    }

    let target = dir(paths, source, major);
    let tmp = target.with_extension("part");
    let _ = std::fs::remove_dir_all(&tmp);
    let (zp, t) = (zip_path.clone(), tmp.clone());
    tokio::task::spawn_blocking(move || extract_stripped(&zp, &t)).await??;
    if !tmp.join("bin").join("java.exe").exists() {
        let _ = std::fs::remove_dir_all(&tmp);
        bail!("El zip de {} no trae bin\\java.exe", label(source));
    }
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(&tmp, &target)?;
    std::fs::write(target.join(".quark-ok"), &pkg.version)?;
    let _ = std::fs::remove_file(&zip_path);
    Ok(target.join("bin").join("java.exe"))
}

// ---------------------------------------------------------------------------
// Javas instalados en la PC
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Ruta a java.exe
    pub path: String,
    pub version: String,
    pub major: u32,
    /// Quién lo publica (del archivo `release`), o la carpeta donde estaba.
    pub vendor: String,
}

/// El Java de la PC que mejor sirve: el de versión más baja que alcance `required`.
pub fn nearest(found: &[Found], required: u32) -> Option<&Found> {
    found.iter().filter(|f| f.major >= required).min_by_key(|f| f.major)
}

/// Lee `release` (JAVA_VERSION, IMPLEMENTOR) de la carpeta de un Java; si no está, corre `java -version`.
pub fn inspect(exe: &Path) -> Option<Found> {
    let home = exe.parent()?.parent()?;
    let mut version = None;
    let mut vendor = None;
    if let Ok(txt) = std::fs::read_to_string(home.join("release")) {
        for line in txt.lines() {
            if let Some(v) = line.strip_prefix("JAVA_VERSION=") {
                version = Some(v.trim_matches('"').to_string());
            } else if let Some(v) = line.strip_prefix("IMPLEMENTOR=") {
                vendor = Some(v.trim_matches('"').to_string());
            }
        }
    }
    if version.is_none() {
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("-version");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // sin ventana de consola
        }
        let out = cmd.output().ok()?;
        let text = String::from_utf8_lossy(&out.stderr);
        version = text.split('"').nth(1).map(String::from);
    }
    let version = version?;
    Some(Found {
        path: exe.to_string_lossy().into_owned(),
        major: major_of(&version)?,
        vendor: vendor.unwrap_or_else(|| home.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
        version,
    })
}

/// Busca Javas en los lugares de siempre: Program Files (Oracle, Adoptium, Zulu, Microsoft,
/// Liberica, Corretto, Semeru, GraalVM), JAVA_HOME, la app de Modrinth y el launcher oficial.
/// No incluye los que bajó Quark (esos se muestran aparte).
pub fn detect() -> Vec<Found> {
    let mut homes: Vec<PathBuf> = Vec::new();
    let mut children = |dir: PathBuf| {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            homes.extend(rd.flatten().map(|e| e.path()));
        }
    };
    for pf in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Ok(root) = std::env::var(pf) else { continue };
        for vendor in ["Java", "Eclipse Adoptium", "Zulu", "Microsoft", "BellSoft", "Amazon Corretto", "Semeru", "IBM", "GraalVM"] {
            children(PathBuf::from(&root).join(vendor));
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let appdata = PathBuf::from(appdata);
        children(appdata.join("ModrinthApp").join("meta").join("java_versions"));
        // Launcher oficial: .minecraft/runtime/<componente>/windows-x64/<componente>
        if let Ok(rd) = std::fs::read_dir(appdata.join(".minecraft").join("runtime")) {
            for c in rd.flatten() {
                let name = c.file_name();
                homes.push(c.path().join("windows-x64").join(&name));
            }
        }
    }
    let mut out: Vec<Found> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let java_home = std::env::var("JAVA_HOME").ok().map(PathBuf::from);
    for home in java_home.into_iter().chain(homes) {
        let exe = home.join("bin").join("java.exe");
        let Ok(real) = std::fs::canonicalize(&exe) else { continue };
        if !seen.insert(real) {
            continue; // `Java\latest` y similares apuntan a otra carpeta ya vista
        }
        if let Some(f) = inspect(&exe) {
            out.push(f);
        }
    }
    out.sort_by(|a, b| b.major.cmp(&a.major).then(a.vendor.cmp(&b.vendor)));
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn nearest_elige_el_menor_que_alcanza() {
        let f = |m: u32| Found { path: format!("j{m}"), version: m.to_string(), major: m, vendor: String::new() };
        let all = vec![f(25), f(8), f(21)];
        assert_eq!(nearest(&all, 21).map(|x| x.major), Some(21));
        assert_eq!(nearest(&all, 17).map(|x| x.major), Some(21));
        assert_eq!(nearest(&all, 8).map(|x| x.major), Some(8));
        assert!(nearest(&all, 26).is_none());
    }

    use super::*;

    #[test]
    fn versiones_grandes() {
        assert_eq!(major_of("1.8.0_402"), Some(8));
        assert_eq!(major_of("\"21.0.5\""), Some(21));
        assert_eq!(major_of("25"), Some(25));
        assert_eq!(major_of("17.0.2-ea"), Some(17));
        assert_eq!(major_of("11.0.33.1+1"), Some(11));
        assert_eq!(major_of("x"), None);
    }
}
