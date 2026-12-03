//! Aspectos (skin + modelo de brazos + capa) guardados por cuenta, y la API de skins de Minecraft.
//!
//! En disco, por cuenta (`accounts/<id>/`):
//! - `aspects.json`: la lista de aspectos.
//! - `skins/<sha1>.png`: los PNG (dos aspectos con la misma skin comparten archivo).
//! - `capes/<capeId>.png`: las capas que Mojang le dio a la cuenta (caché para la preview).
//!
//! API (minecraft.wiki, "Mojang API"; con `Authorization: Bearer <token de Minecraft>`):
//! - `GET  /minecraft/profile` → `skins[]` (id, state ACTIVE/INACTIVE, url, variant CLASSIC/SLIM)
//!   y `capes[]` (id, state, url, alias).
//! - `POST /minecraft/profile/skins` multipart: `variant` = classic|slim, `file` = PNG.
//! - `PUT  /minecraft/profile/capes/active` `{"capeId": "…"}` · `DELETE …/capes/active` la saca.
//! Muchos 429 seguidos al subir skins pueden suspender la cuenta un día: ante 429 no se reintenta.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::accounts;
use crate::mc::download::sha1_hex;

const API: &str = "https://api.minecraftservices.com/minecraft/profile";
const TEXTURES: &str = "https://textures.minecraft.net/";
const MAX_SKIN_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Aspect {
    pub id: String,
    pub name: String,
    /// SHA-1 del PNG de la skin (`skins/<sha1>.png`).
    pub skin: String,
    /// classic · slim
    pub variant: String,
    pub cape_id: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cape {
    pub id: String,
    pub alias: String,
}

/// Lo que la cuenta tiene puesto en Minecraft ahora.
#[derive(Debug, Clone)]
pub struct RemoteState {
    pub skin_url: String,
    pub skin_sha1: String,
    /// Huella de los píxeles (ver `pixel_hash`).
    pub skin_pixels: String,
    pub skin_png: Vec<u8>,
    pub variant: String,
    pub cape_id: Option<String>,
    pub capes: Vec<Cape>,
}

fn dir(root: &Path, acc: &str) -> PathBuf {
    accounts::dir(root, acc)
}

/// Cuánto vale lo consultado a Mojang antes de volver a pedirlo al abrir Tu personaje.
pub const REMOTE_TTL: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Lo que cada cuenta tiene puesto, en memoria durante la sesión de Quark: abrir Tu personaje
/// no vuelve a pedir el perfil ni a bajar la skin mientras no venza. "Usar" siempre consulta
/// de nuevo antes de cambiar nada (ver `apply`).
#[derive(Default)]
pub struct RemoteCache(std::collections::HashMap<String, (std::time::Instant, RemoteState)>);

impl RemoteCache {
    pub fn get(&self, acc: &str, now: std::time::Instant) -> Option<RemoteState> {
        self.0.get(acc).filter(|(at, _)| now.duration_since(*at) < REMOTE_TTL).map(|(_, r)| r.clone())
    }
    pub fn put(&mut self, acc: &str, r: RemoteState, now: std::time::Instant) {
        self.0.insert(acc.to_string(), (now, r));
    }
    pub fn forget(&mut self, acc: &str) {
        self.0.remove(acc);
    }
}

pub fn skin_path(root: &Path, acc: &str, sha1: &str) -> PathBuf {
    dir(root, acc).join("skins").join(format!("{sha1}.png"))
}

pub fn cape_path(root: &Path, acc: &str, cape_id: &str) -> PathBuf {
    dir(root, acc).join("capes").join(format!("{cape_id}.png"))
}

/// Nombre seguro para usar en rutas (ids de Mojang y SHA-1: hex y guiones).
fn safe(s: &str) -> Result<&str> {
    if !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(s)
    } else {
        bail!("Identificador inválido")
    }
}

