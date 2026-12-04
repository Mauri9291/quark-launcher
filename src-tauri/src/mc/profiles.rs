//! Perfiles (instancias): cada uno es una carpeta con `quark.json` y su carpeta de juego.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::paths::Paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    /// vanilla · fabric · quilt · forge · neoforge
    pub loader: String,
    /// Versión del cargador (Fabric/Quilt loader, Forge o NeoForge), si no es Vanilla.
    #[serde(default)]
    pub loader_version: Option<String>,
    /// Tono del acento del perfil (0–359).
    pub hue: u16,
    /// `mc:<textura>`, `custom:<n>` o nada (inicial del nombre). Ver `icons.rs`.
    #[serde(default)]
    pub icon: Option<String>,
    /// Modpack del que salió el perfil (para actualizarlo más adelante).
    #[serde(default)]
    pub pack: Option<PackRef>,
    /// Modpack creado pero sin terminar de bajar sus archivos (se cerró Quark o falló el borrado).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pack_pending: bool,
    pub ram_mb: u32,
    /// Usa la memoria de los ajustes generales (en vez de `ram_mb`). Perfiles de antes: no.
    #[serde(default)]
    pub mem_global: bool,
    /// Usa el Java de los ajustes generales (distribución, perfil de arranque y argumentos;
    /// la versión es siempre la que pide Minecraft). Perfiles de antes: no.
    #[serde(default)]
    pub java_global: bool,
    /// Perfil de arranque de Java: basic · balanced · optimized (ver `launch::JAVA_PRESETS`).
    #[serde(default = "default_preset")]
    pub java_preset: String,
    /// Argumentos de Java propios, en una línea (van después de los del perfil de arranque).
    #[serde(default)]
    pub java_args: String,
    /// De dónde sale Java: mojang (por defecto) · temurin · zulu · graalvm · path (ver `jdks::SOURCES`).
    #[serde(default = "default_source")]
    pub java_source: String,
    /// Versión grande elegida (8, 17, 21…). Nada = la que pide la versión de Minecraft.
    #[serde(default)]
    pub java_major: Option<u32>,
    /// java.exe propio (con `java_source = "path"`).
    #[serde(default)]
    pub java_path: Option<String>,
    pub created_at: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
    #[serde(default)]
    pub played_secs: u64,
    /// Fijado arriba en la barra lateral.
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackRef {
    /// modrinth · curseforge · file
    pub source: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    /// Versión del pack como la muestra su autor (p. ej. "7.2.0").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_number: Option<String>,
}

fn default_preset() -> String {
    "balanced".into()
}

