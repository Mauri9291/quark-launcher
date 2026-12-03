//! Lista los mundos de un perfil EXISTENTE y si su versión permite entrar directo (Quick Play).
//! No toca nada. cargo run --example worlds -- <perfil>
use quark_lib::mc::{paths::Paths, profiles, worlds};

fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("falta el perfil");
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let p = profiles::get(&paths, &id)?;
    println!("{} · MC {} · Quick Play: {:?}", p.name, p.mc_version, worlds::quick_play_on_disk(&paths, &p.mc_version));
    for w in worlds::list(&paths, &id)? {
        println!("  {:<24} carpeta={:<20} modo={:<9} hardcore={} versión={:?} ícono={} último={}", w.name, w.folder, w.mode, w.hardcore, w.version, w.icon, w.last_played);
    }
    Ok(())
}
