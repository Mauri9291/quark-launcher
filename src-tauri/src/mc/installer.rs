//! Instalador de Forge y NeoForge (comparten formato: NeoForge nació como fork de Forge).
//!
//! El instalador oficial es un `.jar` que trae
//! - `version.json`: el perfil para el launcher (hereda de Vanilla, como el de Fabric);
//! - `install_profile.json`: librerías y "processors", programas Java que parchean el jar de
//!   Minecraft y dejan el resultado en `libraries/`.
//!
//! Quark hace lo mismo que ese instalador en modo cliente, pero sin la ventana: lo baja, baja sus
//! librerías y corre los processors del lado cliente con el Java del perfil. Al terminar deja una
//! marca (`.quark-ok`) para no repetirlo.
//!
//! Forge hasta 1.12.1 usa el formato viejo: `install_profile.json` con `versionInfo` (el perfil)
//! e `install.filePath` (el jar "universal" adentro del instalador), sin processors. Se convierte
//! al formato nuevo al leerlo, así el resto del camino es el mismo.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use super::download::{self, Job};
use super::paths::Paths;
use super::version::maven_path;

/// Lo que hace falta del instalador: el perfil (para lanzar) y el de instalación.
pub struct Installer {
    /// "Forge" o "NeoForge", para los mensajes.
    pub name: &'static str,
    /// Carpeta de la versión en `versions/` (`forge-…`, `neoforge-…`).
    pub id: String,
    pub path: PathBuf,
    pub version: Value,
    pub profile: Value,
    /// Formato viejo: jar universal adentro del instalador → ruta en `libraries/`.
    legacy_jar: Option<(String, String)>,
}

/// Baja el instalador a `path` (una vez; se verifica con el SHA-1 que publica el Maven).
/// `Ok(false)` si el Maven no lo tiene (404), para probar otro nombre.
pub async fn fetch(client: &reqwest::Client, url: &str, path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(true);
    }
    let sha1 = client.get(format!("{url}.sha1")).send().await?;
    if sha1.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(false);
    }
    let sha1 = if sha1.status().is_success() {
        sha1.text().await.ok().map(|t| t.trim().to_string()).filter(|t| t.len() == 40)
    } else {
        None
    };
    let job = Job { url: url.into(), path: path.to_path_buf(), sha1, size: None };
    download::run(client, vec![job], std::sync::Arc::new(|_| {})).await?;
    Ok(true)
}

fn read_entry(installer: &Path, name: &str, loader: &str) -> Result<Vec<u8>> {
    let file = std::fs::File::open(installer)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut e = zip.by_name(name).with_context(|| format!("El instalador de {loader} no trae {name}"))?;
    let mut buf = Vec::new();
    e.read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_json(installer: &Path, name: &str, loader: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&read_entry(installer, name, loader)?)?)
}

/// Formato viejo (Forge ≤ 1.12.1) → (version.json, install_profile.json sin processors, jar).
fn from_legacy(old: &Value) -> Option<(Value, Value, (String, String))> {
    let info = old.get("versionInfo")?;
    let install = old.get("install")?;
    let coord = install["path"].as_str()?;
    let file_path = install["filePath"].as_str()?;
    let rel = maven_path(coord)?;
    let mut version = info.clone();
    let libs: Vec<Value> = info["libraries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|lib| {
            let name = lib["name"].as_str()?;
            if name == coord {
                // Viene adentro del instalador: se saca a `libraries/`, no se baja.
                return Some(json!({"name": name, "downloads": {"artifact": {"path": rel, "url": ""}}}));
            }
            // `{name, url}` como los de Fabric; sin `url` = las de Mojang. Los `checksums` del
            // formato viejo son varios por librería (uno por empaquetado): no se usan.
            let mut out = json!({"name": name});
            if let Some(url) = lib["url"].as_str() {
                out["url"] = json!(url);
            }
            Some(out)
        })
        .collect();
    version["libraries"] = Value::Array(libs);
    Some((version, json!({"libraries": [], "processors": [], "data": {}}), (file_path.to_string(), rel)))
}

/// Lee el instalador ya bajado y guarda su `version.json` en `versions/<id>/`.
pub async fn load(paths: &Paths, path: PathBuf, name: &'static str, id: String) -> Result<Installer> {
    let p = path.clone();
    let (version, profile, legacy_jar) = tokio::task::spawn_blocking(move || -> Result<(Value, Value, Option<(String, String)>)> {
        let profile = read_json(&p, "install_profile.json", name)?;
        if let Some((v, prof, jar)) = from_legacy(&profile) {
            return Ok((v, prof, Some(jar)));
        }
        let json_name = profile["json"].as_str().unwrap_or("/version.json").trim_start_matches('/').to_string();
        Ok((read_json(&p, &json_name, name)?, profile, None))
    })
    .await??;
    // Queda guardado como cualquier versión, por si se quiere revisar a mano.
    download::write_atomic(&paths.version_json(&id), &serde_json::to_vec_pretty(&version)?).await?;
    Ok(Installer { name, id, path, version, profile, legacy_jar })
}

