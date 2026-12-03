//! Modpacks de CurseForge (solo desarrollo). Trabaja en una carpeta temporal: los perfiles de
//! prueba no aparecen en Quark. Las carpetas compartidas (libraries, assets, versions, runtimes)
//! son uniones a las reales, para no volver a bajar Minecraft.
//! Uso:
//!   cargo run --example cfpack -- list [búsqueda]      resúmenes de los primeros packs
//!   cargo run --example cfpack -- <cf:id> [--launch]   instala (y abre sin cuenta) y borra
use std::sync::Arc;

use quark_lib::mc::{cfpack, download, install, launch, logxml::LogXml, modpacks::PackFilters, modrinth, mrpack, paths::Paths, profiles};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cache = tokio::sync::Mutex::new(modrinth::Cache::default());

    if args.first().map(String::as_str) == Some("list") {
        let q = args.get(1).cloned().unwrap_or_default();
        let page = cfpack::search(&cache, &q, 0, &PackFilters::default()).await?;
        println!("modpacks de CurseForge: {}", page.total);
        for h in page.hits.iter().take(12) {
            let d = cfpack::detail(&cache, &h.project_id).await?;
            let Some(v) = d.versions.iter().find(|v| v.stable).or(d.versions.first()) else { continue };
            match cfpack::zip_bytes(&tmp_paths()?, &h.project_id, &v.id).await {
                Ok(bytes) => {
                    let plan = cfpack::plan(&bytes).await?;
                    let s = cfpack::summarize(&plan);
                    println!(
                        "{} ({}) · {} · MC {} {} {:?} · {} mods · {} MB · bloqueados {} {:?} · galería {} · desc {} car.",
                        h.title, h.project_id, v.number, s.minecraft, s.loader, s.loader_version, s.mods.len(), s.download_bytes / 1048576,
                        s.blocked.len(), s.blocked.iter().take(3).collect::<Vec<_>>(), d.gallery.len(), d.body_html.len()
                    );
                }
                Err(e) => println!("{} ({}) · {e:#}", h.title, h.project_id),
            }
        }
        return Ok(());
    }

    let id = args.iter().find(|a| a.starts_with("cf:")).cloned().expect("cf:<id>");
    let launch_it = args.iter().any(|a| a == "--launch");
    let paths = tmp_paths()?;
    let http = download::client();
    let d = cfpack::detail(&cache, &id).await?;
    let v = d.versions.iter().find(|v| v.stable).or(d.versions.first()).expect("sin versiones");
    let bytes = cfpack::zip_bytes(&paths, &id, &v.id).await?;
    let plan = cfpack::plan(&bytes).await?;
    let s = cfpack::summarize(&plan);
    eprintln!("{} {} · MC {} {} {:?} · {} mods · bloqueados {:?}", d.title, v.number, s.minecraft, s.loader, s.loader_version, s.mods.len(), s.blocked);
    let pack = profiles::PackRef { source: "curseforge".into(), project_id: Some(id.clone()), version_id: Some(v.id.clone()) };
    let p = mrpack::create_profile(&paths, &plan.index, Some(d.title.clone()), pack)?;
    let t0 = std::time::Instant::now();
    let emit: install::Emit = Arc::new(move |ev: install::InstallEvent| {
        let pr = ev.progress;
        if !matches!(ev.stage, "download" | "pack") || (pr.files_total > 0 && pr.files_done == pr.files_total) {
            eprintln!("[{:>5.1}s] {} {}/{}", t0.elapsed().as_secs_f32(), ev.stage, pr.files_done, pr.files_total);
        }
    });
    let prep = install::prepare(&http, &paths, &p, emit.clone()).await?;
    let n = cfpack::install_files(&http, &paths, &p.id, &bytes, &plan, emit).await?;
    let content = modrinth::list(&paths, &p.id);
    let mods_dir = paths.game_dir(&p.id).join("mods");
    eprintln!(
        "Instalado: {n} archivos · {} en Contenido (de CurseForge {}) · mods en disco {} · config {} · faltan {}",
        content.len(),
        content.iter().filter(|i| i.project_id.starts_with("cf:")).count(),
        std::fs::read_dir(&mods_dir).map(|r| r.count()).unwrap_or(0),
        paths.game_dir(&p.id).join("config").exists(),
        cfpack::missing(&paths, &p.id, None).len()
    );
    if launch_it {
        let p = profiles::get(&paths, &p.id)?;
        let cmd = launch::build(&paths, &p, &prep, &launch::Auth::offline_dev("Player"));
        let mut child = tokio::process::Command::new(&cmd.java)
            .args(&cmd.args)
            .current_dir(&cmd.cwd)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        let mut out = BufReader::new(child.stdout.take().unwrap()).split(b'\n');
        let mut err = BufReader::new(child.stderr.take().unwrap()).split(b'\n');
        let deadline = tokio::time::sleep(std::time::Duration::from_secs(420));
        tokio::pin!(deadline);
        let mut xml = LogXml::default();
        let mut ok = false;
        'outer: loop {
            tokio::select! {
                l = out.next_segment() => match l? {
                    Some(raw) => for l in xml.push(String::from_utf8_lossy(&raw).trim_end()) {
                        if (l.contains("Loading") && l.contains("mods")) || l.contains("Found mod file") && l.contains("jei") { eprintln!("{l}"); }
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
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    let _ = std::fs::remove_dir_all(paths.instances());
    eprintln!("Perfil de prueba borrado");
    Ok(())
}

/// Carpeta temporal fija con uniones a las carpetas compartidas de Quark.
fn tmp_paths() -> anyhow::Result<Paths> {
    let real = std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark");
    let root = std::env::temp_dir().join("quark-cfpack");
    std::fs::create_dir_all(&root)?;
    for d in ["libraries", "assets", "versions", "runtimes"] {
        let link = root.join(d);
        if !link.exists() {
            std::fs::create_dir_all(real.join(d))?;
            let st = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(real.join(d)).output()?;
            anyhow::ensure!(st.status.success(), "no se pudo crear la unión {d}");
        }
    }
    Ok(Paths::new(root))
}
