//! Copias de los mundos de un perfil (`backups/<perfil>/<mundo>/<id>/`), fuera de `saves/` para
//! que Minecraft no las vea. Al lado de cada copia, `<id>.json` con sus datos: así la carpeta
//! copiada queda idéntica al mundo. Se restauran siempre como mundo nuevo (nunca se pisa nada).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::paths::Paths;
use super::shots::safe;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// Carpeta de la copia: AAAA-MM-DD_HHMMSS (con -2, -3… si se repite).
    pub id: String,
    /// Carpeta del mundo en `saves/`.
    pub world: String,
    /// Nombre visible del mundo al copiarlo.
    pub world_name: String,
    pub created_ms: u64,
    /// manual · auto
    pub reason: String,
    /// P. ej. "antes de pasar a 1.21.10".
    #[serde(default)]
    pub note: Option<String>,
    /// Versión de Minecraft del perfil al copiar.
    pub mc_version: String,
    pub size: u64,
}

/// Desde cuántas copias de un mismo mundo se avisa (nunca se borra nada solo).
pub const WARN_AT: usize = 5;

pub fn root(paths: &Paths, profile: &str) -> PathBuf {
    paths.root.join("backups").join(profile)
}

fn world_dir(paths: &Paths, profile: &str, world: &str) -> Result<PathBuf> {
    Ok(paths.game_dir(profile).join("saves").join(safe(world)?))
}

fn meta_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

/// Copia recursiva de una carpeta. Devuelve los bytes copiados. `on_bytes(hechos, total)`.
pub fn copy_dir(from: &Path, to: &Path, on_bytes: &dyn Fn(u64, u64)) -> Result<u64> {
    let total = super::storage::dir_size(from);
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    fn walk(from: &Path, to: &Path, done: &mut u64, total: u64, last: &mut std::time::Instant, on: &dyn Fn(u64, u64)) -> Result<()> {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)?.flatten() {
            let t = e.file_type()?;
            let dest = to.join(e.file_name());
            if t.is_dir() {
                walk(&e.path(), &dest, done, total, last, on)?;
            } else if t.is_file() {
                *done += std::fs::copy(e.path(), &dest).with_context(|| format!("No se pudo copiar {}", e.path().display()))?;
                if last.elapsed().as_millis() >= 150 {
                    *last = std::time::Instant::now();
                    on(*done, total);
                }
            }
        }
        Ok(())
    }
    on_bytes(0, total);
    walk(from, to, &mut done, total, &mut last, on_bytes)?;
    on_bytes(done, total);
    Ok(done)
}

pub fn create(paths: &Paths, profile: &str, world: &str, reason: &str, note: Option<&str>, on_bytes: &dyn Fn(u64, u64)) -> Result<Backup> {
    let src = world_dir(paths, profile, world)?;
    if !src.is_dir() {
        bail!("No existe el mundo {world}");
    }
    let mc_version = super::profiles::get(paths, profile)?.mc_version;
    let dir = root(paths, profile).join(world);
    std::fs::create_dir_all(&dir)?;
    let base = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
    let mut id = base.clone();
    let mut n = 2;
    while dir.join(&id).exists() || meta_file(&dir, &id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let dest = dir.join(&id);
    let size = match copy_dir(&src, &dest, on_bytes) {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dest);
            return Err(e.context(format!("No se pudo copiar el mundo {world}")));
        }
    };
    let b = Backup {
        id,
        world: world.into(),
        world_name: super::worlds::display_name(&src, world),
        created_ms: super::profiles::now_ms(),
        reason: reason.into(),
        note: note.map(Into::into),
        mc_version,
        size,
    };
    std::fs::write(meta_file(&dir, &b.id), serde_json::to_vec_pretty(&b)?)?;
    Ok(b)
}

pub fn list(paths: &Paths, profile: &str) -> Vec<Backup> {
    let mut out = Vec::new();
    let Ok(worlds) = std::fs::read_dir(root(paths, profile)) else { return out };
    for w in worlds.flatten().filter(|e| e.path().is_dir()) {
        let Ok(files) = std::fs::read_dir(w.path()) else { continue };
        for f in files.flatten() {
            let p = f.path();
            if p.extension().is_some_and(|x| x == "json") && p.with_extension("").is_dir() {
                if let Some(b) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Backup>(&b).ok()) {
                    out.push(b);
                }
            }
        }
    }
    out.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then(b.id.cmp(&a.id)));
    out
}

