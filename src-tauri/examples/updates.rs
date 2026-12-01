//! Contenido de un perfil por tipo y qué actualizaciones encuentra Modrinth, con la caché:
//! cargo run --example updates -- <perfil>
//! Corre tres veces: forzada (red), normal (tiene que salir de la caché) y otra vez normal.
use quark_lib::mc::{modrinth, paths::Paths};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("falta el perfil");
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let items = modrinth::list(&paths, &id);
    for kind in ["mod", "resourcepack", "shader"] {
        println!("{kind}: {}", items.iter().filter(|i| i.kind == kind).count());
    }
    let mr = modrinth::client();
    for force in [true, false, false] {
        let t = std::time::Instant::now();
        let c = modrinth::updates(&mr, &paths, &id, force).await?;
        println!("force={force}: {} actualizaciones en {:?} · caché={} · revisados={}", c.updates.len(), t.elapsed(), c.cached, c.checked.len());
    }
    let c = modrinth::updates(&mr, &paths, &id, false).await?;
    for u in c.updates.iter().take(8) {
        let it = items.iter().find(|i| i.project_id == u.project_id).unwrap();
        println!("  [{}] {} {} → {}", it.kind, it.title, it.version_number, u.version_number);
    }
    Ok(())
}
