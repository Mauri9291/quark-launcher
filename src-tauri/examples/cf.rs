//! CurseForge de punta a punta, en una carpeta temporal (no toca los datos de Quark): búsqueda
//! con filtros, categorías, compatibilidad, instalar con dependencias, versiones, cambiar de
//! versión, actualizaciones, huella (contra la que publica CurseForge) y adopt.
//! Necesita CURSEFORGE_API_KEY. cargo run --example cf
use quark_lib::mc::curseforge as cf;
use quark_lib::mc::modrinth::{self, BrowseFilters, Cache};
use quark_lib::mc::{paths::Paths, profiles};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    assert!(cf::available(), "falta CURSEFORGE_API_KEY");
    let cache = tokio::sync::Mutex::new(Cache::default());
    let root = std::env::temp_dir().join(format!("quark-cf-{}", profiles::now_ms()));
    let paths = Paths::new(root.clone());

    for (kind, q, f) in [
        ("mod", "", BrowseFilters::default()),
        ("mod", "jei", BrowseFilters { version: Some("1.20.1".into()), loader: Some("forge".into()), ..Default::default() }),
        ("mod", "", BrowseFilters { version: Some("1.21.1".into()), loader: Some("quilt".into()), ..Default::default() }),
        ("resourcepack", "", BrowseFilters::default()),
        ("shader", "", BrowseFilters::default()),
        ("datapack", "", BrowseFilters::default()),
    ] {
        let p = cf::browse(&cache, q, kind, 0, &f).await?;
        let first: Vec<String> = p.hits.iter().take(3).map(|h| format!("{} ({})", h.title, h.project_id)).collect();
        println!("{kind} «{q}» {:?}/{:?} → {} · {first:?}", f.version, f.loader, p.total);
    }
    let cats = cf::categories(&cache, "mod").await?;
    println!("categorías de mods: {} (p. ej. {:?})", cats.len(), cats.iter().take(4).map(|c| &c.name).collect::<Vec<_>>());
    let magic = cats.iter().find(|c| c.name == "Magic").unwrap();
    let p = cf::browse(&cache, "", "mod", 0, &BrowseFilters { categories: vec![magic.id.clone()], ..Default::default() }).await?;
    println!("Magic → {} · 1.º {}", p.total, p.hits[0].title);
    let p = cf::browse(&cache, "", "mod", 9990, &BrowseFilters::default()).await?;
    println!("página 9990 → {} resultados, total {}", p.hits.len(), p.total);

    let c = cf::compat(&cache, "cf:238222").await?;
    let mut keys: Vec<_> = c.iter().map(|(k, v)| format!("{k}:{}", v.len())).collect();
    keys.sort();
    println!("JEI compat: {keys:?}");

    let forge = profiles::create(&paths, "Forge", "1.20.1", "forge", None)?;
    let got = cf::install(&paths, &forge.id, "cf:238222", None).await?;
    println!("JEI en Forge 1.20.1 → {got:?}");
    let items = modrinth::list(&paths, &forge.id);
    for it in &items {
        println!("  {} · {} · {} · {} · {:?} · {:?}", it.title, it.project_id, it.version_number, it.file, it.author, it.published);
    }
    let jei = items.iter().find(|i| i.project_id == "cf:238222").unwrap().clone();
    let jar = paths.game_dir(&forge.id).join("mods").join(&jei.file);

    // Huella: la nuestra contra la que publica CurseForge para ese archivo.
    let bytes = std::fs::read(&jar)?;
    let vs = cf::versions(&paths, &forge.id, "cf:238222", false).await?;
    println!("versiones para 1.20.1: {} · la instalada {}", vs.len(), jei.version_id);
    println!("huella nuestra: {}", cf::fingerprint(&bytes));

    // Bajar a una más vieja y ver que ofrece actualizar.
    let older = vs.iter().find(|v| v.id != jei.version_id && v.channel == "release").or(vs.get(1)).unwrap();
    cf::set_version(&paths, &forge.id, "cf:238222", None, &older.id, false).await?;
    println!("cambiado a {} → en disco: {:?}", older.version_number, std::fs::read_dir(paths.game_dir(&forge.id).join("mods"))?.flatten().map(|e| e.file_name()).collect::<Vec<_>>());
    let p = profiles::get(&paths, &forge.id)?;
    let ups = cf::check_updates(&paths, &p, &modrinth::list(&paths, &forge.id)).await?;
    println!("actualizaciones: {:?}", ups.iter().map(|u| (&u.project_id, &u.version_number, &u.channel)).collect::<Vec<_>>());

    // Adopt: registro vacío, todo tiene que volver por Modrinth o por huella de CurseForge.
    let reg = paths.instance_dir(&forge.id).join("content.json");
    std::fs::write(&reg, "[]")?;
    let n = modrinth::adopt(&modrinth::client(), &paths, &forge.id).await?;
    println!("adopt → {n}: {:?}", modrinth::list(&paths, &forge.id).iter().map(|i| (i.project_id.clone(), i.title.clone())).collect::<Vec<_>>());

    // Un data pack de CurseForge en un mundo.
    let dpp = cf::browse(&cache, "", "datapack", 0, &BrowseFilters { version: Some("1.20.1".into()), ..Default::default() }).await?;
    std::fs::create_dir_all(paths.game_dir(&forge.id).join("saves").join("Mundo"))?;
    for h in dpp.hits.iter().take(5) {
        match cf::install(&paths, &forge.id, &h.project_id, Some("Mundo")).await {
            Ok(g) => {
                println!("data pack {} en Mundo → {g:?}", h.title);
                break;
            }
            Err(e) => println!("data pack {} → {e:#}", h.title),
        }
    }

    // Un mod que el autor no deja bajar desde launchers.
    let pop = cf::browse(&cache, "", "mod", 0, &BrowseFilters::default()).await?;
    println!("abrir JEI en la web: {}", cf::website_of("cf:238222").await?);
    let _ = pop;
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
