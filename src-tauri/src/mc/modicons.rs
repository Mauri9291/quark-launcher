//! Íconos de los proyectos de Modrinth guardados en disco (`cache/modicons/<proyecto>`), para
//! que la pestaña Contenido los muestre sin conexión. Se bajan al instalar un modpack
//! (precarga) y, si falta alguno, la primera vez que se pide por `quark://modicon/...`.
//! Se guardan achicados a 96 px en PNG; un SVG (no se puede decodificar) queda tal cual.

use std::path::PathBuf;

use anyhow::{Result, bail};
use futures_util::{StreamExt, stream};

use super::modrinth::Item;
use super::paths::Paths;

const SIZE: u32 = 96;
/// Tope de lo que se baja por ícono (los de Modrinth rara vez pasan los 500 KB).
const MAX_BYTES: usize = 4 * 1024 * 1024;

fn dir(paths: &Paths) -> PathBuf {
    paths.root.join("cache").join("modicons")
}

/// Los IDs de Modrinth son alfanuméricos y los de CurseForge, `cf:<número>` (se guarda como
/// `cf-<número>`): cualquier otra cosa no es un nombre de archivo válido.
fn file(paths: &Paths, project: &str) -> Result<PathBuf> {
    let name = match project.strip_prefix("cf:") {
        Some(n) if !n.is_empty() && n.len() <= 20 && n.chars().all(|c| c.is_ascii_digit()) => format!("cf-{n}"),
        Some(_) => bail!("ID de proyecto inválido"),
        None if !project.is_empty() && project.len() <= 64 && project.chars().all(|c| c.is_ascii_alphanumeric()) => project.to_string(),
        None => bail!("ID de proyecto inválido"),
    };
    Ok(dir(paths).join(name))
}

/// Solo se baja de los CDN de Modrinth y CurseForge (la URL llega desde la página).
fn allowed(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && matches!(u.host_str(), Some("cdn.modrinth.com" | "media.forgecdn.net")))
}

pub fn mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/svg+xml"
    }
}

pub fn cached(paths: &Paths, project: &str) -> Option<Vec<u8>> {
    std::fs::read(file(paths, project).ok()?).ok()
}

/// Achica a PNG de 96 px; si no es una imagen que `image` entienda pero parece SVG, la deja igual.
fn normalize(bytes: &[u8]) -> Result<Vec<u8>> {
    match image::load_from_memory(bytes) {
        Ok(img) => {
            let img = if img.width() > SIZE || img.height() > SIZE { img.thumbnail(SIZE, SIZE) } else { img };
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png)?;
            Ok(out.into_inner())
        }
        Err(e) => {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_lowercase();
            if head.contains("<svg") {
                Ok(bytes.to_vec())
            } else {
                bail!("Ícono ilegible: {e}")
            }
        }
    }
}

/// Devuelve el ícono guardado o lo baja, lo achica y lo guarda.
pub async fn get(client: &reqwest::Client, paths: &Paths, project: &str, url: &str) -> Result<Vec<u8>> {
    let path = file(paths, project)?;
    if let Ok(b) = std::fs::read(&path) {
        return Ok(b);
    }
    if !allowed(url) {
        bail!("Origen no permitido");
    }
    let resp = client.get(url).send().await?.error_for_status()?;
    if resp.content_length().is_some_and(|n| n as usize > MAX_BYTES) {
        bail!("Ícono demasiado grande");
    }
    let raw = resp.bytes().await?;
    if raw.len() > MAX_BYTES {
        bail!("Ícono demasiado grande");
    }
    let png = normalize(&raw)?;
    std::fs::create_dir_all(dir(paths))?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &png)?;
    std::fs::rename(&tmp, &path)?;
    Ok(png)
}

/// Baja en paralelo los íconos que todavía no estén guardados. Los que fallan se reintentan
/// cuando Contenido los pida.
pub async fn prefetch(client: &reqwest::Client, paths: &Paths, items: &[Item]) -> usize {
    let todo: Vec<(String, String)> = items
        .iter()
        .filter_map(|i| Some((i.project_id.clone(), i.icon_url.clone()?)))
        .filter(|(pid, _)| file(paths, pid).is_ok_and(|p| !p.exists()))
        .collect();
    stream::iter(todo)
        .map(|(pid, url)| async move { get(client, paths, &pid, &url).await.is_ok() })
        .buffer_unordered(8)
        .filter(|ok| std::future::ready(*ok))
        .count()
        .await
}
