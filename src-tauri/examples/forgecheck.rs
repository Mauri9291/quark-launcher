//! Forge de verdad, en una carpeta temporal: instala Oculus (shaders en Forge) y Create desde
//! Modrinth y muestra lo que se leyó de cada jar (mods.toml) y si algo choca.
//! cargo run --example forgecheck
use quark_lib::mc::{fabricmeta, modrinth, paths::Paths, profiles};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let root = std::env::temp_dir().join(format!("quark-forge-{}", profiles::now_ms()));
    let paths = Paths::new(root.clone());
    let mr = modrinth::client();
    let p = profiles::create(&paths, "Forge", "1.20.1", "forge", Some("47.4.0".into()))?;
    for proj in ["oculus", "create", "jei"] {
        match modrinth::install(&mr, &paths, &p.id, proj, None).await {
            Ok(got) => println!("{proj} → {got:?}"),
            Err(e) => println!("{proj} → error: {e:#}"),
        }
    }
    let mods = paths.game_dir(&p.id).join("mods");
    let mut metas = vec![fabricmeta::loader_meta_for("forge", "47.4.0").unwrap()];
    for e in std::fs::read_dir(&mods)?.flatten() {
        match fabricmeta::read_any(&e.path()) {
            Some((m, d)) => {
                println!("  {} ({} {}) · autores {:?} · ícono {} · depende de {:?}", d.name, m.id, m.version, d.authors, d.icon.is_some(), m.depends.iter().map(|(k, v)| format!("{k} {}", v.join("|"))).collect::<Vec<_>>());
                metas.push(m);
            }
            None => println!("  {} · sin metadatos", e.file_name().to_string_lossy()),
        }
    }
    let clashes: Vec<String> = metas.iter().filter_map(|m| fabricmeta::conflict(m, &metas).map(|r| format!("{} {r}", m.id))).collect();
    println!("choques entre los instalados: {clashes:?}");
    // Con un Forge viejo, Create tendría que chocar.
    let old = fabricmeta::loader_meta_for("forge", "47.0.0").unwrap();
    let create = metas.iter().find(|m| m.id == "create");
    println!("Create con Forge 47.0.0: {:?}", create.and_then(|c| fabricmeta::conflict(c, &[old])));
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
