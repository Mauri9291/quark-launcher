//! Completa título, ícono, versión, autor y fecha del contenido de un perfil:
//! cargo run --example enrich -- <perfil>
use quark_lib::mc::{modicons, modrinth, paths::Paths};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("falta el perfil");
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let before = modrinth::list(&paths, &id);
    let t = std::time::Instant::now();
    let items = modrinth::enrich(&modrinth::client(), &paths, &id).await?;
    let icons = |v: &[modrinth::Item]| v.iter().filter(|i| i.icon_url.is_some()).count();
    println!("{} ítems en {:?}. Con ícono: {} → {}", items.len(), t.elapsed(), icons(&before), icons(&items));
    for it in items.iter().take(6) {
        println!("  {} {} · {} · {} · ícono={}", it.title, it.version_number, it.author.as_deref().unwrap_or("-"), it.published.as_deref().unwrap_or("-"), it.icon_url.is_some());
    }
    let t = std::time::Instant::now();
    let saved = modicons::prefetch(&modrinth::client(), &paths, &items).await;
    let on_disk = items.iter().filter(|i| modicons::cached(&paths, &i.project_id).is_some()).count();
    println!("Íconos bajados ahora: {saved} en {:?}. En disco: {on_disk}/{}", t.elapsed(), items.len());
    if let Some(b) = items.first().and_then(|i| modicons::cached(&paths, &i.project_id)) {
        let img = image::load_from_memory(&b)?;
        println!("  ej.: {} · {} bytes · {}x{}", modicons::mime(&b), b.len(), img.width(), img.height());
    }
    let sin: Vec<_> = items.iter().filter(|i| i.icon_url.is_none() || i.version_number.is_empty()).map(|i| &i.title).collect();
    println!("Sin ícono o sin versión: {sin:?}");
    Ok(())
}
