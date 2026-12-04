//! Mundos de un perfil (`<juego>/saves/<carpeta>/level.dat`) y entrada directa con Quick Play.
//!
//! `level.dat` es NBT comprimido con gzip. Acá hay un lector NBT mínimo (sin crates) que arma el
//! árbol entero y se lee lo que hace falta de `Data`: nombre, último jugado, modo, hardcore y
//! versión. Quick Play (`--quickPlaySingleplayer <carpeta>`) existe desde Minecraft 1.20: se
//! sabe si una versión lo trae buscando ese argumento en su JSON.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::Value;

use super::paths::Paths;
use super::shots::safe;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// Carpeta dentro de `saves/` (es lo que recibe Quick Play).
    pub folder: String,
    pub name: String,
    /// Milisegundos desde 1970 (de `level.dat`; si falta, la fecha del archivo).
    pub last_played: u64,
    /// survival · creative · adventure · spectator
    pub mode: String,
    pub hardcore: bool,
    pub version: Option<String>,
    pub icon: bool,
    /// Tiempo jugado en segundos (de las estadísticas del mundo, `stats/<uuid>.json`).
    pub play_secs: u64,
    /// Fijado en Quark (va arriba de todo en Mundos).
    pub pinned: bool,
}

fn saves(paths: &Paths, profile: &str) -> PathBuf {
    paths.game_dir(profile).join("saves")
}

/// Mundos del perfil, el último jugado primero. Una carpeta sin `level.dat` no es un mundo;
/// un `level.dat` que no se puede leer igual aparece (con el nombre de la carpeta).
pub fn list(paths: &Paths, profile: &str) -> Result<Vec<World>> {
    safe(profile)?;
    let Ok(rd) = std::fs::read_dir(saves(paths, profile)) else { return Ok(Vec::new()) };
    let mut out: Vec<World> = rd
        .flatten()
        .filter(|e| e.path().join("level.dat").is_file())
        .filter_map(|e| {
            let folder = e.file_name().to_string_lossy().into_owned();
            safe(&folder).ok()?;
            Some(read_world(&e.path(), folder))
        })
        .collect();
    let pins = pins(paths, profile);
    for w in &mut out {
        w.pinned = pins.contains(&w.folder);
    }
    out.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// Fijados del perfil (`instances/<id>/worlds.json`), por carpeta.
fn pins_file(paths: &Paths, profile: &str) -> PathBuf {
    paths.instance_dir(profile).join("worlds.json")
}

fn pins(paths: &Paths, profile: &str) -> Vec<String> {
    std::fs::read(pins_file(paths, profile))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["pinned"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
        .unwrap_or_default()
}

/// Fija o desfija un mundo. Los fijados de mundos que ya no están se limpian solos.
pub fn set_pinned(paths: &Paths, profile: &str, folder: &str, pinned: bool) -> Result<()> {
    safe(profile)?;
    safe(folder)?;
    let mut list: Vec<String> = pins(paths, profile).into_iter().filter(|f| f != folder && exists(paths, profile, f)).collect();
    if pinned {
        if !exists(paths, profile, folder) {
            bail!("Ese mundo ya no existe");
        }
        list.push(folder.to_string());
    }
    std::fs::create_dir_all(paths.instance_dir(profile))?;
    std::fs::write(pins_file(paths, profile), serde_json::to_vec_pretty(&serde_json::json!({ "pinned": list }))?)?;
    Ok(())
}

/// Segundos jugados en un mundo: suma de los jugadores de `stats/`. El nombre de la estadística
/// cambió con los años (play_time desde 1.17, play_one_minute antes, stat.playOneMinute antes de
/// 1.13); las tres cuentan ticks (20 por segundo).
fn play_secs(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir.join("stats")) else { return 0 };
    let ticks: u64 = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|e| std::fs::read(e.path()).ok())
        .filter_map(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| {
            let c = &v["stats"]["minecraft:custom"];
            c["minecraft:play_time"].as_u64().or_else(|| c["minecraft:play_one_minute"].as_u64()).or_else(|| v["stat.playOneMinute"].as_u64()).unwrap_or(0)
        })
        .sum();
    ticks / 20
}

