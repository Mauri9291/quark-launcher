//! Cargador Fabric. Fabric publica un JSON de versión que "hereda" del de Vanilla
//! (`inheritsFrom`): se suman sus librerías y argumentos y se cambia la clase principal.

use anyhow::{Result, bail};
use serde_json::Value;

use super::download;
use super::paths::Paths;

const META: &str = "https://meta.fabricmc.net/v2/versions/loader";

/// Última versión estable del loader que soporta esa versión de Minecraft.
pub async fn latest_loader(client: &reqwest::Client, mc: &str) -> Result<String> {
    let list: Value = client.get(format!("{META}/{mc}")).send().await?.error_for_status()?.json().await?;
    let arr = list.as_array().cloned().unwrap_or_default();
    let pick = arr
        .iter()
        .find(|e| e["loader"]["stable"].as_bool() == Some(true))
        .or(arr.first());
    match pick.and_then(|e| e["loader"]["version"].as_str()) {
        Some(v) => Ok(v.to_string()),
        None => bail!("Fabric todavía no soporta Minecraft {mc}"),
    }
}

pub fn version_id(mc: &str, loader: &str) -> String {
    format!("fabric-loader-{loader}-{mc}")
}

/// JSON del perfil de Fabric (queda guardado: no cambia nunca para un par mc+loader).
pub async fn profile_json(client: &reqwest::Client, paths: &Paths, mc: &str, loader: &str) -> Result<Value> {
    let id = version_id(mc, loader);
    download::json_cached(client, &format!("{META}/{mc}/{loader}/profile/json"), &paths.version_json(&id), None).await
}