/// Marca de "processors ya corridos" para esta versión.
fn marker(paths: &Paths, id: &str) -> PathBuf {
    paths.version_dir(id).join(".quark-ok")
}

pub fn processed(paths: &Paths, id: &str) -> bool {
    marker(paths, id).exists()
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

/// Ruta segura adentro del instalador (sin `..` ni unidades).
fn safe_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.split('/').any(|c| c == ".." || c.contains(':'))
}

/// Copia a `libraries/` lo que el instalador trae adentro (`maven/…` y, en el formato viejo, el
/// jar universal) y no está todavía.
fn extract_bundled(inst: &Installer, libs: &Path) -> Result<()> {
    let file = std::fs::File::open(&inst.path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i)?;
        let rel = match (e.name().strip_prefix("maven/"), &inst.legacy_jar) {
            (Some(rel), _) => rel.to_string(),
            (None, Some((file_path, rel))) if e.name() == file_path => rel.clone(),
            _ => continue,
        };
        if e.is_dir() || !safe_rel(&rel) {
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

/// Saca lo que trae el instalador y corre los processors del lado cliente.
/// Bloqueante: llamarlo con `spawn_blocking`.
pub fn run_processors(paths: &Paths, inst: &Installer, mc: &str, client_jar: &Path, java: &Path, log: &dyn Fn(&str)) -> Result<()> {
    let libs = paths.libraries();
    let loader = inst.name;
    extract_bundled(inst, &libs)?;

    // Archivos de `/data/…` del instalador: se sacan a una carpeta temporal.
    let tmp = paths.root.join("cache").join(loader.to_lowercase()).join(format!("tmp-{}", inst.id));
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
                if !safe_rel(inner) {
                    bail!("El instalador de {loader} usa un dato desconocido: {k}");
                }
                let out = tmp.join(inner.replace('/', std::path::MAIN_SEPARATOR_STR));
                if let Some(dir) = out.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&out, read_entry(&inst.path, inner, loader)?)?;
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
                None => bail!("El instalador de {loader} usa un dato desconocido: {key}"),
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
            "{loader}: paso {} de {} ({})",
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
            bail!("Falló la instalación de {loader} {} (paso {}):\n{tail}", inst.id, i + 1);
        }

        // Si el instalador dice qué tiene que salir, se verifica.
        if let Some(outputs) = p["outputs"].as_object() {
            for (file, hash) in outputs {
                let file = fill(file)?;
                let hash = fill(hash.as_str().unwrap_or_default())?;
                let bytes = std::fs::read(&file).with_context(|| format!("{loader} no generó {file}"))?;
                if !download::sha1_hex(&bytes).eq_ignore_ascii_case(&hash) {
                    bail!("{loader} generó {file} distinto de lo esperado");
                }
            }
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(paths.version_dir(&inst.id))?;
    std::fs::write(marker(paths, &inst.id), b"ok")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formato_viejo_de_forge() {
        let old = json!({
            "install": {"path": "net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10", "filePath": "forge-1.7.10-10.13.4.1614-1.7.10-universal.jar"},
            "versionInfo": {
                "id": "1.7.10-Forge10.13.4.1614-1.7.10",
                "mainClass": "net.minecraft.launchwrapper.Launch",
                "minecraftArguments": "--username ${auth_player_name} --tweakClass cpw.mods.fml.common.launcher.FMLTweaker",
                "libraries": [
                    {"name": "net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10", "url": "https://maven.minecraftforge.net/"},
                    {"name": "net.minecraft:launchwrapper:1.12", "serverreq": true},
                    {"name": "org.scala-lang:scala-library:2.11.1", "url": "https://maven.minecraftforge.net/", "checksums": ["a", "b"], "clientreq": true}
                ]
            }
        });
        let (v, prof, (file, rel)) = from_legacy(&old).unwrap();
        assert_eq!(v["mainClass"], "net.minecraft.launchwrapper.Launch");
        assert_eq!(file, "forge-1.7.10-10.13.4.1614-1.7.10-universal.jar");
        assert_eq!(rel, "net/minecraftforge/forge/1.7.10-10.13.4.1614-1.7.10/forge-1.7.10-10.13.4.1614-1.7.10.jar");
        let libs = v["libraries"].as_array().unwrap();
        assert_eq!(libs[0]["downloads"]["artifact"]["url"], "");
        assert_eq!(libs[1], json!({"name": "net.minecraft:launchwrapper:1.12"}));
        assert_eq!(libs[2], json!({"name": "org.scala-lang:scala-library:2.11.1", "url": "https://maven.minecraftforge.net/"}));
        assert_eq!(prof["processors"], json!([]));
        // El formato nuevo no se toca.
        assert!(from_legacy(&json!({"spec": 1, "processors": []})).is_none());
    }

    #[test]
    fn rutas_del_instalador() {
        assert!(safe_rel("data/client.lzma"));
        assert!(!safe_rel("../x"));
        assert!(!safe_rel("C:/x"));
        assert!(!safe_rel(""));
    }
}