/// Una skin de Minecraft: PNG de verdad, 64×64 o 64×32, hasta 256 KB.
pub fn validate_skin(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_SKIN_BYTES {
        bail!("La skin pesa más de 256 KB: no parece una skin de Minecraft");
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        bail!("La skin tiene que ser un PNG");
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map_err(|_| anyhow!("El PNG está dañado"))?;
    match (img.width(), img.height()) {
        (64, 64) | (64, 32) => Ok(()),
        (w, h) => bail!("Una skin mide 64×64 (o 64×32 las viejas) y esta mide {w}×{h}"),
    }
}

fn normalize_variant(v: &str) -> Result<String> {
    match v.to_ascii_lowercase().as_str() {
        "classic" => Ok("classic".into()),
        "slim" => Ok("slim".into()),
        other => bail!("Modelo de brazos desconocido: {other}"),
    }
}

// ---------------------------------------------------------------------------
// Aspectos guardados
// ---------------------------------------------------------------------------

pub fn list(root: &Path, acc: &str) -> Vec<Aspect> {
    std::fs::read(dir(root, acc).join("aspects.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(root: &Path, acc: &str, list: &[Aspect]) -> Result<()> {
    let d = dir(root, acc);
    std::fs::create_dir_all(&d)?;
    let path = d.join("aspects.json");
    let tmp = path.with_extension("json.part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Guarda el PNG (validado) y devuelve su SHA-1.
fn store_png(root: &Path, acc: &str, png: &[u8]) -> Result<String> {
    validate_skin(png)?;
    let sha = sha1_hex(png);
    let path = skin_path(root, acc, &sha);
    if !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, png)?;
    }
    Ok(sha)
}

/// Borra los PNG que ya no usa ningún aspecto.
fn gc_pngs(root: &Path, acc: &str, list: &[Aspect]) {
    let Ok(rd) = std::fs::read_dir(dir(root, acc).join("skins")) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let sha = name.trim_end_matches(".png");
        if !list.iter().any(|a| a.skin == sha) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn new_id() -> String {
    format!("{:016x}", rand::random::<u64>())
}

fn clean_name(name: &str) -> Result<String> {
    let n: String = name.trim().chars().take(40).collect();
    if n.is_empty() {
        bail!("El aspecto necesita un nombre");
    }
    Ok(n)
}

pub fn create(root: &Path, acc: &str, name: &str, png: &[u8], variant: &str, cape_id: Option<String>) -> Result<Aspect> {
    let a = Aspect {
        id: new_id(),
        name: clean_name(name)?,
        skin: store_png(root, acc, png)?,
        variant: normalize_variant(variant)?,
        cape_id,
        created_at: crate::mc::profiles::now_ms(),
    };
    let mut all = list(root, acc);
    all.push(a.clone());
    save(root, acc, &all)?;
    Ok(a)
}

/// Cambios de un aspecto. `cape_id`: `None` = no tocar, `Some(None)` = sin capa.
#[derive(Debug, Default)]
pub struct AspectPatch {
    pub name: Option<String>,
    pub variant: Option<String>,
    pub cape_id: Option<Option<String>>,
}

pub fn update(root: &Path, acc: &str, id: &str, patch: AspectPatch, png: Option<&[u8]>) -> Result<Aspect> {
    let mut all = list(root, acc);
    let skin = png.map(|b| store_png(root, acc, b)).transpose()?;
    let a = all.iter_mut().find(|a| a.id == id).ok_or_else(|| anyhow!("Ese aspecto ya no existe"))?;
    if let Some(n) = patch.name {
        a.name = clean_name(&n)?;
    }
    if let Some(v) = patch.variant {
        a.variant = normalize_variant(&v)?;
    }
    if let Some(c) = patch.cape_id {
        a.cape_id = c;
    }
    if let Some(s) = skin {
        a.skin = s;
    }
    let out = a.clone();
    save(root, acc, &all)?;
    gc_pngs(root, acc, &all);
    Ok(out)
}

pub fn duplicate(root: &Path, acc: &str, id: &str) -> Result<Aspect> {
    let mut all = list(root, acc);
    let src = all.iter().find(|a| a.id == id).cloned().ok_or_else(|| anyhow!("Ese aspecto ya no existe"))?;
    let copy = Aspect {
        id: new_id(),
        name: format!("{} (copia)", src.name).chars().take(40).collect(),
        created_at: crate::mc::profiles::now_ms(),
        ..src
    };
    all.push(copy.clone());
    save(root, acc, &all)?;
    Ok(copy)
}

pub fn delete(root: &Path, acc: &str, id: &str) -> Result<()> {
    let mut all = list(root, acc);
    all.retain(|a| a.id != id);
    save(root, acc, &all)?;
    gc_pngs(root, acc, &all);
    Ok(())
}

/// Huella de los píxeles de una skin. Mojang re-codifica el PNG que se sube (otros bytes, mismos
/// píxeles), así que la skin puesta se reconoce por píxeles y no por el SHA-1 del archivo.
/// Los píxeles transparentes cuentan todos iguales (el color de un píxel invisible no importa) y
/// de una skin vieja 64×32 se compara la mitad de arriba (Mojang la puede devolver en 64×64).
pub fn pixel_hash(png: &[u8]) -> Result<String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|_| anyhow!("El PNG está dañado"))?.to_rgba8();
    let (w, h) = (img.width(), img.height().min(32));
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            buf.extend_from_slice(if p[3] == 0 { &[0, 0, 0, 0] } else { &p });
        }
    }
    // La parte de abajo de las 64×64 (brazo y pierna izquierdos, capas) también cuenta, si está.
    if img.height() >= 64 {
        for y in 32..64 {
            for x in 0..w {
                let p = img.get_pixel(x, y).0;
                buf.extend_from_slice(if p[3] == 0 { &[0, 0, 0, 0] } else { &p });
            }
        }
    }
    Ok(sha1_hex(&buf))
}

