//! Dónde guarda todo Quark. Las librerías, los assets, las versiones y los Java son
//! compartidos; cada perfil tiene su propia carpeta de juego.
//!
//! ```text
//! <datos>/
//!   libraries/  assets/  versions/<id>/  runtimes/<componente>/
//!   instances/<perfil>/quark.json
//!   instances/<perfil>/minecraft/      ← carpeta del juego (mundos, mods, opciones)
//! ```

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// Usa la ruta REAL de la carpeta (resuelve enlaces y redirecciones, como la virtualización de
    /// Windows para apps empaquetadas). Si no, Java 25 ve los jars en otra ruta que la del classpath
    /// y Fabric carga sus propias clases dos veces ("cannot be cast to ... PreLaunchEntrypoint").
    pub fn new(root: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&root);
        let root = std::fs::canonicalize(&root).map(strip_verbatim).unwrap_or(root);
        Self { root }
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }
    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.root.join("versions").join(id)
    }
    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }
    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }
    pub fn natives(&self, id: &str) -> PathBuf {
        self.version_dir(id).join("natives")
    }
    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }
    pub fn instance_dir(&self, profile: &str) -> PathBuf {
        self.instances().join(profile)
    }
    pub fn game_dir(&self, profile: &str) -> PathBuf {
        self.instance_dir(profile).join("minecraft")
    }
    pub fn profile_file(&self, profile: &str) -> PathBuf {
        self.instance_dir(profile).join("quark.json")
    }
}

/// `\\?\C:\...` → `C:\...` (Java y muchos programas no entienden el prefijo).
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p
    }
}

pub fn display(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
