//! Prueba real (solo desarrollo) del chequeo de compatibilidad entre mods.
//! Uso: cargo run --example compat -- [versión-de-minecraft]

use quark_lib::mc::{fabric, modrinth, paths::Paths, profiles};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mc = std::env::args().nth(1).unwrap_or_else(|| "26.3".into());
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let http = quark_lib::mc::download::client();
    let mr = modrinth::client();
    let lv = fabric::latest_loader(&http, &mc).await?;
    let p = profiles::create(&paths, &format!("prueba compat {mc}"), &mc, "fabric", Some(lv))?;

    let r = async {
        let done = modrinth::install(&mr, &paths, &p.id, "iris", None).await?;
        println!("Instalado: {done:?}");
        for it in modrinth::list(&paths, &p.id) {
            println!("  {} {} · autor {:?} · publicada {:?}", it.title, it.version_number, it.author, it.published);
        }

        let (ups, _) = modrinth::check_updates(&mr, &paths, &p.id).await?;
        for u in &ups {
            println!("Actualización {} → {} · saltada: {:?} · bloqueada: {:?}", u.project_id, u.version_number, u.skipped, u.blocked);
        }
        if ups.is_empty() {
            println!("Sin actualizaciones");
        }

        // Forzar la Sodium más nueva a mano: tiene que avisar si choca.
        let sodium = modrinth::list(&paths, &p.id).into_iter().find(|i| i.title == "Sodium");
        if let Some(s) = sodium {
            let vs = modrinth::versions(&mr, &paths, &p.id, &s.project_id, false).await?;
            if let Some(newest) = vs.iter().find(|v| v.channel == "release") {
                let res = modrinth::set_version(&mr, &paths, &p.id, &s.project_id, None, &newest.id, false).await?;
                println!("Forzar Sodium {} → aviso: {:?}", newest.version_number, res.warning);
            }
        }
        anyhow::Ok(())
    }
    .await;
    profiles::delete(&paths, &p.id)?;
    match r {
        Ok(()) => println!("RESULTADO: OK"),
        Err(e) => println!("RESULTADO: FALLÓ: {e:#}"),
    }
    Ok(())
}