fn default_source() -> String {
    "mojang".into()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Tono para un perfil nuevo: el más lejos posible de los que ya hay (así dos perfiles
/// iguales, p. ej. dos Vanilla de la misma versión, no quedan del mismo color). Entre los
/// candidatos casi igual de buenos elige al azar, para que no siga siempre el mismo orden.
pub fn pick_hue(used: &[u16]) -> u16 {
    use rand::seq::IndexedRandom;
    if used.is_empty() {
        return rand::random_range(0..360);
    }
    let dist = |a: u16, b: u16| {
        let d = (a as i32 - b as i32).rem_euclid(360);
        d.min(360 - d)
    };
    let scored: Vec<(u16, i32)> = (0..360).step_by(5).map(|h| (h, used.iter().map(|&u| dist(h, u)).min().unwrap())).collect();
    let best = scored.iter().map(|s| s.1).max().unwrap();
    let good: Vec<u16> = scored.iter().filter(|s| s.1 >= best - 4).map(|s| s.0).collect();
    *good.choose(&mut rand::rng()).unwrap()
}

/// Mismo criterio que MC Manager: el tono sale de un hash del nombre (ya no se usa al crear).
#[allow(dead_code)]
pub fn hue_for(name: &str) -> u16 {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    (h % 360) as u16
}

fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').chars().take(40).collect::<String>();
    if s.is_empty() { "perfil".into() } else { s }
}

pub fn list(paths: &Paths) -> Vec<Profile> {
    let mut out = Vec::new();
    let Ok(dir) = std::fs::read_dir(paths.instances()) else { return out };
    for e in dir.flatten() {
        let file = e.path().join("quark.json");
        if let Ok(bytes) = std::fs::read(&file) {
            if let Ok(p) = serde_json::from_slice::<Profile>(&bytes) {
                out.push(p);
            }
        }
    }
    // Lo último jugado primero; los nunca jugados, por fecha de creación.
    out.sort_by(|a, b| {
        b.last_played.unwrap_or(0).cmp(&a.last_played.unwrap_or(0)).then(b.created_at.cmp(&a.created_at))
    });
    out
}

pub fn get(paths: &Paths, id: &str) -> Result<Profile> {
    let bytes = std::fs::read(paths.profile_file(id)).with_context(|| format!("No existe el perfil «{id}»"))?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn save(paths: &Paths, p: &Profile) -> Result<()> {
    std::fs::create_dir_all(paths.game_dir(&p.id))?;
    let tmp = paths.profile_file(&p.id).with_extension("json.part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(p)?)?;
    std::fs::rename(&tmp, paths.profile_file(&p.id))?;
    Ok(())
}

pub fn create(paths: &Paths, name: &str, mc_version: &str, loader: &str, loader_version: Option<String>) -> Result<Profile> {
    let name = name.trim();
    if name.is_empty() {
        bail!("El perfil necesita un nombre");
    }
    let base = slug(name);
    let mut id = base.clone();
    let mut n = 2;
    while paths.instance_dir(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let others = list(paths);
    // Pesan más los últimos perfiles: con muchos, el color nuevo se aleja sobre todo de esos.
    let used: Vec<u16> = others.iter().take(8).map(|p| p.hue).collect();
    let icons: Vec<String> = others.iter().filter_map(|p| p.icon.clone()).collect();
    let p = Profile {
        id,
        name: name.into(),
        mc_version: mc_version.into(),
        loader: loader.into(),
        loader_version,
        hue: pick_hue(&used),
        icon: Some(super::icons::random_mc(paths, &icons)),
        pack: None,
        pack_pending: false,
        ram_mb: 4096,
        mem_global: true,
        java_global: true,
        java_preset: default_preset(),
        java_args: String::new(),
        java_source: default_source(),
        java_major: None,
        java_path: None,
        created_at: now_ms(),
        last_played: None,
        pinned: false,
        played_secs: 0,
        installed: false,
    };
    save(paths, &p)?;
    Ok(p)
}

/// Un modpack (o un perfil importado) a medio instalar no se juega ni se "repara" instalando
/// solo Minecraft: quedaría sin sus mods.
pub fn ensure_ready(p: &Profile) -> Result<()> {
    if p.pack_pending {
        bail!("«{}» no terminó de instalarse. Borralo y volvé a crearlo desde Nuevo perfil.", p.name);
    }
    Ok(())
}

/// Borra el perfil entero, con sus mundos. La UI pide confirmación antes.
pub fn delete(paths: &Paths, id: &str) -> Result<()> {
    let dir = paths.instance_dir(id);
    // Nunca salir de instances/ (por si el id viniera raro).
    if id.is_empty() || id.contains(['/', '\\', '.']) || !dir.starts_with(paths.instances()) {
        bail!("Id de perfil inválido");
    }
    // Ya no está (lo borró otro proceso): para la UI es lo mismo que haberlo borrado.
    if !dir.exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(&dir).with_context(|| format!("No se pudo borrar {}", dir.display()))?;
    Ok(())
}

/// Completa el número de versión de los perfiles de modpack de antes (que no lo guardaban).
/// Sin red o si falla, queda para la próxima. Devuelve cuántos completó.
pub async fn backfill_pack_numbers(http: &reqwest::Client, paths: &Paths) -> usize {
    let mut done = 0;
    for mut p in list(paths) {
        let Some(pack) = p.pack.as_ref().filter(|r| r.version_number.is_none()) else { continue };
        let (Some(project), Some(version)) = (pack.project_id.clone(), pack.version_id.clone()) else { continue };
        let got = match pack.source.as_str() {
            "modrinth" => super::modrinth::version_number_of(http, &version).await,
            "curseforge" => super::curseforge::file_label(&project, &version).await,
            _ => continue,
        };
        if let (Ok(n), Some(r)) = (got, p.pack.as_mut()) {
            if !n.is_empty() {
                r.version_number = Some(n);
                if save(paths, &p).is_ok() {
                    done += 1;
                }
            }
        }
    }
    done
}

#[cfg(test)]
mod tests {
    #[test]
    fn packref_viejo_sin_numero() {
        let r: super::PackRef = serde_json::from_str(r#"{"source":"modrinth","projectId":"p","versionId":"v"}"#).unwrap();
        assert_eq!(r.version_number, None);
        let r2 = super::PackRef { version_number: Some("7.2.0".into()), ..r };
        let back: super::PackRef = serde_json::from_str(&serde_json::to_string(&r2).unwrap()).unwrap();
        assert_eq!(back.version_number.as_deref(), Some("7.2.0"));
    }

    use super::*;

    #[test]
    fn perfil_comun_esta_listo() {
        let p = Profile {
            id: "x".into(), name: "x".into(), mc_version: "1.21.10".into(), loader: "vanilla".into(), loader_version: None,
            hue: 0, icon: None, pack: None, pack_pending: false, ram_mb: 4096, mem_global: false, java_global: false, java_preset: "balanced".into(), java_args: String::new(), java_source: "mojang".into(), java_major: None, java_path: None, created_at: 0, last_played: None, played_secs: 0, pinned: false, installed: true,
        };
        assert!(ensure_ready(&p).is_ok());
    }
}