/// Nombre libre en `saves/` para restaurar: "Mundo (copia 28-11)", después "… 2", "… 3".
fn free_folder(saves: &Path, world: &str, created_ms: u64) -> String {
    let day = chrono::DateTime::from_timestamp_millis(created_ms as i64)
        .map(|d| d.with_timezone(&chrono::Local).format("%d-%m").to_string())
        .unwrap_or_default();
    let base = format!("{world} (copia {day})");
    let mut name = base.clone();
    let mut n = 2;
    while saves.join(&name).exists() {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// Le pone "(copia DD/MM)" al nombre visible. Si `level.dat` no se puede leer, queda como está.
fn rename_level(dir: &Path, name: &str, created_ms: u64) {
    use std::io::{Read, Write};
    let path = dir.join("level.dat");
    let Ok(raw) = std::fs::read(&path) else { return };
    let mut bytes = Vec::new();
    if flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut bytes).is_err() {
        return;
    }
    let Ok((root_name, mut root)) = super::nbt::read(&bytes) else { return };
    let day = chrono::DateTime::from_timestamp_millis(created_ms as i64)
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m").to_string())
        .unwrap_or_default();
    if let super::nbt::Nbt::Compound(m) = &mut root {
        if let Some((_, data)) = m.iter_mut().find(|(k, _)| k == "Data") {
            data.set("LevelName", super::nbt::Nbt::Str(format!("{name} (copia {day})")));
        } else {
            return;
        }
    }
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    if enc.write_all(&super::nbt::write(&root_name, &root)).is_ok() {
        if let Ok(out) = enc.finish() {
            let _ = std::fs::write(&path, out);
        }
    }
}

fn find(paths: &Paths, profile: &str, world: &str, id: &str) -> Result<(PathBuf, Backup)> {
    let dir = root(paths, profile).join(safe(world)?);
    let meta = meta_file(&dir, safe(id)?);
    let b: Backup = serde_json::from_slice(&std::fs::read(&meta).context("No se encontró la copia")?)?;
    Ok((dir.join(id), b))
}

pub fn restore(paths: &Paths, from_profile: &str, world: &str, id: &str, to_profile: &str) -> Result<String> {
    let (src, b) = find(paths, from_profile, world, id)?;
    super::profiles::get(paths, to_profile)?;
    let saves = paths.game_dir(to_profile).join("saves");
    std::fs::create_dir_all(&saves)?;
    let folder = free_folder(&saves, world, b.created_ms);
    let dest = saves.join(&folder);
    if let Err(e) = copy_dir(&src, &dest, &|_, _| {}) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e.context("No se pudo restaurar la copia"));
    }
    rename_level(&dest, &b.world_name, b.created_ms);
    Ok(folder)
}

/// Carpeta de una copia (para abrirla en el explorador).
pub fn dir_of(paths: &Paths, profile: &str, world: &str, id: &str) -> Result<PathBuf> {
    Ok(find(paths, profile, world, id)?.0)
}

pub fn delete(paths: &Paths, profile: &str, world: &str, id: &str) -> Result<()> {
    let (dir, _) = find(paths, profile, world, id)?;
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::remove_file(meta_file(dir.parent().unwrap(), id))?;
    // Si era la última del mundo, se va la carpeta del mundo.
    let wdir = root(paths, profile).join(world);
    if std::fs::read_dir(&wdir).map(|mut r| r.next().is_none()).unwrap_or(false) {
        let _ = std::fs::remove_dir(&wdir);
    }
    Ok(())
}

pub fn delete_all(paths: &Paths, profile: &str) -> Result<()> {
    safe(profile)?;
    let r = root(paths, profile);
    if r.is_dir() {
        std::fs::remove_dir_all(&r)?;
    }
    Ok(())
}

pub fn total_size(paths: &Paths, profile: Option<&str>) -> u64 {
    match profile {
        Some(p) => super::storage::dir_size(&root(paths, p)),
        None => super::storage::dir_size(&paths.root.join("backups")),
    }
}