/// Nombre visible de un mundo (`LevelName`), o la carpeta si no se puede leer.
pub fn display_name(dir: &Path, folder: &str) -> String {
    read_world(dir, folder.to_string()).name
}

fn read_world(dir: &Path, folder: String) -> World {
    let level = dir.join("level.dat");
    let mtime = std::fs::metadata(&level)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let data = std::fs::read(&level).ok().and_then(|b| parse_level(&b).ok());
    let get = |k: &str| data.as_ref().and_then(|d| d.get(k));
    let name = get("LevelName").and_then(Tag::as_str).filter(|s| !s.trim().is_empty()).map(String::from).unwrap_or_else(|| folder.clone());
    let last_played = get("LastPlayed").and_then(Tag::as_i64).filter(|v| *v > 0).map(|v| v as u64).unwrap_or(mtime);
    let mode = match get("GameType").and_then(Tag::as_i64).unwrap_or(0) {
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    };
    let hardcore = get("hardcore").and_then(Tag::as_i64).unwrap_or(0) != 0;
    let version = match get("Version") {
        Some(Tag::Compound(v)) => v.get("Name").and_then(Tag::as_str).map(String::from),
        _ => None,
    };
    World { icon: dir.join("icon.png").is_file(), folder, name, last_played, mode: mode.into(), hardcore, version, play_secs: play_secs(dir), pinned: false }
}

/// Ícono del mundo (`icon.png`, 64×64 que guarda el juego).
pub fn icon(paths: &Paths, profile: &str, folder: &str) -> Result<Vec<u8>> {
    safe(profile)?;
    safe(folder)?;
    Ok(std::fs::read(saves(paths, profile).join(folder).join("icon.png"))?)
}

/// Carpeta de un mundo que existe (para lanzar con Quick Play).
pub fn exists(paths: &Paths, profile: &str, folder: &str) -> bool {
    safe(profile).is_ok() && safe(folder).is_ok() && saves(paths, profile).join(folder).join("level.dat").is_file()
}

pub fn saves_dir(paths: &Paths, profile: &str) -> Result<PathBuf> {
    safe(profile)?;
    Ok(saves(paths, profile))
}

/// ¿La versión trae Quick Play para un jugador? (Minecraft 1.20 en adelante.)
pub fn quick_play_supported(version: &Value) -> bool {
    version["arguments"]["game"].as_array().is_some_and(|a| a.iter().any(|x| x.to_string().contains("--quickPlaySingleplayer")))
}

/// Lo mismo, leyendo el JSON de Vanilla ya bajado. `None` si todavía no está (perfil sin instalar).
pub fn quick_play_on_disk(paths: &Paths, mc_version: &str) -> Option<bool> {
    let bytes = std::fs::read(paths.version_json(mc_version)).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    Some(quick_play_supported(&v))
}

// ---------------------------------------------------------------------------
// NBT mínimo
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Tag {
    Int(i64),
    Str(String),
    Compound(HashMap<String, Tag>),
    /// Listas, arrays y números con coma: no se usan, se saltean.
    Other,
}

impl Tag {
    fn as_str(&self) -> Option<&str> {
        if let Tag::Str(s) = self { Some(s) } else { None }
    }
    fn as_i64(&self) -> Option<i64> {
        if let Tag::Int(v) = self { Some(*v) } else { None }
    }
}

/// Tope de lo descomprimido (un `level.dat` normal tiene unos KB) y de anidamiento.
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DEPTH: u32 = 256;

