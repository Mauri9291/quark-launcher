//! Archivos sueltos de un perfil: los que están en `mods/`, `resourcepacks/`, `shaderpacks/` o en
//! los `datapacks/` de un mundo pero no en el registro de Contenido (ni Modrinth ni CurseForge
//! los reconocen: se copiaron a mano o vienen de otro lado). Se muestran igual, como "Externo",
//! con lo que diga el propio archivo: nombre, versión, autores e ícono del mod (de cualquier
//! cargador) o del pack.
//!
//! Sus IDs son `local:<tipo>:<archivo>` (y el mundo, en un data pack). No se guardan: se arman
//! al listar. Lo leído de cada jar se guarda en memoria mientras no cambie (fecha y tamaño).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use anyhow::{Context, Result, bail};

use super::fabricmeta;
use super::modrinth::{self, Item};
use super::paths::Paths;

pub fn is_local(id: &str) -> bool {
    id.starts_with("local:")
}

/// `local:mod:sodium.jar` → ("mod", "sodium.jar")
pub fn parse_id(id: &str) -> Result<(String, String)> {
    let rest = id.strip_prefix("local:").context("Id inválido")?;
    let (kind, file) = rest.split_once(':').context("Id inválido")?;
    if !matches!(kind, "mod" | "resourcepack" | "shader" | "datapack") {
        bail!("Id inválido");
    }
    Ok((kind.to_string(), modrinth::safe_name(file)?))
}

#[derive(Clone, Default)]
struct Info {
    name: String,
    version: String,
    authors: Vec<String>,
    icon: Option<Vec<u8>>,
}

type Key = (PathBuf, Option<SystemTime>, u64);
static CACHE: Mutex<Option<HashMap<PathBuf, (Key, Info)>>> = Mutex::new(None);

fn key_of(p: &Path) -> Key {
    let m = std::fs::metadata(p).ok();
    (p.to_path_buf(), m.as_ref().and_then(|m| m.modified().ok()), m.map(|m| m.len()).unwrap_or(0))
}

/// Lo que dice el archivo (cacheado). Jar: metadatos del mod. Zip o carpeta de pack:
/// `pack.png` como ícono.
fn info(path: &Path, kind: &str) -> Info {
    let key = key_of(path);
    if let Some((k, i)) = CACHE.lock().unwrap().as_ref().and_then(|c| c.get(path)) {
        if *k == key {
            return i.clone();
        }
    }
    let i = read_info(path, kind);
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(path.to_path_buf(), (key, i.clone()));
    i
}

fn read_info(path: &Path, kind: &str) -> Info {
    if kind == "mod" {
        return fabricmeta::read_any(path)
            .map(|(m, d)| Info { name: if d.name.is_empty() { m.id } else { d.name }, version: d.version, authors: d.authors, icon: d.icon })
            .unwrap_or_default();
    }
    // Packs: el ícono es pack.png (en un zip o en una carpeta).
    let icon = if path.is_dir() {
        std::fs::read(path.join("pack.png")).ok().filter(|b| b.len() <= 512 * 1024)
    } else {
        std::fs::File::open(path).ok().and_then(|f| zip::ZipArchive::new(f).ok()).and_then(|mut z| {
            let e = z.by_name("pack.png").ok()?;
            if e.size() > 512 * 1024 {
                return None;
            }
            let mut b = Vec::new();
            e.take(512 * 1024).read_to_end(&mut b).ok()?;
            Some(b)
        })
    };
    Info { icon, ..Default::default() }
}

/// "sodium-fabric-0.6.0+mc1.21.1.jar" → "sodium-fabric-0.6.0+mc1.21.1"
fn stem(file: &str) -> String {
    file.trim_end_matches(".jar").trim_end_matches(".zip").to_string()
}

/// Carpetas donde puede haber contenido: (carpeta, tipo, mundo).
fn dirs(paths: &Paths, profile: &str) -> Vec<(PathBuf, &'static str, Option<String>)> {
    let game = paths.game_dir(profile);
    let mut out: Vec<(PathBuf, &'static str, Option<String>)> =
        vec![(game.join("mods"), "mod", None), (game.join("resourcepacks"), "resourcepack", None), (game.join("shaderpacks"), "shader", None)];
    if let Ok(rd) = std::fs::read_dir(game.join("saves")) {
        for e in rd.flatten().filter(|e| e.path().join("datapacks").is_dir()) {
            out.push((e.path().join("datapacks"), "datapack", Some(e.file_name().to_string_lossy().into_owned())));
        }
    }
    out
}

/// Ruta del ícono para la app: `quark.localhost/localicon/<perfil>?p=<ruta dentro del juego>`.
fn icon_url(profile: &str, rel: &str) -> String {
    let enc = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    format!("http://quark.localhost/localicon/{}?p={}", enc(profile), enc(rel))
}

// Marcas del cambio de versión de los sueltos (`instances/<id>/local-marks.json`): como no
// están en el registro, se guardan aparte. Clave: id local (sin `.disabled`) + mundo.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Mark {
    id: String,
    #[serde(default)]
    world: Option<String>,
    #[serde(default)]
    off_by_version: Option<String>,
    #[serde(default)]
    updated_off: bool,
}

