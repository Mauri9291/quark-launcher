//! Cuánto ocupa la carpeta de datos y limpieza de cachés (Ajustes → Almacenamiento).

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;

use super::java;
use super::paths::Paths;
use super::profiles::Profile;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Carpetas de los perfiles (mundos, mods, capturas…).
    pub instances: u64,
    /// Librerías y versiones del juego (compartidas).
    pub libraries: u64,
    pub assets: u64,
    /// Java bajados por Quark.
    pub runtimes: u64,
    /// Lo que se puede borrar sin perder nada (se vuelve a armar o bajar).
    pub caches: u64,
    /// Copias de mundos (todas) y, de eso, las de perfiles que ya no existen.
    pub backups: u64,
    pub backups_orphaned: u64,
}

/// Cachés que se pueden borrar: se rehacen solas. `cache/icons` (texturas sacadas del juego)
/// no entra: los íconos de perfil dependen de ella.
const CACHES: [&str; 6] = ["thumbs", "modicons", "neoforge", "forge", "modrinth", "jdk"];

pub fn dir_size(path: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

pub fn usage(paths: &Paths) -> Usage {
    let cache = paths.root.join("cache");
    Usage {
        instances: dir_size(&paths.instances()),
        libraries: dir_size(&paths.libraries()) + dir_size(&paths.root.join("versions")),
        assets: dir_size(&paths.assets()),
        runtimes: dir_size(&paths.runtimes()),
        caches: CACHES.iter().map(|c| dir_size(&cache.join(c))).sum(),
        backups: super::backups::total_size(paths, None),
        backups_orphaned: super::backups::orphans(paths).iter().map(|id| super::backups::total_size(paths, Some(id))).sum(),
    }
}

/// Qué Javas de `runtimes/` se usan. Devuelve nombres de carpeta; `*mojang` o `*<fuente>` = no se
/// pudo saber cuál (falta el JSON de la versión): se conservan todos los de ese origen.
pub fn runtimes_in_use(paths: &Paths, profiles: &[Profile]) -> HashSet<String> {
    let mut keep = HashSet::new();
    for p in profiles {
        let version = std::fs::read(paths.version_json(&p.mc_version))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        match (p.java_source.as_str(), version) {
            ("mojang", Some(v)) => {
                keep.insert(java::component_for(&v));
            }
            ("mojang", None) => {
                keep.insert("*mojang".into());
            }
            ("path", _) => {}
            (src, v) => match p.java_major.or(v.as_ref().map(java::required_major)) {
                Some(m) => {
                    keep.insert(format!("{src}-{m}"));
                }
                None => {
                    keep.insert(format!("*{src}"));
                }
            },
        }
    }
    keep
}

/// Las carpetas de Java que baja Quark de otras distribuciones se llaman `<fuente>-<versión>`.
fn source_of(dir_name: &str) -> &str {
    match dir_name.rsplit_once('-') {
        Some((src, n)) if n.chars().all(|c| c.is_ascii_digit()) && ["temurin", "zulu", "graalvm"].contains(&src) => src,
        _ => "mojang",
    }
}

/// Borra las cachés y los Javas que no están en `keep` (ver `runtimes_in_use`).
/// Devuelve los bytes liberados.
pub fn clear_cache(paths: &Paths, keep: &HashSet<String>) -> u64 {
    let mut freed = 0;
    let cache = paths.root.join("cache");
    for c in CACHES {
        let d = cache.join(c);
        let size = dir_size(&d);
        if std::fs::remove_dir_all(&d).is_ok() {
            freed += size;
        }
    }
    if let Ok(rd) = std::fs::read_dir(paths.runtimes()) {
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            let name = e.file_name().to_string_lossy().into_owned();
            if keep.contains(&name) || keep.contains(&format!("*{}", source_of(&name))) {
                continue;
            }
            let size = dir_size(&e.path());
            if std::fs::remove_dir_all(e.path()).is_ok() {
                freed += size;
            }
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(name: &str) -> Paths {
        let d = std::env::temp_dir().join(format!("quark-storage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Paths::new(d)
    }

    fn file(p: &Path, bytes: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn clear_cache_respeta_los_usados() {
        let p = paths("clear");
        let rt = p.runtimes();
        file(&rt.join("temurin-21").join("bin").join("java.exe"), 10);
        file(&rt.join("zulu-8").join("bin").join("java.exe"), 20);
        file(&rt.join("java-runtime-delta").join("bin").join("java.exe"), 40);
        file(&p.root.join("cache").join("thumbs").join("a").join("x.jpg"), 5);
        file(&p.root.join("cache").join("icons").join("diamond.png"), 7);
        let keep: HashSet<String> = ["temurin-21".to_string(), "java-runtime-delta".to_string()].into();
        let freed = clear_cache(&p, &keep);
        assert_eq!(freed, 25);
        assert!(rt.join("temurin-21").exists());
        assert!(rt.join("java-runtime-delta").exists());
        assert!(!rt.join("zulu-8").exists());
        assert!(!p.root.join("cache").join("thumbs").exists());
        assert!(p.root.join("cache").join("icons").exists());
        let _ = std::fs::remove_dir_all(&p.root);
    }

    #[test]
    fn sin_json_conserva_todo_ese_origen() {
        let p = paths("comodin");
        file(&p.runtimes().join("java-runtime-gamma").join("x"), 3);
        file(&p.runtimes().join("zulu-17").join("x"), 3);
        let keep: HashSet<String> = ["*mojang".to_string()].into();
        assert_eq!(clear_cache(&p, &keep), 3);
        assert!(p.runtimes().join("java-runtime-gamma").exists());
        assert!(!p.runtimes().join("zulu-17").exists());
        let _ = std::fs::remove_dir_all(&p.root);
    }

    #[test]
    fn origen_por_nombre() {
        assert_eq!(source_of("temurin-21"), "temurin");
        assert_eq!(source_of("graalvm-25"), "graalvm");
        assert_eq!(source_of("java-runtime-delta"), "mojang");
        assert_eq!(source_of("jre-legacy"), "mojang");
    }
}