fn aspect_pixels(root: &Path, acc: &str, a: &Aspect) -> Option<String> {
    let path = skin_path(root, acc, safe(&a.skin).ok()?);
    pixel_hash(&std::fs::read(path).ok()?).ok()
}

/// El aspecto que coincide con lo que está puesto (mismos píxeles, modelo y capa).
pub fn in_use<'a>(root: &Path, acc: &str, all: &'a [Aspect], remote: &RemoteState) -> Option<&'a Aspect> {
    all.iter().find(|a| {
        a.variant == remote.variant
            && a.cape_id == remote.cape_id
            && (a.skin == remote.skin_sha1 || aspect_pixels(root, acc, a).as_deref() == Some(remote.skin_pixels.as_str()))
    })
}

/// Si lo que está puesto no es ningún aspecto guardado, lo guarda como "Actual" ("Actual 2"…),
/// así nunca se pierde la skin puesta (aunque se haya cambiado desde otro launcher o la web).
pub fn import_unknown(root: &Path, acc: &str, remote: &RemoteState) -> Result<Option<Aspect>> {
    let all = list(root, acc);
    if in_use(root, acc, &all, remote).is_some() {
        return Ok(None);
    }
    let mut name = "Actual".to_string();
    let mut n = 2;
    while all.iter().any(|a| a.name == name) {
        name = format!("Actual {n}");
        n += 1;
    }
    create(root, acc, &name, &remote.skin_png, &remote.variant, remote.cape_id.clone()).map(Some)
}

/// Capas guardadas de la última consulta (para mostrarlas sin red).
pub fn cached_capes(root: &Path, acc: &str) -> Vec<Cape> {
    std::fs::read(dir(root, acc).join("capes").join("capes.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// API de Minecraft
// ---------------------------------------------------------------------------

async fn texture(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    // Las texturas se bajan solo del servidor de texturas de Mojang.
    let url = url.replacen("http://", "https://", 1);
    if !url.starts_with(TEXTURES) {
        bail!("Textura fuera de textures.minecraft.net");
    }
    Ok(client.get(&url).send().await?.error_for_status()?.bytes().await?.to_vec())
}

fn api_error(status: reqwest::StatusCode, body: &str) -> anyhow::Error {
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return anyhow!("Mojang limita los cambios seguidos: probá de nuevo en un minuto.");
    }
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return anyhow!("La sesión de Minecraft venció: volvé a abrir Tu personaje.");
    }
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["errorMessage"].as_str().map(String::from))
        .unwrap_or_default();
    anyhow!("Minecraft Services respondió {status}{}", if msg.is_empty() { String::new() } else { format!(": {msg}") })
}

/// Lo puesto ahora: la skin activa (bajada), su modelo, la capa activa y las capas de la cuenta.
/// Las capas se guardan en `capes/` para la preview.
pub async fn remote(client: &reqwest::Client, token: &str, root: &Path, acc: &str) -> Result<RemoteState> {
    let resp = client.get(API).bearer_auth(token).send().await.context("No hay conexión con Minecraft Services")?;
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(api_error(status, &body));
    }
    parse_profile(client, &serde_json::from_str(&body)?, root, acc).await
}

