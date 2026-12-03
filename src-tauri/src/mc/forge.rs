//! Cargador Forge (Minecraft 1.7.10 en adelante): qué versiones hay y dónde está su instalador.
//! La instalación es la misma que la de NeoForge (`installer.rs`); de 1.7.10 a 1.12.1 el
//! instalador usa el formato viejo, que `installer.rs` convierte.

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

use super::installer::{self, Installer};
use super::paths::Paths;

const MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";

/// `1.7.10` → (1, 7, 10), `26.3` → (26, 3, 0). Snapshots y versiones raras: `None`.
fn mc_key(mc: &str) -> Option<(u32, u32, u32)> {
    let mut p = mc.split('.').map(|x| x.parse::<u32>().ok());
    let a = p.next()??;
    let b = p.next().flatten().unwrap_or(0);
    let c = p.next().flatten().unwrap_or(0);
    if p.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

/// Desde 1.7.10: antes no hay instalador que sirva para un launcher.
fn supported(mc: &str) -> bool {
    mc_key(mc).is_some_and(|k| k >= (1, 7, 10))
}

/// Versiones recomendadas y últimas de cada versión de Minecraft (`1.20.1-recommended` → `47.4.28`).
pub async fn promotions(client: &reqwest::Client) -> Result<Value> {
    let v: Value = client
        .get(PROMOS)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .context("No se pudo leer la lista de versiones de Forge")?
        .json()
        .await
        .context("No se pudo leer la lista de versiones de Forge")?;
    Ok(v["promos"].clone())
}

/// Versiones de Minecraft que tienen Forge, de la más nueva a la más vieja.
pub fn mc_versions(promos: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in promos.as_object().into_iter().flat_map(|m| m.keys()) {
        let Some(mc) = k.strip_suffix("-latest").or_else(|| k.strip_suffix("-recommended")) else { continue };
        if supported(mc) && !out.iter().any(|x| x == mc) {
            out.push(mc.to_string());
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(mc_key(v)));
    out
}

/// La recomendada para esa versión de Minecraft; si no hay, la última.
pub fn pick(promos: &Value, mc: &str) -> Option<String> {
    if !supported(mc) {
        return None;
    }
    promos[format!("{mc}-recommended")]
        .as_str()
        .or(promos[format!("{mc}-latest")].as_str())
        .map(String::from)
}

pub async fn latest(client: &reqwest::Client, mc: &str) -> Result<String> {
    let promos = promotions(client).await?;
    pick(&promos, mc).ok_or_else(|| anyhow!("Forge no está disponible para Minecraft {mc}"))
}

/// Versión de Forge sola (`47.4.28`), aunque venga con la de Minecraft adelante
/// (`1.20.1-47.4.28`, como la escriben algunos modpacks).
pub fn normalize(mc: &str, forge: &str) -> String {
    let v = forge.strip_prefix(&format!("{mc}-")).unwrap_or(forge);
    v.strip_suffix(&format!("-{mc}")).unwrap_or(v).to_string()
}

pub fn version_id(mc: &str, forge: &str) -> String {
    format!("forge-{mc}-{forge}")
}

/// Nombres posibles en el Maven: casi siempre `1.20.1-47.4.28`, pero algunas de 1.7.10 a 1.10
/// llevan la de Minecraft repetida al final (`1.7.10-10.13.4.1614-1.7.10`, `1.10-…-1.10.0`).
fn maven_names(mc: &str, forge: &str) -> Vec<String> {
    vec![format!("{mc}-{forge}"), format!("{mc}-{forge}-{mc}"), format!("{mc}-{forge}-{mc}.0")]
}

/// Baja (una vez) y lee el instalador.
pub async fn load(client: &reqwest::Client, paths: &Paths, mc: &str, forge: &str) -> Result<Installer> {
    let dir = paths.root.join("cache").join("forge");
    for full in maven_names(mc, forge) {
        let path: PathBuf = dir.join(format!("forge-{full}-installer.jar"));
        let url = format!("{MAVEN}/{full}/forge-{full}-installer.jar");
        if installer::fetch(client, &url, &path).await? {
            return installer::load(paths, path, "Forge", version_id(mc, forge)).await;
        }
    }
    Err(anyhow!("Forge no está disponible para Minecraft {mc}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn promos() -> Value {
        serde_json::json!({
            "1.5.2-latest": "7.8.1.738",
            "1.7.10-latest": "10.13.4.1614", "1.7.10-recommended": "10.13.4.1614",
            "1.12.2-latest": "14.23.5.2864", "1.12.2-recommended": "14.23.5.2859",
            "1.21.11-latest": "61.0.2",
            "26.3-latest": "66.1.9"
        })
    }

    #[test]
    fn versiones_de_mc() {
        assert_eq!(mc_versions(&promos()), ["26.3", "1.21.11", "1.12.2", "1.7.10"]);
    }

    #[test]
    fn recomendada_y_si_no_ultima() {
        assert_eq!(pick(&promos(), "1.12.2").as_deref(), Some("14.23.5.2859"));
        assert_eq!(pick(&promos(), "1.21.11").as_deref(), Some("61.0.2"));
        assert_eq!(pick(&promos(), "1.5.2"), None);
        assert_eq!(pick(&promos(), "1.20.1"), None);
    }

    #[test]
    fn normaliza_la_version() {
        assert_eq!(normalize("1.20.1", "47.3.0"), "47.3.0");
        assert_eq!(normalize("1.20.1", "1.20.1-47.3.0"), "47.3.0");
        assert_eq!(normalize("1.7.10", "1.7.10-10.13.4.1614-1.7.10"), "10.13.4.1614");
    }
}
