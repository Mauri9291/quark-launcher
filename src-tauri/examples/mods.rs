//! Prueba real (solo desarrollo) de versiones y actualizaciones de Modrinth.
//! Uso: cargo run --example mods -- [versión-de-minecraft] [proyecto]

use quark_lib::mc::{fabric, modrinth, paths::Paths, profiles};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mc = args.next().unwrap_or_else(|| "1.21.10".into());
    let project = args.next().unwrap_or_else(|| "sodium".into());
    let root = std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark");
    let paths = Paths::new(root);
    let http = quark_lib::mc::download::client();
    let mr = modrinth::client();

    let lv = fabric::latest_loader(&http, &mc).await?;
    let p = profiles::create(&paths, &format!("prueba mods {mc}"), &mc, "fabric", Some(lv))?;
    let result = async {
        let done = modrinth::install(&mr, &paths, &p.id, &project, None).await?;
        let it = modrinth::list(&paths, &p.id).into_iter().find(|i| !i.dependency).unwrap();
        println!("Instalado {done:?} · versión {}", it.version_number);

        let vs = modrinth::versions(&mr, &paths, &p.id, &it.project_id, false).await?;
        println!("{} versiones compatibles: {:?}", vs.len(), vs.iter().take(4).map(|v| format!("{} ({})", v.version_number, v.channel)).collect::<Vec<_>>());
        let old = vs.last().ok_or_else(|| anyhow::anyhow!("sin versiones"))?;
        if vs.len() < 2 {
            println!("Solo hay una versión: no se puede probar el cambio");
            return anyhow::Ok(());
        }

        modrinth::set_version(&mr, &paths, &p.id, &it.project_id, None, &old.id, false).await?;
        let now = modrinth::list(&paths, &p.id).into_iter().find(|i| i.project_id == it.project_id).unwrap();
        let dir = paths.game_dir(&p.id).join("mods");
        let files: Vec<String> = std::fs::read_dir(&dir)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        println!("Bajado a {} · archivo {} · existe: {}", now.version_number, now.file, dir.join(&now.file).exists());
        println!("Archivos en mods/: {files:?}");

        let (ups, _) = modrinth::check_updates(&mr, &paths, &p.id).await?;
        println!("Actualizaciones: {:?}", ups.iter().map(|u| format!("{} → {} ({})", u.project_id, u.version_number, u.channel)).collect::<Vec<_>>());
        let up = ups.iter().find(|u| u.project_id == it.project_id).ok_or_else(|| anyhow::anyhow!("no detectó la actualización"))?;

        modrinth::set_version(&mr, &paths, &p.id, &it.project_id, None, &up.version_id, false).await?;
        let now = modrinth::list(&paths, &p.id).into_iter().find(|i| i.project_id == it.project_id).unwrap();
        let (ups, _) = modrinth::check_updates(&mr, &paths, &p.id).await?;
        println!("Actualizado a {} · pendientes después: {}", now.version_number, ups.len());
        anyhow::Ok(())
    }
    .await;
    profiles::delete(&paths, &p.id)?;
    match result {
        Ok(()) => println!("RESULTADO: OK"),
        Err(e) => println!("RESULTADO: FALLÓ: {e:#}"),
    }
    Ok(())
}
