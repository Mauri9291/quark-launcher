//! Versión del cargador para una versión de Minecraft (la estable más nueva).

use anyhow::{Result, bail};

/// `vanilla` → `None`. Si el cargador no tiene versión para `mc`, error.
pub async fn latest(http: &reqwest::Client, loader: &str, mc: &str) -> Result<Option<String>> {
    Ok(Some(match loader {
        "vanilla" => return Ok(None),
        "fabric" => super::fabric::latest_loader(http, mc).await?,
        "quilt" => super::quilt::latest_loader(http, mc).await?,
        "forge" => super::forge::latest(http, mc).await?,
        "neoforge" => super::neoforge::latest(http, mc).await?,
        other => bail!("El cargador «{other}» todavía no está disponible"),
    }))
}
