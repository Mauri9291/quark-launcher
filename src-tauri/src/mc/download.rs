//! Descargas en paralelo con verificación SHA-1 y progreso por bytes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use futures_util::{StreamExt, stream};
use sha1::{Digest, Sha1};

/// Pedidos simultáneos. Mojang aguanta bien 16; más no acelera.
const CONCURRENCY: usize = 16;
const RETRIES: usize = 3;

#[derive(Debug, Clone)]
pub struct Job {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct Progress {
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u64,
    pub files_total: u64,
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Quark/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .expect("cliente http")
}

pub fn sha1_hex(data: &[u8]) -> String {
    hex::encode(Sha1::digest(data))
}

/// Un archivo ya bajado se da por bueno si el tamaño coincide (verificar el SHA-1 de
/// miles de assets en cada arranque es lento). Lo recién bajado sí se verifica entero.
fn already_ok(job: &Job) -> bool {
    match std::fs::metadata(&job.path) {
        Ok(m) if m.is_file() => match job.size {
            Some(s) => m.len() == s,
            None => true,
        },
        _ => false,
    }
}

async fn fetch_one(client: &reqwest::Client, job: &Job) -> Result<()> {
    let mut last_err = None;
    for attempt in 0..RETRIES {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(400 * attempt as u64)).await;
        }
        match try_fetch(client, job).await {
            Ok(()) => return Ok(()),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap()).with_context(|| format!("No se pudo bajar {}", job.url))
}

async fn try_fetch(client: &reqwest::Client, job: &Job) -> Result<()> {
    let resp = client.get(&job.url).send().await?.error_for_status()?;
    let bytes = resp.bytes().await?;
    if let Some(expected) = &job.sha1 {
        let got = sha1_hex(&bytes);
        if !got.eq_ignore_ascii_case(expected) {
            bail!("SHA-1 distinto ({got} en vez de {expected})");
        }
    }
    write_atomic(&job.path, &bytes).await
}

pub async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    // Nombre único: dos instalaciones a la vez pueden bajar el mismo archivo compartido
    // (una librería, un asset) y con un `.part` fijo se pisaban el temporal.
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{:08x}.part", rand::random::<u32>()));
    let r = async {
        tokio::fs::write(&tmp, bytes).await?;
        tokio::fs::rename(&tmp, path).await
    }
    .await;
    if r.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    Ok(r?)
}

/// Baja todos los trabajos que falten. `on_progress` se llama después de cada archivo.
pub async fn run(
    client: &reqwest::Client,
    jobs: Vec<Job>,
    on_progress: Arc<dyn Fn(Progress) + Send + Sync>,
) -> Result<()> {
    // Sin repetidos (varias versiones comparten librerías y assets con el mismo hash).
    let mut seen = std::collections::HashSet::new();
    let jobs: Vec<Job> = jobs.into_iter().filter(|j| seen.insert(j.path.clone())).collect();

    let bytes_total: u64 = jobs.iter().map(|j| j.size.unwrap_or(0)).sum();
    let files_total = jobs.len() as u64;
    let bytes_done = Arc::new(AtomicU64::new(0));
    let files_done = Arc::new(AtomicU64::new(0));

    let report = {
        let (b, f, cb) = (bytes_done.clone(), files_done.clone(), on_progress.clone());
        move || {
            cb(Progress {
                bytes_done: b.load(Ordering::Relaxed),
                bytes_total,
                files_done: f.load(Ordering::Relaxed),
                files_total,
            })
        }
    };
    report();

    let results: Vec<Result<()>> = stream::iter(jobs)
        .map(|job| {
            let (b, f, report) = (bytes_done.clone(), files_done.clone(), report.clone());
            async move {
                if !already_ok(&job) {
                    fetch_one(client, &job).await?;
                }
                b.fetch_add(job.size.unwrap_or(0), Ordering::Relaxed);
                f.fetch_add(1, Ordering::Relaxed);
                report();
                Ok(())
            }
        })
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await;

    let errors: Vec<_> = results.into_iter().filter_map(Result::err).collect();
    if let Some(first) = errors.into_iter().next() {
        return Err(first);
    }
    Ok(())
}

/// Baja (o lee de disco) un JSON chico, con verificación opcional.
pub async fn json_cached(
    client: &reqwest::Client,
    url: &str,
    path: &Path,
    sha1: Option<&str>,
) -> Result<serde_json::Value> {
    if let Ok(bytes) = tokio::fs::read(path).await {
        let ok = match sha1 {
            Some(s) => sha1_hex(&bytes).eq_ignore_ascii_case(s),
            None => true,
        };
        if ok {
            if let Ok(v) = serde_json::from_slice(&bytes) {
                return Ok(v);
            }
        }
    }
    let job = Job { url: url.into(), path: path.into(), sha1: sha1.map(Into::into), size: None };
    fetch_one(client, &job).await?;
    let bytes = tokio::fs::read(path).await?;
    Ok(serde_json::from_slice(&bytes)?)
}
