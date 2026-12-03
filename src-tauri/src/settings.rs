//! Ajustes generales de Quark (`<datos>/settings.json`).
//!
//! Java y memoria generales: los perfiles con `mem_global` / `java_global` los heredan
//! (`effective`). Lo general nunca fija versión de Java: siempre es la que pide cada versión de
//! Minecraft; fijar una versión o una ruta solo se puede en un perfil puntual.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::mc::profiles::Profile;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub ram_mb: u32,
    /// mojang · temurin · zulu · graalvm · path (= el más cercano instalado en la PC)
    pub java_source: String,
    pub java_preset: String,
    pub java_args: String,
    /// Qué hace Quark al abrir el juego: stay · minimize · close
    pub on_launch: String,
    pub open_log_on_crash: bool,
    /// Color fijo de la app (0–359). Nada = el del perfil elegido.
    pub accent_hue: Option<u16>,
    pub reduce_motion: bool,
    /// es · en. Nada = todavía no se eligió (se toma el de Windows).
    pub language: Option<String>,
    /// Carpetas de otros launchers elegidas a mano en Importar (Prism portable, MultiMC…).
    pub import_dirs: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ram_mb: 4096,
            java_source: "mojang".into(),
            java_preset: "balanced".into(),
            java_args: String::new(),
            on_launch: "stay".into(),
            open_log_on_crash: true,
            accent_hue: None,
            reduce_motion: false,
            language: None,
            import_dirs: Vec::new(),
        }
    }
}

pub const ON_LAUNCH: [&str; 3] = ["stay", "minimize", "close"];

pub fn load(root: &Path) -> Settings {
    std::fs::read(root.join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(root: &Path, s: &Settings) -> Result<()> {
    std::fs::create_dir_all(root)?;
    let path = root.join("settings.json");
    let tmp = path.with_extension("json.part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// El perfil tal como se instala y se lanza: con lo general donde el perfil lo hereda.
/// No se guarda: el `quark.json` del perfil queda con sus propios valores.
pub fn effective(p: &Profile, s: &Settings) -> Profile {
    let mut e = p.clone();
    if p.mem_global {
        e.ram_mb = s.ram_mb;
    }
    if p.java_global {
        e.java_source = s.java_source.clone();
        e.java_preset = s.java_preset.clone();
        e.java_args = s.java_args.clone();
        e.java_major = None;
        e.java_path = None;
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(extra: serde_json::Value) -> Profile {
        let mut v = serde_json::json!({
            "id": "x", "name": "x", "mcVersion": "1.21.10", "loader": "vanilla", "hue": 0, "ramMb": 4096, "createdAt": 0
        });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn perfil_viejo_queda_propio() {
        let p = profile(serde_json::json!({}));
        assert!(!p.mem_global && !p.java_global);
        let s = Settings { ram_mb: 8192, java_source: "temurin".into(), ..Default::default() };
        let e = effective(&p, &s);
        assert_eq!(e.ram_mb, 4096);
        assert_eq!(e.java_source, "mojang");
    }

    #[test]
    fn effective_hereda_memoria_y_java() {
        let p = profile(serde_json::json!({
            "memGlobal": true, "javaGlobal": true, "javaSource": "temurin", "javaMajor": 21, "javaPreset": "basic"
        }));
        let s = Settings { ram_mb: 8192, java_source: "zulu".into(), java_preset: "optimized".into(), java_args: "-Dx=1".into(), ..Default::default() };
        let e = effective(&p, &s);
        assert_eq!(e.ram_mb, 8192);
        assert_eq!(e.java_source, "zulu");
        assert_eq!(e.java_preset, "optimized");
        assert_eq!(e.java_args, "-Dx=1");
        assert_eq!(e.java_major, None);
    }

    #[test]
    fn solo_memoria() {
        let p = profile(serde_json::json!({ "memGlobal": true, "javaSource": "temurin", "javaMajor": 21 }));
        let e = effective(&p, &Settings { ram_mb: 2048, ..Default::default() });
        assert_eq!(e.ram_mb, 2048);
        assert_eq!((e.java_source.as_str(), e.java_major), ("temurin", Some(21)));
    }

    #[test]
    fn ajustes_viejos_o_rotos_dan_los_de_siempre() {
        let s: Settings = serde_json::from_str(r#"{"ramMb": 6144}"#).unwrap();
        assert_eq!(s.ram_mb, 6144);
        assert_eq!(s.on_launch, "stay");
        assert!(s.open_log_on_crash);
    }
}
