//! Prueba de punta a punta (solo desarrollo): instala una versión en la carpeta real de datos
//! de Quark, la lanza sin cuenta y la cierra al ver que cargó el render.
//! Uso: cargo run --example smoke -- <versión> [fabric|quilt|forge|neoforge [proyecto-de-modrinth ...]]
//! Ej.:  cargo run --example smoke -- 1.21.10 fabric sodium modmenu
//!       cargo run --example smoke -- 1.21.1 neoforge
//!       cargo run --example smoke -- 1.7.10 forge

use std::sync::Arc;
use quark_lib::mc::{fabric, forge, install, neoforge, quilt, launch, logxml::LogXml, modrinth, paths::Paths, profiles};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let version = std::env::args().nth(1).unwrap_or_else(|| "1.21.10".into());
    let root = std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark");
    let paths = Paths::new(root);
    let client = quark_lib::mc::download::client();

    let args: Vec<String> = std::env::args().skip(2).collect();
    let loader = args.first().cloned().unwrap_or_else(|| "vanilla".into());
    let lv = match loader.as_str() {
        "fabric" => Some(fabric::latest_loader(&client, &version).await?),
        "neoforge" => Some(neoforge::latest(&client, &version).await?),
        "forge" => Some(forge::latest(&client, &version).await?),
        "quilt" => Some(quilt::latest_loader(&client, &version).await?),
        _ => None,
    };
    let mut p = profiles::create(&paths, &format!("smoke {version} {loader}"), &version, &loader, lv.clone())?;
    // QUARK_JAVA=temurin:21 | zulu | path:C:\...\java.exe   ·   QUARK_PRESET=optimized
    if let Ok(j) = std::env::var("QUARK_JAVA") {
        let (src, rest) = j.split_once(':').unwrap_or((j.as_str(), ""));
        p.java_source = src.into();
        if src == "path" { p.java_path = Some(rest.into()) } else { p.java_major = rest.parse().ok() }
    }
    if let Ok(pr) = std::env::var("QUARK_PRESET") {
        p.java_preset = pr;
    }
    profiles::save(&paths, &p)?;
    eprintln!("Perfil {} · {loader} {}", p.id, lv.unwrap_or_default());
    let mr = modrinth::client();
    for proj in args.iter().skip(1) {
        let done = modrinth::install(&mr, &paths, &p.id, proj, None).await?;
        eprintln!("Modrinth «{proj}»: instalado {done:?}");
    }
    let t0 = std::time::Instant::now();
    let last = Arc::new(std::sync::Mutex::new(0u64));
    let emit: install::Emit = Arc::new(move |ev: install::InstallEvent| {
        let pr = ev.progress;
        let mut l = last.lock().unwrap();
        if ev.stage != "download" || pr.files_done == pr.files_total || pr.files_done >= *l + 500 {
            *l = pr.files_done;
            eprintln!("[{:>5.1}s] {} {}/{} archivos · {}/{} MB", t0.elapsed().as_secs_f32(), ev.stage, pr.files_done, pr.files_total, pr.bytes_done / 1048576, pr.bytes_total / 1048576);
        }
    });
    let prep = install::prepare(&client, &paths, &p, emit).await?;
    eprintln!("Instalado en {:.1}s. Java: {}", t0.elapsed().as_secs_f32(), prep.java.display());

    let cmd = launch::build(&paths, &p, &prep, &launch::Auth::offline_dev("Player"));
    if std::env::var("QUARK_ARGS").is_ok() { for a in &cmd.args { eprintln!("ARG {a}"); } }
    let mut child = tokio::process::Command::new(&cmd.java)
        .args(&cmd.args).current_dir(&cmd.cwd)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut out = BufReader::new(child.stdout.take().unwrap()).split(b'\n');
    let mut err = BufReader::new(child.stderr.take().unwrap()).split(b'\n');
    let deadline = tokio::time::sleep(std::time::Duration::from_secs(240));
    tokio::pin!(deadline);
    let mut ok = false;
    let mut xml = LogXml::default();
    'outer: loop {
        tokio::select! {
            l = out.next_segment() => match l? { Some(raw) => for l in xml.push(String::from_utf8_lossy(&raw).trim_end()) { println!("OUT {l}"); if l.contains("Backend library") || l.contains("Sound engine started") { ok = true; } if (l.contains("Loading") && l.contains("mods")) || l.contains("ModLauncher") || l.contains("Forge") && l.contains("mod") || l.contains("Quilt Loader") { eprintln!("{l}"); } if l.contains("Sound engine started") { break 'outer; } } None => break 'outer },
            l = err.next_segment() => if let Some(l) = l? { println!("ERR {}", String::from_utf8_lossy(&l).trim_end()); },
            _ = &mut deadline => { eprintln!("Tiempo agotado"); break; }
            s = child.wait() => { eprintln!("El juego terminó solo: {s:?}"); break; }
        }
    }
    let _ = child.kill().await;
    profiles::delete(&paths, &p.id)?;
    eprintln!("RESULTADO: {}", if ok { "OK, el juego arrancó" } else { "FALLÓ" });
    Ok(())
}