async fn parse_profile(client: &reqwest::Client, p: &Value, root: &Path, acc: &str) -> Result<RemoteState> {
    let skins = p["skins"].as_array().cloned().unwrap_or_default();
    let active = skins.iter().find(|s| s["state"] == "ACTIVE").or(skins.first()).ok_or_else(|| anyhow!("La cuenta no tiene skin"))?;
    let skin_png = texture(client, active["url"].as_str().unwrap_or_default()).await?;
    let mut capes = Vec::new();
    let mut cape_id = None;
    for c in p["capes"].as_array().into_iter().flatten() {
        let (Some(id), Some(url)) = (c["id"].as_str(), c["url"].as_str()) else { continue };
        let Ok(id) = safe(id) else { continue };
        if c["state"] == "ACTIVE" {
            cape_id = Some(id.to_string());
        }
        let path = cape_path(root, acc, id);
        if !path.exists() {
            if let Ok(bytes) = texture(client, url).await {
                let _ = std::fs::create_dir_all(path.parent().unwrap());
                let _ = std::fs::write(&path, bytes);
            }
        }
        capes.push(Cape { id: id.into(), alias: c["alias"].as_str().unwrap_or("Capa").into() });
    }
    // Lista de capas para cuando no hay red.
    let _ = std::fs::create_dir_all(dir(root, acc).join("capes"));
    let _ = std::fs::write(dir(root, acc).join("capes").join("capes.json"), serde_json::to_vec(&capes)?);
    Ok(RemoteState {
        skin_url: active["url"].as_str().unwrap_or_default().replacen("http://", "https://", 1),
        skin_sha1: sha1_hex(&skin_png),
        skin_pixels: pixel_hash(&skin_png).unwrap_or_default(),
        skin_png,
        variant: active["variant"].as_str().unwrap_or("CLASSIC").to_ascii_lowercase(),
        cape_id,
        capes,
    })
}

