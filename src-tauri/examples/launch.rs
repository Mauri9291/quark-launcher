//! Lanza un perfil EXISTENTE sin cuenta (solo desarrollo) y lo cierra al arrancar el sonido.
//! No borra nada. cargo run --example launch -- <perfil>
use std::sync::Arc;

use quark_lib::mc::{install, launch, logxml::LogXml, paths::Paths, profiles};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("falta el perfil");
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let client = quark_lib::mc::download::client();
    let p = profiles::get(&paths, &id)?;
    let prep = install::prepare(&client, &paths, &p, Arc::new(|_| {})).await?;
    let cmd = launch::build(&paths, &p, &prep, &launch::Auth::offline_dev("Player"));
    eprintln!("Java: {}", cmd.java.display());
    let mut child = tokio::process::Command::new(&cmd.java)
        .args(&cmd.args)
        .current_dir(&cmd.cwd)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut out = BufReader::new(child.stdout.take().unwrap()).split(b'\n');
    let mut err = BufReader::new(child.stderr.take().unwrap()).split(b'\n');
    let deadline = tokio::time::sleep(std::time::Duration::from_secs(180));
    tokio::pin!(deadline);
    let mut ok = false;
    let mut xml = LogXml::default();
    'outer: loop {
        tokio::select! {
            l = out.next_segment() => match l? {
                Some(raw) => for l in xml.push(String::from_utf8_lossy(&raw).trim_end()) {
                    println!("OUT {l}");
                    if l.contains("Loading") && l.contains("mods") { eprintln!("{l}"); }
                    if l.contains("Incompatible") || l.contains("incompatible") || l.contains("Exception") && l.contains("FormattedException") { eprintln!("{l}"); }
                    if l.contains("Sound engine started") { ok = true; break 'outer; }
                },
                None => break 'outer,
            },
            l = err.next_segment() => if let Some(l) = l?.map(|b| String::from_utf8_lossy(&b).into_owned()) { println!("ERR {l}"); if l.contains("Incompatible") || l.contains("necesita") || l.contains("requires") { eprintln!("ERR {l}"); } },
            _ = &mut deadline => { eprintln!("Tiempo agotado"); break; }
            s = child.wait() => { eprintln!("El juego terminó solo: {s:?}"); break; }
        }
    }
    let _ = child.kill().await;
    eprintln!("RESULTADO: {}", if ok { "OK, el juego arrancó" } else { "FALLÓ" });
    Ok(())
}
