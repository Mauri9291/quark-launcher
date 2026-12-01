//! Revisa los mods activos de un perfil entre sí (lo mismo que Fabric al arrancar):
//! cargo run --example compatcheck -- <perfil>
use quark_lib::mc::{fabricmeta, paths::Paths};
fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("falta el perfil");
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let dir = paths.game_dir(&id).join("mods");
    let metas: Vec<_> = std::fs::read_dir(&dir)?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".jar"))
        .filter_map(|e| fabricmeta::read_jar(&e.path()).map(|m| (e.file_name().to_string_lossy().into_owned(), m)))
        .collect();
    println!("{} mods activos", metas.len());
    for (file, m) in &metas {
        if ["sodium", "sodium-extra", "iris", "reeses-sodium-options", "moreculling"].contains(&m.id.as_str()) {
            println!("  {} {} · depends {:?} · breaks {:?}", m.id, m.version, m.depends, m.breaks);
        }
        let others: Vec<_> = metas.iter().filter(|(f, _)| f != file).map(|(_, m)| m.clone()).collect();
        if let Some(r) = fabricmeta::conflict(m, &others) {
            println!("CHOCA {} {}: {r}", m.id, m.version);
        }
    }
    Ok(())
}