/// Copias de perfiles que ya no existen: (bytes) y borrarlas.
pub fn orphans(paths: &Paths) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(paths.root.join("backups")) else { return vec![] };
    rd.flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|id| !paths.profile_file(id).is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc::profiles;

    fn setup(tag: &str) -> (Paths, String, String) {
        let root = std::env::temp_dir().join(format!("quark-bk-{tag}-{}", profiles::now_ms()));
        let paths = Paths::new(root);
        let a = profiles::create(&paths, "Uno", "1.21.1", "vanilla", None).unwrap().id;
        let b = profiles::create(&paths, "Dos", "1.20.1", "vanilla", None).unwrap().id;
        let w = paths.game_dir(&a).join("saves").join("Mundo");
        std::fs::create_dir_all(w.join("region")).unwrap();
        std::fs::write(w.join("level.dat"), b"no es nbt").unwrap();
        std::fs::write(w.join("region").join("r.0.0.mca"), vec![7u8; 1000]).unwrap();
        (paths, a, b)
    }

    #[test]
    fn crear_y_listar() {
        let (paths, a, _) = setup("crear");
        let b = create(&paths, &a, "Mundo", "manual", None, &|_, _| {}).unwrap();
        let l = list(&paths, &a);
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].world.as_str(), l[0].reason.as_str(), l[0].mc_version.as_str()), ("Mundo", "manual", "1.21.1"));
        assert_eq!(l[0].size, 1000 + 9);
        let dir = root(&paths, &a).join("Mundo").join(&b.id);
        assert_eq!(std::fs::read(dir.join("region").join("r.0.0.mca")).unwrap().len(), 1000);
        // Dos copias en el mismo segundo no se pisan.
        let b2 = create(&paths, &a, "Mundo", "auto", Some("antes de pasar a 1.21.10"), &|_, _| {}).unwrap();
        assert_ne!(b.id, b2.id);
        let l = list(&paths, &a);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].id, b2.id, "la más nueva primero");
        let t = total_size(&paths, Some(&a));
        assert!(t >= 2 * 1009 && t < 2 * 1009 + 2000, "{t}"); // + los .json de cada copia
    }

    #[test]
    fn restaurar_dos_veces_no_pisa() {
        let (paths, a, _) = setup("rest");
        let b = create(&paths, &a, "Mundo", "manual", None, &|_, _| {}).unwrap();
        let f1 = restore(&paths, &a, "Mundo", &b.id, &a).unwrap();
        let f2 = restore(&paths, &a, "Mundo", &b.id, &a).unwrap();
        assert_ne!(f1, f2);
        let saves = paths.game_dir(&a).join("saves");
        for f in [&f1, &f2, &"Mundo".to_string()] {
            assert_eq!(std::fs::read(saves.join(f).join("region").join("r.0.0.mca")).unwrap().len(), 1000, "{f}");
        }
        assert!(f1.starts_with("Mundo (copia "));
    }

    #[test]
    fn restaurar_en_otro_perfil() {
        let (paths, a, b) = setup("otro");
        let c = create(&paths, &a, "Mundo", "manual", None, &|_, _| {}).unwrap();
        let f = restore(&paths, &a, "Mundo", &c.id, &b).unwrap();
        assert!(paths.game_dir(&b).join("saves").join(&f).join("level.dat").is_file());
        assert_eq!(list(&paths, &a).len(), 1);
        assert!(list(&paths, &b).is_empty());
    }

    #[test]
    fn listar_mundo_borrado() {
        let (paths, a, _) = setup("borrado");
        create(&paths, &a, "Mundo", "manual", None, &|_, _| {}).unwrap();
        std::fs::remove_dir_all(paths.game_dir(&a).join("saves").join("Mundo")).unwrap();
        assert_eq!(list(&paths, &a).len(), 1);
    }

    #[test]
    fn borrar_copia_y_todas() {
        let (paths, a, _) = setup("del");
        let b = create(&paths, &a, "Mundo", "manual", None, &|_, _| {}).unwrap();
        create(&paths, &a, "Mundo", "manual", None, &|_, _| {}).unwrap();
        delete(&paths, &a, "Mundo", &b.id).unwrap();
        assert_eq!(list(&paths, &a).len(), 1);
        assert!(!root(&paths, &a).join("Mundo").join(&b.id).exists());
        assert!(delete(&paths, &a, "..", "x").is_err());
        delete_all(&paths, &a).unwrap();
        assert!(list(&paths, &a).is_empty());
        assert!(!root(&paths, &a).exists());
    }

    #[test]
    fn copia_de_mundo_inexistente_falla_sin_dejar_nada() {
        let (paths, a, _) = setup("nada");
        assert!(create(&paths, &a, "NoEsta", "manual", None, &|_, _| {}).is_err());
        assert!(list(&paths, &a).is_empty());
    }
}
