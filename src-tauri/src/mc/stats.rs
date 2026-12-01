//! Estadísticas de un perfil para la biblioteca: lo que hay en la carpeta del juego
//! (mundos, mods, packs, capturas, espacio) y el registro de sesiones.
//!
//! Sesiones: `instances/<perfil>/sessions.json`, una entrada por partida (inicio y duración).
//! Se empezó a guardar en 2026-12; lo jugado antes solo cuenta en el total (`played_secs`).

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::paths::Paths;
use super::shots::safe;

const MAX_SESSIONS: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub start: u64,
    pub secs: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub worlds: u32,
    pub mods: u32,
    pub resource_packs: u32,
    pub shader_packs: u32,
    pub screenshots: u32,
    pub disk_bytes: u64,
    pub sessions: Vec<Session>,
}

fn sessions_file(paths: &Paths, profile: &str) -> std::path::PathBuf {
    paths.instance_dir(profile).join("sessions.json")
}

pub fn sessions(paths: &Paths, profile: &str) -> Vec<Session> {
    std::fs::read(sessions_file(paths, profile)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Se llama al cerrarse el juego. Las partidas de menos de 10 s (crasheos al abrir) no cuentan.
pub fn record(paths: &Paths, profile: &str, start: u64, secs: u64) {
    if secs < 10 {
        return;
    }
    let mut list = sessions(paths, profile);
    list.push(Session { start, secs });
    if list.len() > MAX_SESSIONS {
        list.drain(..list.len() - MAX_SESSIONS);
    }
    if let Ok(json) = serde_json::to_vec(&list) {
        let _ = std::fs::write(sessions_file(paths, profile), json);
    }
}

fn count(dir: &Path, ok: impl Fn(&std::fs::DirEntry) -> bool) -> u32 {
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| ok(e)).count() as u32).unwrap_or(0)
}

fn ext_is(e: &std::fs::DirEntry, exts: &[&str]) -> bool {
    let n = e.file_name().to_string_lossy().to_ascii_lowercase();
    exts.iter().any(|x| n.ends_with(x))
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0, // enlaces: no seguirlos
        })
        .sum()
}

pub fn get(paths: &Paths, profile: &str) -> Result<Stats> {
    safe(profile)?;
    let game = paths.game_dir(profile);
    Ok(Stats {
        worlds: count(&game.join("saves"), |e| e.path().join("level.dat").exists()),
        mods: count(&game.join("mods"), |e| ext_is(e, &[".jar"])),
        resource_packs: count(&game.join("resourcepacks"), |e| ext_is(e, &[".zip"]) || e.path().is_dir()),
        shader_packs: count(&game.join("shaderpacks"), |e| ext_is(e, &[".zip"]) || e.path().is_dir()),
        screenshots: count(&game.join("screenshots"), |e| ext_is(e, &[".png", ".jpg", ".jpeg"])),
        disk_bytes: dir_size(&game),
        sessions: sessions(paths, profile),
    })
}
