//! Copia mods, resourcepacks y shaderpacks de un perfil a uno de prueba, corre `adopt` + `enrich`
//! (lo que hace Contenido al abrirse) y muestra qué quedó en la lista. Después borra la copia.
//! cargo run --example adopt -- <perfil>
use quark_lib::mc::{modrinth, paths::Paths, profiles};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("falta el perfil");
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let src = profiles::get(&paths, &id)?;
    let p = profiles::create(&paths, "prueba adopt", &src.mc_version, &src.loader, src.loader_version.clone())?;
    for d in ["mods", "resourcepacks", "shaderpacks"] {
        let Ok(rd) = std::fs::read_dir(paths.game_dir(&id).join(d)) else { continue };
        std::fs::create_dir_all(paths.game_dir(&p.id).join(d))?;
        for e in rd.flatten().filter(|e| e.path().is_file()) {
            std::fs::copy(e.path(), paths.game_dir(&p.id).join(d).join(e.file_name()))?;
        }
    }
    let client = quark_lib::mc::download::client();
    let t = std::time::Instant::now();
    let r = async {
        let n = modrinth::adopt(&client, &paths, &p.id).await?;
        let items = modrinth::enrich(&client, &paths, &p.id).await?;
        let again = modrinth::adopt(&client, &paths, &p.id).await?;
        anyhow::Ok((n, items, again))
    }
    .await;
    match r {
        Ok((n, items, again)) => {
            eprintln!("adoptados {n} en {:.1}s · en la lista {} · segunda pasada suma {again}", t.elapsed().as_secs_f32(), items.len());
            for k in ["mod", "resourcepack", "shader"] {
                let v: Vec<String> = items.iter().filter(|i| i.kind == k).map(|i| format!("{} {}", i.title, i.version_number)).collect();
                eprintln!("  {k}: {} · ej. {:?}", v.len(), v.iter().take(3).collect::<Vec<_>>());
            }
        }
        Err(e) => eprintln!("ERROR {e:#}"),
    }
    profiles::delete(&paths, &p.id)?;
    Ok(())
}
