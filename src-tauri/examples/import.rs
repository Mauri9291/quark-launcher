//! Lista los perfiles de otros launchers (Prism, Modrinth App, CurseForge) que Quark puede importar.
//! cargo run --example import                → solo lista (no copia nada)
//! cargo run --example import -- "<nombre>"  → lo importa a un perfil de prueba (sin mundos ni
//!   capturas), lo instala, abre el juego sin cuenta hasta que carga el sonido y lo borra.
//! El original no se toca nunca.
use std::sync::Arc;

use quark_lib::mc::{import, install, launch, paths::Paths, profiles};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let found = import::scan();
    let mb = |b: u64| b / 1048576;
    let Some(want) = std::env::args().nth(1) else {
        for f in &found {
            println!("[{}] {} · MC {} · {} {:?} · {} mods · {} mundos · ícono {} · soportado {}", f.source, f.name, f.mc_version, f.loader, f.loader_version, f.mods, f.worlds, f.icon_data.is_some(), f.supported);
            let s = import::sizes(std::path::Path::new(&f.game_dir))?;
            println!("    base {} MB · mundos {} MB · backups {} MB · capturas {} MB · cachés (no se copian) {} MB", mb(s.base), mb(s.worlds), mb(s.backups), mb(s.screenshots), mb(s.skipped));
        }
        return Ok(());
    };
    let f = found.into_iter().find(|f| f.name == want).ok_or_else(|| anyhow::anyhow!("no está «{want}»"))?;
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let lv = if f.loader == "forge" { f.loader_version.as_deref().map(|v| quark_lib::mc::forge::normalize(&f.mc_version, v)) } else { f.loader_version.clone() };
    let p = profiles::create(&paths, &format!("prueba import {}", f.name), &f.mc_version, &f.loader, lv)?;
    let t0 = std::time::Instant::now();
    let opts = import::Options { worlds: false, backups: false, screenshots: false };
    let r = import::copy(&paths, &p.id, std::path::Path::new(&f.game_dir), opts, &|pr| {
        if pr.files_done == pr.files_total { eprintln!("[{:>5.1}s] copiado {} archivos · {} MB", t0.elapsed().as_secs_f32(), pr.files_done, mb(pr.bytes_done)); }
    });
    let result = async {
        r?;
        let mods = std::fs::read_dir(paths.game_dir(&p.id).join("mods")).map(|r| r.count()).unwrap_or(0);
        eprintln!("mods en el perfil nuevo: {mods}");
        let client = quark_lib::mc::download::client();
        let prep = install::prepare(&client, &paths, &p, Arc::new(|_| {})).await?;
        let cmd = launch::build(&paths, &p, &prep, &launch::Auth::offline_dev("Player"));
        let mut child = tokio::process::Command::new(&cmd.java).args(&cmd.args).current_dir(&cmd.cwd)
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn()?;
        let mut out = BufReader::new(child.stdout.take().unwrap()).split(b'\n');
        let deadline = tokio::time::sleep(std::time::Duration::from_secs(240));
        tokio::pin!(deadline);
        let mut ok = false;
        loop {
            tokio::select! {
                l = out.next_segment() => match l? {
                    Some(raw) => { let l = String::from_utf8_lossy(&raw); if l.contains("Loading") && l.contains("mods") || l.contains("Forge mod loading") { eprintln!("{}", l.trim()); } if l.contains("Sound engine started") { ok = true; break; } }
                    None => break,
                },
                _ = &mut deadline => { eprintln!("Tiempo agotado"); break; }
            }
        }
        let _ = child.kill().await;
        let _ = child.wait().await;
        anyhow::Ok(ok)
    }.await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    profiles::delete(&paths, &p.id)?;
    eprintln!("RESULTADO: {}", match result { Ok(true) => "OK, el juego arrancó".to_string(), Ok(false) => "FALLÓ".into(), Err(e) => format!("ERROR {e:#}") });
    Ok(())
}
