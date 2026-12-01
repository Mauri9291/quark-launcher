//! Cargador Fabric. Fabric publica un JSON de versión que "hereda" del de Vanilla
//! (`inheritsFrom`): se suman sus librerías y argumentos y se cambia la clase principal.

use std::collections::HashSet;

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

/// `grupo:artefacto` de una librería (sin versión), para no cargar dos versiones de lo mismo.
fn lib_key(lib: &Value) -> Option<String> {
    let name = lib["name"].as_str()?;
    let mut p = name.split(':');
    let (g, a) = (p.next()?, p.next()?);
    let classifier = p.nth(1).unwrap_or("");
    Some(format!("{g}:{a}:{classifier}"))
}

/// Vanilla + Fabric en un solo JSON. Las librerías de Fabric ganan sobre las de Vanilla.
pub fn merge(mut vanilla: Value, fabric: &Value) -> Value {
    let fabric_libs = fabric["libraries"].as_array().cloned().unwrap_or_default();
    let keys: HashSet<String> = fabric_libs.iter().filter_map(lib_key).collect();
    let mut libs = fabric_libs;
    if let Some(v) = vanilla["libraries"].as_array() {
        libs.extend(v.iter().filter(|l| lib_key(l).map(|k| !keys.contains(&k)).unwrap_or(true)).cloned());
    }
    vanilla["libraries"] = Value::Array(libs);

    if let Some(main) = fabric["mainClass"].as_str() {
        vanilla["mainClass"] = Value::String(main.into());
    }
    for kind in ["jvm", "game"] {
        if let Some(extra) = fabric["arguments"][kind].as_array() {
            let mut list = vanilla["arguments"][kind].as_array().cloned().unwrap_or_default();
            list.extend(extra.iter().cloned());
            if vanilla.get("arguments").is_none() {
                vanilla["arguments"] = serde_json::json!({});
            }
            vanilla["arguments"][kind] = Value::Array(list);
        }
    }
    vanilla
}
