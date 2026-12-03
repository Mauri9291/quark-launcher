//! Activa o desactiva mods de un perfil (desarrollo):
//! cargo run --example toggle -- <perfil> <on|off> <título> [título ...]
use quark_lib::mc::{modrinth, paths::Paths};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let items = modrinth::list(&paths, &a[0]);
    for title in &a[2..] {
        let it = items.iter().find(|i| &i.title == title).unwrap_or_else(|| panic!("no está {title}"));
        modrinth::toggle(&paths, &a[0], &it.project_id, it.world.as_deref(), a[1] == "on")?;
        println!("{} {} → {}", it.title, it.version_number, a[1]);
    }
    Ok(())
}
