//! Prueba (solo desarrollo) de modpacks: instala un pack de Modrinth en la carpeta real de Quark,
//! muestra qué quedó registrado y, con --launch, lo abre sin cuenta hasta que carga el sonido.
//! Al final borra el perfil de prueba.
//! Uso: cargo run --example pack -- <slug> [--neoforge] [--launch] [--fail-hash]

use std::io::{Read, Write};
use std::sync::Arc;

use quark_lib::mc::{download, install, launch, logxml::LogXml, modpacks, modrinth, mrpack, paths::Paths, profiles};
use tokio::io::{AsyncBufReadExt, BufReader};

/// Copia del .mrpack con el SHA-1 del primer archivo roto (para probar la limpieza).
fn break_first_hash(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let o = zip::write::SimpleFileOptions::default();
        for i in 0..src.len() {
            let mut f = src.by_index(i)?;
            let name = f.name().to_string();
            let mut data = Vec::new();
            f.read_to_end(&mut data)?;
            if name == "modrinth.index.json" {
                let mut v: serde_json::Value = serde_json::from_slice(&data)?;
                v["files"][0]["hashes"]["sha1"] = serde_json::json!("0".repeat(40));
                data = serde_json::to_vec(&v)?;
            }
            z.start_file(name, o)?;
            z.write_all(&data)?;
        }
        z.finish()?;
    }
    Ok(out.into_inner())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let slug = args.iter().find(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| "fabulously-optimized".into());
    let launch_it = args.iter().any(|a| a == "--launch");
    let fail_hash = args.iter().any(|a| a == "--fail-hash");

    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let http = download::client();
    let mr = modrinth::client();
    let cache = tokio::sync::Mutex::new(modrinth::Cache::default());

    let loader = if args.iter().any(|a| a == "--neoforge") { "neoforge" } else { "fabric" };
    let d = modpacks::detail(&mr, &cache, &slug).await?;
    let v = d
        .versions
        .iter()
        .find(|v| v.stable && v.loaders.iter().any(|l| l == loader))
        .or(d.versions.iter().find(|v| v.loaders.iter().any(|l| l == loader)))
        .ok_or_else(|| anyhow::anyhow!("{slug} no tiene versiones de {loader}"))?;
    eprintln!("{} de {} · versión {} ({:?}) · galería {} · descripción {} caracteres", d.title, d.author, v.number, v.mc_versions, d.gallery.len(), d.body_html.len());

    let mut bytes = modpacks::mrpack_bytes(&mr, &paths, Some(&d.project_id), &v.id).await?;
    if fail_hash {
        bytes = break_first_hash(&bytes)?;
    }
    let index = mrpack::read_index(&bytes)?;
    let s = modpacks::summarize(&index);
    eprintln!("Resumen: MC {} · {} {:?} · {} mods · {} archivos · {} MB · RAM {} MB", s.minecraft, s.loader, s.loader_version, s.mods.len(), s.files, s.download_bytes / 1048576, s.ram_mb);

    let pack = profiles::PackRef { source: "modrinth".into(), project_id: Some(d.project_id.clone()), version_id: Some(v.id.clone()) };
    let p = mrpack::create_profile(&paths, &index, Some(format!("prueba {}", d.title)), pack)?;
    if let Some(url) = &d.icon_url {
        mrpack::apply_icon(&http, &paths, &p.id, url).await;
    }
    let p = profiles::get(&paths, &p.id)?;
    eprintln!("Perfil {} · ícono {:?} · RAM {}", p.id, p.icon, p.ram_mb);

    let t0 = std::time::Instant::now();
    let last_pct = std::sync::Mutex::new(-1i64);
    let emit: install::Emit = Arc::new(move |ev: install::InstallEvent| {
        let pr = ev.progress;
        // Progreso por bytes del pack: una línea cada 10 %.
        if ev.stage == "pack" && pr.bytes_total > 0 {
            let pct = (pr.bytes_done * 100 / pr.bytes_total) as i64 / 10 * 10;
            let mut last = last_pct.lock().unwrap();
            if pct != *last {
                *last = pct;
                eprintln!("[{:>5.1}s] pack {pct}% · {} / {} MB · {}/{} archivos", t0.elapsed().as_secs_f32(), pr.bytes_done / 1048576, pr.bytes_total / 1048576, pr.files_done, pr.files_total);
            }
        }
        if !matches!(ev.stage, "download" | "pack") || pr.files_done == pr.files_total {
            eprintln!("[{:>5.1}s] {} {}/{} archivos", t0.elapsed().as_secs_f32(), ev.stage, pr.files_done, pr.files_total);
        }
    });
    let result = async {
        let prep = install::prepare(&http, &paths, &p, emit.clone()).await?;
        let n = mrpack::install_files(&http, &paths, &p.id, &bytes, emit).await?;
        anyhow::Ok((prep, n))
    }
    .await;
    let (prep, n) = match result {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error al instalar: {e:#}");
            profiles::delete(&paths, &p.id)?;
            eprintln!("perfil borrado: {}", profiles::get(&paths, &p.id).is_err());
            return Ok(());
        }
    };
    let after = profiles::get(&paths, &p.id)?;
    eprintln!("Antes: pendiente {} · después: pendiente {} · instalado {}", p.pack_pending, after.pack_pending, after.installed);
    let content = modrinth::list(&paths, &p.id);
    eprintln!("Instalado: {n} archivos del pack · {} en Contenido · mods en disco: {}", content.len(),
        std::fs::read_dir(paths.game_dir(&p.id).join("mods")).map(|r| r.count()).unwrap_or(0));

    if launch_it {
        let p = profiles::get(&paths, &p.id)?;
        let cmd = launch::build(&paths, &p, &prep, &launch::Auth::offline_dev("Player"));
        let mut child = tokio::process::Command::new(&cmd.java)
            .args(&cmd.args).current_dir(&cmd.cwd)
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
            .spawn()?;
        // Por bytes: un byte que no sea UTF-8 no tiene que cortar la lectura (ver commands.rs).
        let mut out = BufReader::new(child.stdout.take().unwrap()).split(b'\n');
        let mut err = BufReader::new(child.stderr.take().unwrap()).split(b'\n');
        let deadline = tokio::time::sleep(std::time::Duration::from_secs(240));
        tokio::pin!(deadline);
        let mut xml = LogXml::default();
        let mut ok = false;
        'outer: loop {
            tokio::select! {
                l = out.next_segment() => match l? {
                    Some(raw) => for l in xml.push(String::from_utf8_lossy(&raw).trim_end()) {
                        if l.contains("Loading") && l.contains("mods") { eprintln!("{l}"); }
                        if l.contains("Sound engine started") { ok = true; break 'outer; }
                    },
                    None => break 'outer,
                },
                l = err.next_segment() => if let Some(l) = l?.map(|b| String::from_utf8_lossy(&b).into_owned()) { if l.contains("Exception") { eprintln!("ERR {l}"); } },
                _ = &mut deadline => { eprintln!("Tiempo agotado"); break; }
                s = child.wait() => { eprintln!("El juego terminó solo: {s:?}"); break; }
            }
        }
        let _ = child.kill().await;
        eprintln!("Arrancó: {ok}");
    }
    // Windows tarda un poco en soltar los archivos después de cerrar Java.
    for i in 0..10 {
        match profiles::delete(&paths, &p.id) {
            Ok(()) => break,
            Err(e) if i == 9 => return Err(e),
            Err(_) => tokio::time::sleep(std::time::Duration::from_millis(500)).await,
        }
    }
    eprintln!("Perfil de prueba borrado");
    Ok(())
}
