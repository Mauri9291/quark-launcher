//! Capturas de pantalla de un perfil (`<juego>/screenshots`, las que saca Minecraft con F2).
//! La UI las pide por el protocolo propio `quark://` (ver `lib.rs`): miniaturas JPEG chicas
//! guardadas en `cache/thumbs/<perfil>/` y el archivo original para verlas grandes.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::paths::Paths;

const THUMB_W: u32 = 480;
const THUMB_H: u32 = 270;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub name: String,
    /// Milisegundos desde 1970 (fecha de la captura).
    pub taken: u64,
}

/// Nombre de archivo o id de perfil sin rutas ni trucos.
pub fn safe(part: &str) -> Result<&str> {
    if part.is_empty() || part.contains(['/', '\\', ':']) || part.contains("..") || part.starts_with('.') {
        bail!("Nombre inválido");
    }
    Ok(part)
}

fn dir(paths: &Paths, profile: &str) -> PathBuf {
    paths.game_dir(profile).join("screenshots")
}

fn is_image(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg")
}

/// Capturas del perfil, de la más nueva a la más vieja.
pub fn list(paths: &Paths, profile: &str) -> Result<Vec<Shot>> {
    safe(profile)?;
    let Ok(rd) = std::fs::read_dir(dir(paths, profile)) else { return Ok(Vec::new()) };
    let mut out: Vec<Shot> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !is_image(&name) {
                return None;
            }
            let taken = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            Some(Shot { name, taken })
        })
        .collect();
    out.sort_by(|a, b| b.taken.cmp(&a.taken));
    Ok(out)
}

pub fn original(paths: &Paths, profile: &str, name: &str) -> Result<(Vec<u8>, &'static str)> {
    let path = dir(paths, safe(profile)?).join(safe(name)?);
    let bytes = std::fs::read(&path).with_context(|| format!("No existe {}", path.display()))?;
    let mime = if name.to_ascii_lowercase().ends_with(".png") { "image/png" } else { "image/jpeg" };
    Ok((bytes, mime))
}

/// Miniatura JPEG; se genera una vez y se rehace si la captura cambió.
pub fn thumbnail(paths: &Paths, profile: &str, name: &str) -> Result<Vec<u8>> {
    let src = dir(paths, safe(profile)?).join(safe(name)?);
    let cache = paths.root.join("cache").join("thumbs").join(profile).join(format!("{name}.jpg"));
    let src_time = std::fs::metadata(&src).and_then(|m| m.modified()).context("No existe la captura")?;
    if let Ok(t) = std::fs::metadata(&cache).and_then(|m| m.modified()) {
        if t >= src_time {
            if let Ok(b) = std::fs::read(&cache) {
                return Ok(b);
            }
        }
    }
    let img = image::open(&src).context("No se pudo leer la captura")?;
    let small = img.thumbnail(THUMB_W, THUMB_H).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82).encode_image(&small)?;
    if let Some(parent) = cache.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&cache, &out);
    Ok(out)
}
