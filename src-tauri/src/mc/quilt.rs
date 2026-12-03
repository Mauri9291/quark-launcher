//! Cargador Quilt. Igual que Fabric: un JSON de versión que hereda de Vanilla (Quilt es un fork de
//! Fabric y carga también mods de Fabric).

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

use super::download;
use super::paths::Paths;

const META: &str = "https://meta.quiltmc.org/v3/versions";

/// `0.30.2` → [0, 30, 2]; las beta (`0.31.0-beta.6`) no cuentan como estables.
fn stable_key(v: &str) -> Option<Vec<u32>> {
    if v.contains('-') {
        return None;
    }
    v.split('.').map(|x| x.parse().ok()).collect()
}

/// La versión estable más nueva de la lista de la API (que no viene ordenada); si no hay
/// estables, la primera.
pub fn pick_latest(list: &Value) -> Option<String> {
    let all: Vec<&str> = list.as_array()?.iter().filter_map(|e| e["loader"]["version"].as_str()).collect();
    all.iter()
        .filter_map(|v| stable_key(v).map(|k| (k, *v)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, v)| v.to_string())
        .or_else(|| all.first().map(|v| v.to_string()))
}

pub async fn latest_loader(client: &reqwest::Client, mc: &str) -> Result<String> {
    let list: Value = client.get(format!("{META}/loader/{mc}")).send().await?.error_for_status()?.json().await?;
    pick_latest(&list).ok_or_else(|| anyhow!("Quilt todavía no soporta Minecraft {mc}"))
}

/// Versiones de Minecraft que tiene Quilt.
pub async fn mc_versions(client: &reqwest::Client) -> Result<Vec<String>> {
    let list: Value = async { client.get(format!("{META}/game")).send().await?.error_for_status()?.json().await }
        .await
        .context("No se pudo leer la lista de versiones de Quilt")?;
    Ok(list.as_array().into_iter().flatten().filter_map(|e| e["version"].as_str().map(String::from)).collect())
}

pub fn version_id(mc: &str, loader: &str) -> String {
    format!("quilt-loader-{loader}-{mc}")
}

/// JSON del perfil de Quilt (queda guardado: no cambia nunca para un par mc+loader).
pub async fn profile_json(client: &reqwest::Client, paths: &Paths, mc: &str, loader: &str) -> Result<Value> {
    let id = version_id(mc, loader);
    download::json_cached(client, &format!("{META}/loader/{mc}/{loader}/profile/json"), &paths.version_json(&id), None).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elige_la_estable_mas_nueva() {
        let list = serde_json::json!([
            {"loader": {"version": "0.31.0-beta.6"}},
            {"loader": {"version": "0.9.2"}},
            {"loader": {"version": "0.30.2"}},
            {"loader": {"version": "0.24.0"}}
        ]);
        assert_eq!(pick_latest(&list).as_deref(), Some("0.30.2"));
        let betas = serde_json::json!([{"loader": {"version": "0.20.0-beta.9"}}]);
        assert_eq!(pick_latest(&betas).as_deref(), Some("0.20.0-beta.9"));
        assert_eq!(pick_latest(&serde_json::json!([])), None);
    }
}
