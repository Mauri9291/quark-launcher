//! Solo lectura: en los perfiles reales de Quark, cuántos jars se identifican por sus metadatos
//! (y de qué formato) y qué archivos quedarían como "Externo". No escribe nada.
//! cargo run --example local
use quark_lib::mc::{fabricmeta, local, modrinth, paths::Paths};

fn main() -> anyhow::Result<()> {
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    for e in std::fs::read_dir(paths.instances())?.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        let mods = paths.game_dir(&id).join("mods");
        let (mut ok, mut total, mut with_icon, mut with_deps) = (0, 0, 0, 0);
        if let Ok(rd) = std::fs::read_dir(&mods) {
            for f in rd.flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".jar")) {
                total += 1;
                if let Some((m, d)) = fabricmeta::read_any(&f.path()) {
                    ok += 1;
                    with_icon += d.icon.is_some() as u32;
                    with_deps += (!m.depends.is_empty()) as u32;
                }
            }
        }
        let reg = modrinth::list(&paths, &id);
        let loose = local::scan(&paths, &id, &reg);
        println!("{id}: jars {total} · identificados {ok} · con ícono {with_icon} · con dependencias {with_deps} · registro {} · sueltos {}", reg.len(), loose.len());
        for it in loose.iter().take(6) {
            println!("    {} · {} · {} · {:?} · {}", it.kind, it.title, it.version_number, it.author, it.file);
        }
    }
    Ok(())
}
