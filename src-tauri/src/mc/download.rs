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
        // Sin tope total: un archivo de cientos de MB puede tardar minutos. Se corta solo si
        // deja de llegar información (antes un tope de 120 s cortaba y reiniciaba los grandes).
        .read_timeout(std::time::Duration::from_secs(30))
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
    fetch_counted(client, job, &|_| {}).await
}

/// Como `fetch_one`, avisando cada pedazo que llega (`on_bytes`). Si un intento falla, se
/// descuenta lo que había sumado.
async fn fetch_counted(client: &reqwest::Client, job: &Job, on_bytes: &(dyn Fn(i64) + Sync)) -> Result<()> {
    let mut last_err = None;
    for attempt in 0..RETRIES {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(400 * attempt as u64)).await;
        }
        let mut got = 0u64;
        match try_fetch(client, job, &mut |n| {
            got += n;
            on_bytes(n as i64);
        })
        .await
        {
            Ok(()) => return Ok(()),
            Err(e) => {
                on_bytes(-(got as i64));
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap()).with_context(|| format!("No se pudo bajar {}", job.url))
}

/// Baja a un temporal al lado del destino, pedazo a pedazo (sin cargar el archivo entero en
/// memoria), verifica el SHA-1 y recién ahí lo renombra.
async fn try_fetch(client: &reqwest::Client, job: &Job, on_chunk: &mut (dyn FnMut(u64) + Send)) -> Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut resp = client.get(&job.url).send().await?.error_for_status()?;
    let dir = job.path.parent().context("Ruta sin carpeta")?;
    tokio::fs::create_dir_all(dir).await?;
    let tmp = temp_name(&job.path);
    let r = async {
        let mut file = tokio::io::BufWriter::with_capacity(256 * 1024, tokio::fs::File::create(&tmp).await?);
        let mut hasher = Sha1::new();
        while let Some(chunk) = resp.chunk().await? {
            hasher.update(&chunk);
            file.write_all(&chunk).await?;
            on_chunk(chunk.len() as u64);
        }
        file.flush().await?;
        drop(file);
        if let Some(expected) = &job.sha1 {
            let got = hex::encode(hasher.finalize());
            if !got.eq_ignore_ascii_case(expected) {
                bail!("SHA-1 distinto ({got} en vez de {expected})");
            }
        }
        tokio::fs::rename(&tmp, &job.path).await?;
        Ok(())
    }
    .await;
    if r.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    r
}

/// Nombre único: dos instalaciones a la vez pueden bajar el mismo archivo compartido (una
/// librería, un asset) y con un `.part` fijo se pisaban el temporal.
fn temp_name(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{name}.{:08x}.part", rand::random::<u32>()))
}

pub async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let tmp = temp_name(path);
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

    // Se avisa como mucho cada 150 ms mientras llegan pedazos (16 descargas a la vez mandarían
    // miles de eventos), y siempre que termina un archivo.
    let started = std::time::Instant::now();
    let last_report = Arc::new(AtomicU64::new(0));
    let report = {
        let (b, f, cb) = (bytes_done.clone(), files_done.clone(), on_progress.clone());
        move || {
            cb(Progress {
                bytes_done: b.load(Ordering::Relaxed).min(bytes_total),
                bytes_total,
                files_done: f.load(Ordering::Relaxed),
                files_total,
            })
        }
    };
    report();

    let results: Vec<Result<()>> = stream::iter(jobs)
        .map(|job| {
            let (b, f, report, last) = (bytes_done.clone(), files_done.clone(), report.clone(), last_report.clone());
            async move {
                // Solo cuentan los bytes de archivos con tamaño conocido (los que suman al total).
                let counts = job.size.is_some();
                let streamed = std::sync::atomic::AtomicI64::new(0);
                if !already_ok(&job) {
                    fetch_counted(client, &job, &|n| {
                        if !counts {
                            return;
                        }
                        streamed.fetch_add(n, Ordering::Relaxed);
                        if n >= 0 {
                            b.fetch_add(n as u64, Ordering::Relaxed);
                        } else {
                            b.fetch_sub(n.unsigned_abs(), Ordering::Relaxed);
                        }
                        let now = started.elapsed().as_millis() as u64;
                        let prev = last.load(Ordering::Relaxed);
                        if now >= prev + 150 && last.compare_exchange(prev, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                            report();
                        }
                    })
                    .await?;
                }
                // Lo que falte para el tamaño declarado (o todo, si ya estaba en disco).
                if let Some(size) = job.size {
                    let rest = size as i64 - streamed.load(Ordering::Relaxed);
                    if rest > 0 {
                        b.fetch_add(rest as u64, Ordering::Relaxed);
                    } else if rest < 0 {
                        b.fetch_sub(rest.unsigned_abs(), Ordering::Relaxed);
                    }
                }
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
