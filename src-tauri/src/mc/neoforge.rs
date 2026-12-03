//! Cargador NeoForge (Minecraft 1.20.2 en adelante): qué versiones hay y dónde está su
//! instalador. La instalación en sí es la misma que la de Forge (`installer.rs`).

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;

use super::installer::{self, Installer};
use super::paths::Paths;

const MAVEN: &str = "https://maven.neoforged.net/releases";
const VERSIONS_API: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";

/// Todas las versiones publicadas de NeoForge (en orden de publicación).
pub async fn all_versions(client: &reqwest::Client) -> Result<Vec<String>> {
    let v: Value = client.get(VERSIONS_API).send().await?.error_for_status()?.json().await?;
    Ok(v["versions"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default())
}

/// Prefijo de las versiones de NeoForge para una de Minecraft:
/// `1.21.1` → `21.1.`, `1.21` → `21.0.`, `26.3` → `26.3.0.`, `26.1.2` → `26.1.2.`.
fn prefix_for(mc: &str) -> Option<String> {
    let parts: Vec<&str> = mc.split('.').collect();
    if parts.iter().any(|p| p.parse::<u32>().is_err()) {
        return None; // snapshots y versiones raras
    }
    match parts.as_slice() {
        ["1", minor, rest @ ..] => Some(format!("{minor}.{}.", rest.first().copied().unwrap_or("0"))),
        [year, drop] => Some(format!("{year}.{drop}.0.")),
        [year, drop, patch] => Some(format!("{year}.{drop}.{patch}.")),
        _ => None,
    }
}

/// La versión de Minecraft de una de NeoForge (al revés de `prefix_for`).
pub fn mc_of(neo: &str) -> Option<String> {
    let base = neo.split('-').next()?;
    let parts: Vec<&str> = base.split('.').collect();
    if parts.iter().any(|p| p.parse::<u32>().is_err()) {
        return None;
    }
    match parts.as_slice() {
        // 1.x: `21.1.77` → 1.21.1 (`21.0.x` → 1.21)
        [minor, patch, _] if minor.parse::<u32>().ok()? < 26 => {
            Some(if *patch == "0" { format!("1.{minor}") } else { format!("1.{minor}.{patch}") })
        }
        // Año: `26.3.0.119` → 26.3, `26.1.2.130` → 26.1.2
        [year, drop, patch, _] => Some(if *patch == "0" { format!("{year}.{drop}") } else { format!("{year}.{drop}.{patch}") }),
        _ => None,
    }
}

/// Versiones de Minecraft que tienen NeoForge.
pub fn mc_versions(all: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in all {
        if let Some(mc) = mc_of(v) {
            if !out.contains(&mc) {
                out.push(mc);
            }
        }
    }
    out
}

/// La versión más nueva para esa de Minecraft: estable si hay, si no la beta más nueva.
pub fn pick_latest(all: &[String], mc: &str) -> Option<String> {
    let prefix = prefix_for(mc)?;
    let matching: Vec<&String> = all.iter().filter(|v| v.starts_with(&prefix)).collect();
    matching
        .iter()
        .rev()
        .find(|v| !v.contains('-'))
        .or(matching.last())
        .map(|v| v.to_string())
}

pub async fn latest(client: &reqwest::Client, mc: &str) -> Result<String> {
    let all = all_versions(client).await.context("No se pudo leer la lista de versiones de NeoForge")?;
    pick_latest(&all, mc).ok_or_else(|| anyhow!("NeoForge no está disponible para Minecraft {mc}"))
}

pub fn version_id(neo: &str) -> String {
    format!("neoforge-{neo}")
}

fn installer_path(paths: &Paths, neo: &str) -> PathBuf {
    paths.root.join("cache").join("neoforge").join(format!("neoforge-{neo}-installer.jar"))
}

/// Baja (una vez) y lee el instalador.
pub async fn load(client: &reqwest::Client, paths: &Paths, neo: &str) -> Result<Installer> {
    let url = format!("{MAVEN}/net/neoforged/neoforge/{neo}/neoforge-{neo}-installer.jar");
    let path = installer_path(paths, neo);
    if !installer::fetch(client, &url, &path).await? {
        bail!("NeoForge no está disponible para Minecraft {}", mc_of(neo).unwrap_or_else(|| neo.to_string()));
    }
    installer::load(paths, path, "NeoForge", version_id(neo)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<String> {
        ["20.2.93", "21.0.167", "21.1.77", "21.1.268", "21.2.1-beta", "26.1.0.19-beta", "26.1.2.130", "26.3.0.118", "26.3.0.119", "0.25w14craftmine.5-beta"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn prefijos() {
        assert_eq!(prefix_for("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(prefix_for("1.21").as_deref(), Some("21.0."));
        assert_eq!(prefix_for("26.3").as_deref(), Some("26.3.0."));
        assert_eq!(prefix_for("26.1.2").as_deref(), Some("26.1.2."));
        assert_eq!(prefix_for("25w14a"), None);
    }

    #[test]
    fn elige_estable_y_si_no_beta() {
        assert_eq!(pick_latest(&all(), "1.21.1").as_deref(), Some("21.1.268"));
        assert_eq!(pick_latest(&all(), "1.21.2").as_deref(), Some("21.2.1-beta"));
        assert_eq!(pick_latest(&all(), "26.3").as_deref(), Some("26.3.0.119"));
        assert_eq!(pick_latest(&all(), "26.1").as_deref(), Some("26.1.0.19-beta"));
        assert_eq!(pick_latest(&all(), "1.20.1"), None);
    }

    #[test]
    fn versiones_de_mc() {
        assert_eq!(mc_versions(&all()), ["1.20.2", "1.21", "1.21.1", "1.21.2", "26.1", "26.1.2", "26.3"]);
    }
}