/// `level.dat` (gzip o sin comprimir) → el compound `Data`.
pub fn parse_level(bytes: &[u8]) -> Result<HashMap<String, Tag>> {
    let raw = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(bytes).take(MAX_BYTES).read_to_end(&mut out)?;
        out
    } else {
        bytes.to_vec()
    };
    let mut r = Reader { b: &raw, i: 0 };
    if r.u8()? != 10 {
        bail!("level.dat no empieza con un compound");
    }
    r.string()?;
    let Tag::Compound(root) = r.payload(10, 0)? else { bail!("level.dat dañado") };
    match root.get("Data") {
        Some(Tag::Compound(d)) => Ok(d.clone()),
        _ => bail!("level.dat sin Data"),
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.i.checked_add(n).filter(|e| *e <= self.b.len());
        let Some(end) = end else { bail!("level.dat cortado") };
        let s = &self.b[self.i..end];
        self.i = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into()?))
    }
    fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into()?))
    }
    fn len(&mut self) -> Result<usize> {
        let n = self.i32()?;
        if n < 0 {
            bail!("level.dat con un largo negativo");
        }
        Ok(n as usize)
    }
    /// Strings de NBT: largo u16 + "UTF-8 modificado" (para lo que se lee acá, igual a UTF-8).
    fn string(&mut self) -> Result<String> {
        let n = self.i16()? as u16 as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn payload(&mut self, tag: u8, depth: u32) -> Result<Tag> {
        if depth > MAX_DEPTH {
            bail!("level.dat demasiado anidado");
        }
        Ok(match tag {
            1 => Tag::Int(self.u8()? as i8 as i64),
            2 => Tag::Int(self.i16()? as i64),
            3 => Tag::Int(self.i32()? as i64),
            4 => Tag::Int(self.i64()?),
            5 => {
                self.take(4)?;
                Tag::Other
            }
            6 => {
                self.take(8)?;
                Tag::Other
            }
            7 => {
                let n = self.len()?;
                self.take(n)?;
                Tag::Other
            }
            8 => Tag::Str(self.string()?),
            9 => {
                let inner = self.u8()?;
                let n = self.len()?;
                for _ in 0..n {
                    if inner == 0 {
                        break;
                    }
                    self.payload(inner, depth + 1)?;
                }
                Tag::Other
            }
            10 => {
                let mut m = HashMap::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let name = self.string()?;
                    let v = self.payload(t, depth + 1)?;
                    m.insert(name, v);
                }
                Tag::Compound(m)
            }
            11 => {
                let n = self.len()?;
                self.take(n.checked_mul(4).ok_or_else(|| anyhow::anyhow!("level.dat dañado"))?)?;
                Tag::Other
            }
            12 => {
                let n = self.len()?;
                self.take(n.checked_mul(8).ok_or_else(|| anyhow::anyhow!("level.dat dañado"))?)?;
                Tag::Other
            }
            other => bail!("level.dat con un tipo NBT desconocido ({other})"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Arma un level.dat chico: root { Data { LevelName, LastPlayed, GameType, hardcore,
    /// Version { Name }, una lista de compounds y un array, para probar que se saltean } }.
    fn level(name: &str, gz: bool) -> Vec<u8> {
        fn s(out: &mut Vec<u8>, v: &str) {
            out.extend((v.len() as u16).to_be_bytes());
            out.extend(v.as_bytes());
        }
        let mut d = Vec::new();
        d.push(10);
        s(&mut d, "");
        d.push(10);
        s(&mut d, "Data");
        d.push(8);
        s(&mut d, "LevelName");
        s(&mut d, name);
        d.push(4);
        s(&mut d, "LastPlayed");
        d.extend(1_764_000_000_000i64.to_be_bytes());
        d.push(3);
        s(&mut d, "GameType");
        d.extend(1i32.to_be_bytes());
        d.push(1);
        s(&mut d, "hardcore");
        d.push(1);
        d.push(9); // lista de 2 compounds vacíos
        s(&mut d, "Lista");
        d.push(10);
        d.extend(2i32.to_be_bytes());
        d.push(0);
        d.push(0);
        d.push(12); // long array de 3
        s(&mut d, "Arr");
        d.extend(3i32.to_be_bytes());
        d.extend([0u8; 24]);
        d.push(6);
        s(&mut d, "Coma");
        d.extend(1.5f64.to_be_bytes());
        d.push(10);
        s(&mut d, "Version");
        d.push(8);
        s(&mut d, "Name");
        s(&mut d, "26.3");
        d.push(0); // fin Version
        d.push(0); // fin Data
        d.push(0); // fin root
        if !gz {
            return d;
        }
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(&d).unwrap();
        e.finish().unwrap()
    }

    #[test]
    fn lee_level_dat_gzip_y_plano() {
        for gz in [true, false] {
            let d = parse_level(&level("Mi mundo ñ", gz)).unwrap();
            assert_eq!(d.get("LevelName").and_then(Tag::as_str), Some("Mi mundo ñ"));
            assert_eq!(d.get("LastPlayed").and_then(Tag::as_i64), Some(1_764_000_000_000));
            assert_eq!(d.get("GameType").and_then(Tag::as_i64), Some(1));
            assert_eq!(d.get("hardcore").and_then(Tag::as_i64), Some(1));
        }
    }

    #[test]
    fn level_dat_cortado_o_basura_no_explota() {
        let full = level("x", false);
        for cut in [1, 5, full.len() / 2, full.len() - 1] {
            assert!(parse_level(&full[..cut]).is_err(), "aceptó {cut} bytes");
        }
        assert!(parse_level(&[0x1f, 0x8b, 1, 2, 3]).is_err());
        // Largo negativo de un array
        let mut bad = vec![10, 0, 0, 7, 0, 1, b'a'];
        bad.extend((-5i32).to_be_bytes());
        assert!(parse_level(&bad).is_err());
    }

    #[test]
    fn lista_mundos_del_perfil() {
        let root = std::env::temp_dir().join(format!("quark-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::new(root.clone());
        let saves = paths.game_dir("p").join("saves");
        for (folder, name) in [("Viejo", "Mundo viejo"), ("Nuevo", "Mundo nuevo")] {
            std::fs::create_dir_all(saves.join(folder)).unwrap();
            std::fs::write(saves.join(folder).join("level.dat"), level(name, true)).unwrap();
        }
        std::fs::write(saves.join("Nuevo").join("icon.png"), b"png").unwrap();
        // Dos jugadores en "Nuevo" (formato nuevo y uno viejo de antes de 1.13).
        std::fs::create_dir_all(saves.join("Nuevo").join("stats")).unwrap();
        std::fs::write(saves.join("Nuevo").join("stats").join("a.json"), r#"{"stats":{"minecraft:custom":{"minecraft:play_time":72000}}}"#).unwrap();
        std::fs::write(saves.join("Nuevo").join("stats").join("b.json"), r#"{"stat.playOneMinute":1200}"#).unwrap();
        // Dañado: aparece igual, con el nombre de la carpeta
        std::fs::create_dir_all(saves.join("Roto")).unwrap();
        std::fs::write(saves.join("Roto").join("level.dat"), b"basura").unwrap();
        // Sin level.dat: no es un mundo
        std::fs::create_dir_all(saves.join("Vacio")).unwrap();

        let w = list(&paths, "p").unwrap();
        let folders: Vec<&str> = w.iter().map(|w| w.folder.as_str()).collect();
        assert_eq!(w.len(), 3, "{folders:?}");
        assert!(!folders.contains(&"Vacio"));
        let nuevo = w.iter().find(|w| w.folder == "Nuevo").unwrap();
        assert_eq!((nuevo.name.as_str(), nuevo.mode.as_str(), nuevo.hardcore, nuevo.icon), ("Mundo nuevo", "creative", true, true));
        assert_eq!(nuevo.version.as_deref(), Some("26.3"));
        assert_eq!(nuevo.play_secs, 3600 + 60);
        set_pinned(&paths, "p", "Viejo", true).unwrap();
        assert!(set_pinned(&paths, "p", "Vacio", true).is_err());
        let w = list(&paths, "p").unwrap();
        assert!(w.iter().find(|w| w.folder == "Viejo").unwrap().pinned);
        set_pinned(&paths, "p", "Viejo", false).unwrap();
        assert!(!list(&paths, "p").unwrap().iter().any(|w| w.pinned));
        assert_eq!(w.iter().find(|w| w.folder == "Roto").unwrap().name, "Roto");
        assert!(exists(&paths, "p", "Nuevo"));
        assert!(!exists(&paths, "p", "Vacio"));
        assert!(!exists(&paths, "p", "../p"));
        assert!(icon(&paths, "p", "..").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quick_play_segun_el_json() {
        let nuevo = serde_json::json!({"arguments": {"game": ["--username", {"rules": [{"action": "allow", "features": {"is_quick_play_singleplayer": true}}], "value": ["--quickPlaySingleplayer", "${quickPlaySingleplayer}"]}]}});
        let viejo = serde_json::json!({"minecraftArguments": "--username ${auth_player_name}"});
        assert!(quick_play_supported(&nuevo));
        assert!(!quick_play_supported(&viejo));
    }
}