fn marks_file(paths: &Paths, profile: &str) -> PathBuf {
    paths.instance_dir(profile).join("local-marks.json")
}

fn marks(paths: &Paths, profile: &str) -> Vec<Mark> {
    std::fs::read(marks_file(paths, profile)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Marcas del cambio de versión de un suelto. Sin marcas, se borra su entrada.
pub fn set_marks(paths: &Paths, profile: &str, id: &str, world: Option<&str>, off_by_version: Option<String>, updated_off: bool) -> Result<()> {
    let mut all = marks(paths, profile);
    all.retain(|m| !(m.id == id && m.world.as_deref() == world));
    if off_by_version.is_some() || updated_off {
        all.push(Mark { id: id.into(), world: world.map(Into::into), off_by_version, updated_off });
    }
    std::fs::write(marks_file(paths, profile), serde_json::to_vec_pretty(&all)?)?;
    Ok(())
}

/// Archivos que no están en el registro, como entradas de Contenido.
pub fn scan(paths: &Paths, profile: &str, registry: &[Item]) -> Vec<Item> {
    let game = paths.game_dir(profile);
    let marks = marks(paths, profile);
    let mut out = Vec::new();
    for (dir, kind, world) in dirs(paths, profile) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            let (file, enabled) = match name.strip_suffix(".disabled") {
                Some(f) => (f.to_string(), false),
                None => (name.clone(), true),
            };
            let lower = file.to_lowercase();
            let ok = match kind {
                "mod" => !is_dir && lower.ends_with(".jar"),
                // Packs: zip o carpeta (sin las ocultas ni las de otros programas).
                _ => (is_dir && !file.starts_with('.')) || (!is_dir && lower.ends_with(".zip")),
            };
            if !ok || registry.iter().any(|i| i.kind == kind && i.file == file && i.world == world) {
                continue;
            }
            let i = info(&e.path(), kind);
            let rel = e.path().strip_prefix(&game).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            let mut authors = i.authors.clone();
            authors.truncate(2);
            let pid = format!("local:{kind}:{file}");
            let mark = marks.iter().find(|m| m.id == pid && m.world == world).cloned().unwrap_or_default();
            out.push(Item {
                project_id: pid,
                version_id: String::new(),
                title: if i.name.trim().is_empty() { stem(&file) } else { i.name.clone() },
                version_number: i.version.clone(),
                kind: kind.into(),
                file,
                icon_url: i.icon.as_ref().map(|_| icon_url(profile, &rel)),
                enabled,
                dependency: false,
                author: (!authors.is_empty()).then(|| authors.join(", ")),
                published: None,
                world: world.clone(), off_by_version: mark.off_by_version, updated_off: mark.updated_off,
            });
        }
    }
    out
}

/// Registro + sueltos: lo que muestra Contenido.
pub fn list_all(paths: &Paths, profile: &str) -> Vec<Item> {
    let mut items = modrinth::list(paths, profile);
    let extra = scan(paths, profile, &items);
    items.extend(extra);
    items
}

/// Ícono del archivo en `rel` (ruta dentro de la carpeta del juego).
pub fn icon(paths: &Paths, profile: &str, rel: &str) -> Option<Vec<u8>> {
    super::shots::safe(profile).ok()?;
    let rel = super::mrpack::safe_rel(rel).ok()?;
    let path = paths.game_dir(profile).join(rel);
    let kind = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar")) { "mod" } else { "pack" };
    info(&path, kind).icon
}

fn path_of(paths: &Paths, profile: &str, id: &str, world: Option<&str>) -> Result<(PathBuf, String)> {
    let (kind, file) = parse_id(id)?;
    let dir = modrinth::dir_for(paths, profile, &kind, world)?;
    Ok((dir, file))
}

/// Activa o desactiva un archivo suelto (sumándole o sacándole `.disabled`).
pub fn toggle(paths: &Paths, profile: &str, id: &str, world: Option<&str>, enabled: bool) -> Result<()> {
    let (dir, file) = path_of(paths, profile, id, world)?;
    let on = dir.join(&file);
    let off = dir.join(format!("{file}.disabled"));
    // Una carpeta de pack se carga igual aunque se llame .disabled: no se puede apagar así.
    if on.is_dir() && !enabled {
        bail!("Los packs en carpeta no se pueden desactivar desde acá: quitalo de los packs activos en el juego, o borralo");
    }
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    if !from.exists() {
        return Ok(());
    }
    std::fs::rename(&from, &to).with_context(|| format!("No se pudo renombrar {}", from.display()))?;
    // A mano: las marcas del cambio de versión ya no valen.
    set_marks(paths, profile, id, world, None, false)
}