/// Pone el aspecto en Minecraft: sube la skin (si cambió) y activa o saca la capa.
/// Antes guarda lo que está puesto si no es un aspecto conocido.
pub async fn apply(client: &reqwest::Client, token: &str, root: &Path, acc: &str, aspect_id: &str) -> Result<RemoteState> {
    let before = remote(client, token, root, acc).await?;
    import_unknown(root, acc, &before)?;
    let a = list(root, acc).into_iter().find(|a| a.id == aspect_id).ok_or_else(|| anyhow!("Ese aspecto ya no existe"))?;

    let png = std::fs::read(skin_path(root, acc, safe(&a.skin)?)).context("Falta el PNG de la skin")?;
    let same_skin = a.skin == before.skin_sha1 || pixel_hash(&png).ok().as_deref() == Some(before.skin_pixels.as_str());
    if !same_skin || a.variant != before.variant {
        let form = reqwest::multipart::Form::new()
            .text("variant", a.variant.clone())
            .part("file", reqwest::multipart::Part::bytes(png).file_name("skin.png").mime_str("image/png")?);
        let resp = client.post(format!("{API}/skins")).bearer_auth(token).multipart(form).send().await.context("No hay conexión con Minecraft Services")?;
        if !resp.status().is_success() {
            let status = resp.status();
            return Err(api_error(status, &resp.text().await.unwrap_or_default()));
        }
    }

    if a.cape_id != before.cape_id {
        let req = match &a.cape_id {
            Some(c) => client.put(format!("{API}/capes/active")).json(&serde_json::json!({ "capeId": c })),
            None => client.delete(format!("{API}/capes/active")),
        };
        let resp = req.bearer_auth(token).send().await.context("No hay conexión con Minecraft Services")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let e = api_error(status, &resp.text().await.unwrap_or_default());
            bail!("La skin quedó puesta, pero la capa no se pudo cambiar: {e}");
        }
    }
    remote(client, token, root, acc).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_de_mojang_vence_y_es_por_cuenta() {
        let r = RemoteState { skin_url: "u".into(), skin_sha1: "s".into(), skin_pixels: "p".into(), skin_png: vec![], variant: "classic".into(), cape_id: None, capes: vec![] };
        let t0 = std::time::Instant::now();
        let mut c = RemoteCache::default();
        assert!(c.get("a", t0).is_none());
        c.put("a", r, t0);
        assert!(c.get("a", t0 + REMOTE_TTL / 2).is_some());
        assert!(c.get("b", t0).is_none(), "otra cuenta no ve la caché de esta");
        assert!(c.get("a", t0 + REMOTE_TTL).is_none(), "vencida");
        c.forget("a");
        assert!(c.get("a", t0).is_none());
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("quark-skins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(w: u32, h: u32, seed: u8) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, h);
        img.put_pixel(0, 0, image::Rgba([seed, 1, 2, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn remote_with(png: Vec<u8>, cape: Option<&str>) -> RemoteState {
        RemoteState { skin_url: String::new(), skin_pixels: pixel_hash(&png).unwrap(), skin_sha1: sha1_hex(&png), skin_png: png, variant: "classic".into(), cape_id: cape.map(Into::into), capes: vec![] }
    }

    #[test]
    fn valida_tamano_de_skin() {
        assert!(validate_skin(&png(64, 64, 1)).is_ok());
        assert!(validate_skin(&png(64, 32, 1)).is_ok());
        assert!(validate_skin(&png(128, 128, 1)).is_err());
        assert!(validate_skin(b"\xff\xd8\xff\xe0 no soy png").is_err());
        assert!(validate_skin(b"\x89PNG\r\n\x1a\nbasura").is_err());
        assert!(validate_skin(&vec![0u8; MAX_SKIN_BYTES + 1]).is_err());
    }

    #[test]
    fn import_unknown_no_repite() {
        let root = tmp("import");
        let r = remote_with(png(64, 64, 1), Some("cape-1"));
        assert_eq!(import_unknown(&root, "acc", &r).unwrap().unwrap().name, "Actual");
        assert!(import_unknown(&root, "acc", &r).unwrap().is_none());
        // Misma skin con otra capa: es otro aspecto.
        let r2 = remote_with(png(64, 64, 1), None);
        assert_eq!(import_unknown(&root, "acc", &r2).unwrap().unwrap().name, "Actual 2");
        assert_eq!(list(&root, "acc").len(), 2);
    }

    #[test]
    fn aspectos_comparten_png() {
        let root = tmp("png");
        let skin = png(64, 64, 7);
        let a = create(&root, "acc", "Uno", &skin, "classic", None).unwrap();
        let b = create(&root, "acc", "Dos", &skin, "slim", Some("c".into())).unwrap();
        assert_eq!(a.skin, b.skin);
        let skins = root.join("accounts").join("acc").join("skins");
        assert_eq!(std::fs::read_dir(&skins).unwrap().count(), 1);
        delete(&root, "acc", &a.id).unwrap();
        assert_eq!(std::fs::read_dir(&skins).unwrap().count(), 1);
        delete(&root, "acc", &b.id).unwrap();
        assert_eq!(std::fs::read_dir(&skins).unwrap().count(), 0);
    }

    /// Mojang re-codifica la skin que se sube: los bytes cambian, los píxeles no.
    fn reencode(png_bytes: &[u8]) -> Vec<u8> {
        let img = image::load_from_memory(png_bytes).unwrap();
        let mut out = std::io::Cursor::new(Vec::new());
        // Otro encoder (RGB+alpha con otra compresión): mismos píxeles, otros bytes.
        let enc = image::codecs::png::PngEncoder::new_with_quality(&mut out, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Paeth);
        img.write_with_encoder(enc).unwrap();
        out.into_inner()
    }

    #[test]
    fn reconoce_la_skin_aunque_mojang_la_recodifique() {
        let root = tmp("recode");
        let skin = png(64, 64, 9);
        let a = create(&root, "acc", "Mía", &skin, "classic", None).unwrap();
        let served = reencode(&skin);
        assert_ne!(sha1_hex(&served), a.skin);
        let r = remote_with(served, None);
        assert!(import_unknown(&root, "acc", &r).unwrap().is_none(), "no tiene que crear un 'Actual' duplicado");
        let all = list(&root, "acc");
        assert_eq!(in_use(&root, "acc", &all, &r).map(|x| x.id.as_str()), Some(a.id.as_str()));
    }

    #[test]
    fn transparentes_con_otro_color_son_iguales() {
        let mut a = image::RgbaImage::new(64, 64);
        let mut b = image::RgbaImage::new(64, 64);
        a.put_pixel(50, 5, image::Rgba([200, 10, 10, 0]));
        b.put_pixel(50, 5, image::Rgba([0, 0, 0, 0]));
        let enc = |img: &image::RgbaImage| {
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        assert_eq!(pixel_hash(&enc(&a)).unwrap(), pixel_hash(&enc(&b)).unwrap());
    }

    #[test]
    fn editar_y_duplicar() {
        let root = tmp("edit");
        let a = create(&root, "acc", "Base", &png(64, 64, 3), "classic", Some("c1".into())).unwrap();
        let d = duplicate(&root, "acc", &a.id).unwrap();
        assert_eq!(d.name, "Base (copia)");
        let patch = AspectPatch { name: Some("Nuevo".into()), variant: Some("SLIM".into()), cape_id: Some(None) };
        let u = update(&root, "acc", &a.id, patch, Some(&png(64, 64, 4))).unwrap();
        assert_eq!((u.name.as_str(), u.variant.as_str(), u.cape_id.as_deref()), ("Nuevo", "slim", None));
        assert_ne!(u.skin, d.skin);
        assert!(create(&root, "acc", "  ", &png(64, 64, 3), "classic", None).is_err());
        assert!(create(&root, "acc", "x", &png(64, 64, 3), "gordo", None).is_err());
    }
}
