//! Java: se usa el runtime oficial que publica Mojang para cada versión
//! (el mismo que baja el launcher oficial), así no hace falta tener Java instalado.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

use super::download::Job;

const RUNTIMES_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const PLATFORM: &str = "windows-x64";

/// Componente que pide la versión (`javaVersion.component`). Las muy viejas no lo traen.
pub fn component_for(version: &Value) -> String {
    version["javaVersion"]["component"].as_str().unwrap_or("jre-legacy").to_string()
}

/// Versión grande de Java que pide la versión (`javaVersion.majorVersion`; las viejas, 8).
pub fn required_major(version: &Value) -> u32 {
    version["javaVersion"]["majorVersion"].as_u64().map(|v| v as u32).unwrap_or(8)
}

pub fn java_exe(runtimes: &Path, component: &str) -> PathBuf {
    runtimes.join(component).join("bin").join("java.exe")
}

/// Arma la lista de archivos del runtime. Devuelve (trabajos, versión de Java).
pub async fn plan(client: &reqwest::Client, runtimes: &Path, component: &str) -> Result<(Vec<Job>, String)> {
    let all: Value = client.get(RUNTIMES_URL).send().await?.error_for_status()?.json().await?;
    let entry = all[PLATFORM][component]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("Mojang no publica el Java «{component}» para Windows x64"))?;
    let manifest_url = entry["manifest"]["url"].as_str().context("Runtime sin manifest")?;
    let version_name = entry["version"]["name"].as_str().unwrap_or("?").to_string();

    let manifest: Value = client.get(manifest_url).send().await?.error_for_status()?.json().await?;
    let files = manifest["files"].as_object().context("Manifest de Java sin archivos")?;
    let base = runtimes.join(component);

    let mut jobs = Vec::new();
    for (rel, f) in files {
        if f["type"].as_str() != Some("file") {
            continue; // carpetas se crean solas; los links no se usan en Windows
        }
        let raw = &f["downloads"]["raw"];
        let Some(url) = raw["url"].as_str() else { continue };
        jobs.push(Job {
            url: url.into(),
            path: base.join(rel),
            sha1: raw["sha1"].as_str().map(Into::into),
            size: raw["size"].as_u64(),
        });
    }
    Ok((jobs, version_name))
}