/// Borra un archivo (o carpeta de pack) suelto.
pub fn remove(paths: &Paths, profile: &str, id: &str, world: Option<&str>) -> Result<()> {
    let (dir, file) = path_of(paths, profile, id, world)?;
    for p in [dir.join(&file), dir.join(format!("{file}.disabled"))] {
        if p.is_dir() {
            std::fs::remove_dir_all(&p)?;
        } else if p.exists() {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn marcas_de_sueltos() {
        let root = std::env::temp_dir().join(format!("quark-lmarcas-{}", crate::mc::profiles::now_ms()));
        let paths = Paths::new(root);
        let p = crate::mc::profiles::create(&paths, "L", "1.21.1", "fabric", Some("0.16.9".into())).unwrap();
        let mods = paths.game_dir(&p.id).join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("suelto.jar"), b"no es un zip").unwrap();
        let id = "local:mod:suelto.jar";
        // Apagado por un cambio de versión: la marca sigue aunque ahora sea .disabled.
        std::fs::rename(mods.join("suelto.jar"), mods.join("suelto.jar.disabled")).unwrap();
        set_marks(&paths, &p.id, id, None, Some("1.21.1".into()), false).unwrap();
        let it = scan(&paths, &p.id, &[]).into_iter().find(|i| i.project_id == id).unwrap();
        assert!(!it.enabled);
        assert_eq!(it.off_by_version.as_deref(), Some("1.21.1"));
        // Prenderlo a mano borra la marca.
        toggle(&paths, &p.id, id, None, true).unwrap();
        let it = scan(&paths, &p.id, &[]).into_iter().find(|i| i.project_id == id).unwrap();
        assert_eq!(it.off_by_version, None);
    }

    fn jar(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, c) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(c).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn sueltos_identificados_y_operables() {
        let root = std::env::temp_dir().join(format!("quark-local-{}", super::super::profiles::now_ms()));
        let paths = Paths::new(root.clone());
        let game = paths.game_dir("p");
        for d in ["mods", "resourcepacks", "saves/Mundo/datapacks"] {
            std::fs::create_dir_all(game.join(d)).unwrap();
        }
        std::fs::create_dir_all(paths.instance_dir("p")).unwrap();
        jar(&game.join("mods/mio.jar"), &[("fabric.mod.json", br#"{"id":"mio","version":"1.2","name":"Mi Mod","authors":["Mauri",{"name":"Otro"}],"icon":"icon.png"}"#), ("icon.png", b"\x89PNGx")]);
        jar(&game.join("mods/forge.jar.disabled"), &[("META-INF/mods.toml", b"[[mods]]\nmodId=\"fm\"\nversion=\"3.0\"\ndisplayName=\"Forge Mod\"\nauthors=\"A, B, C\"\n")]);
        jar(&game.join("mods/nada.jar"), &[("x.txt", b"x")]);
        std::fs::write(game.join("mods/leeme.txt"), b"x").unwrap();
        std::fs::write(game.join("mods/registrado.jar"), b"x").unwrap();
        std::fs::create_dir_all(game.join("resourcepacks/Carpeta pack")).unwrap();
        jar(&game.join("saves/Mundo/datapacks/dp.zip"), &[("pack.mcmeta", b"{}")]);
        let reg = vec![Item { project_id: "AAA".into(), version_id: "v".into(), title: "R".into(), version_number: "1".into(), kind: "mod".into(), file: "registrado.jar".into(), icon_url: None, enabled: true, dependency: false, author: None, published: None, world: None, off_by_version: None, updated_off: false }];
        let got = scan(&paths, "p", &reg);
        let ids: Vec<&str> = got.iter().map(|i| i.project_id.as_str()).collect();
        assert_eq!(ids, ["local:mod:forge.jar", "local:mod:mio.jar", "local:mod:nada.jar", "local:resourcepack:Carpeta pack", "local:datapack:dp.zip"]);
        let mio = &got[1];
        assert_eq!((mio.title.as_str(), mio.version_number.as_str(), mio.author.as_deref()), ("Mi Mod", "1.2", Some("Mauri, Otro")));
        assert!(mio.icon_url.as_deref().unwrap().contains("localicon/p?p=mods%2Fmio.jar"));
        assert_eq!(icon(&paths, "p", "mods/mio.jar").as_deref(), Some(&b"\x89PNGx"[..]));
        let fm = &got[0];
        assert_eq!((fm.title.as_str(), fm.enabled, fm.author.as_deref()), ("Forge Mod", false, Some("A, B")));
        assert_eq!(got[2].title, "nada");
        assert_eq!(got[4].world.as_deref(), Some("Mundo"));

        toggle(&paths, "p", "local:mod:forge.jar", None, true).unwrap();
        assert!(game.join("mods/forge.jar").exists());
        remove(&paths, "p", "local:resourcepack:Carpeta pack", None).unwrap();
        assert!(!game.join("resourcepacks/Carpeta pack").exists());
        remove(&paths, "p", "local:datapack:dp.zip", Some("Mundo")).unwrap();
        assert!(!game.join("saves/Mundo/datapacks/dp.zip").exists());
        assert!(parse_id("local:mod:../x.jar").is_ok_and(|(_, f)| f == "x.jar"));
        assert!(parse_id("local:otro:x").is_err());
        assert!(icon(&paths, "p", "../../x").is_none());
        let _ = std::fs::remove_dir_all(root);
    }
}
