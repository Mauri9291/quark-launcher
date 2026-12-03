//! Data packs de punta a punta contra Modrinth, en una carpeta temporal (no toca los datos de Quark):
//! busca, instala uno puro en un mundo, uno que también sale como mod (como mod y como data pack),
//! comprueba actualizaciones y que `adopt` reconozca un data pack copiado a mano a otro mundo.
//! cargo run --example datapack
use quark_lib::mc::modrinth::{self, BrowseFilters, Cache};
use quark_lib::mc::{paths::Paths, profiles};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = modrinth::client();
    let cache = tokio::sync::Mutex::new(Cache::default());
    let root = std::env::temp_dir().join(format!("quark-datapack-{}", profiles::now_ms()));
    let paths = Paths::new(root.clone());

    let f = BrowseFilters { version: Some("1.21.1".into()), ..Default::default() };
    let mut hits = Vec::new();
    for offset in (0..100).step_by(20) {
        let page = modrinth::browse(&client, &cache, "", "datapack", offset, &f).await?;
        if offset == 0 {
            println!("data packs para 1.21.1: {}", page.total);
        }
        hits.extend(page.hits);
    }
    // Modrinth dice "mod" en todos: el puro es el que solo se publica para el cargador "datapack".
    let (mut pure, mut hybrid) = (None, None);
    for h in &hits {
        let c = modrinth::compat(&client, &cache, &h.project_id).await?;
        let only_dp = c.keys().all(|k| k == "datapack");
        let dp_ok = c.get("datapack").is_some_and(|v| v.iter().any(|g| g == "1.21.1"));
        let fabric_ok = c.get("fabric").is_some_and(|v| v.iter().any(|g| g == "1.21.1"));
        if only_dp && dp_ok && pure.is_none() {
            pure = Some(h);
        } else if dp_ok && fabric_ok && hybrid.is_none() {
            hybrid = Some(h);
        }
        if pure.is_some() && hybrid.is_some() {
            break;
        }
    }
    let (pure, hybrid) = (pure.expect("un data pack puro"), hybrid.expect("uno que también sale como mod"));
    println!("puro: {} · híbrido: {}", pure.title, hybrid.title);

    let vanilla = profiles::create(&paths, "Vanilla", "1.21.1", "vanilla", None)?;
    let fabric = profiles::create(&paths, "Fabric", "1.21.1", "fabric", None)?;
    for p in [&vanilla, &fabric] {
        for w in ["Mundo A", "Mundo B"] {
            std::fs::create_dir_all(paths.game_dir(&p.id).join("saves").join(w))?;
        }
    }

    let ls = |d: &std::path::Path| std::fs::read_dir(d).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>()).unwrap_or_default();
    let world_dir = |pid: &str, w: &str| paths.game_dir(pid).join("saves").join(w).join("datapacks");

    // Sin mundo, un data pack puro no tiene dónde ir.
    let e = modrinth::install(&client, &paths, &vanilla.id, &pure.project_id, None).await.unwrap_err();
    println!("puro sin mundo → {e:#}");

    // En Vanilla, si necesita un mod, falla y no queda nada a medias.
    match modrinth::install(&client, &paths, &vanilla.id, &pure.project_id, Some("Mundo A")).await {
        Ok(got) => println!("puro en Vanilla/Mundo A → {got:?}"),
        Err(e) => println!("puro en Vanilla/Mundo A → {e:#} · registro {} · disco {:?}", modrinth::list(&paths, &vanilla.id).len(), ls(&world_dir(&vanilla.id, "Mundo A"))),
    }
    let got = modrinth::install(&client, &paths, &fabric.id, &pure.project_id, Some("Mundo A")).await?;
    println!("puro en Fabric/Mundo A → {got:?}");
    let got = modrinth::install(&client, &paths, &vanilla.id, &hybrid.project_id, Some("Mundo A")).await?;
    println!("híbrido en Vanilla/Mundo A → {got:?}");
    let got = modrinth::install(&client, &paths, &fabric.id, &hybrid.project_id, None).await?;
    println!("híbrido en Fabric, sin mundo → {got:?}");

    for p in [&vanilla, &fabric] {
        for it in modrinth::list(&paths, &p.id) {
            println!("  {} · {} · {} · mundo {:?} · {}", p.name, it.kind, it.title, it.world, it.file);
        }
    }
    let dp = world_dir(&fabric.id, "Mundo A");
    println!("en disco (Fabric/Mundo A): {:?}", ls(&dp));

    // Apagar y prender.
    modrinth::toggle(&paths, &fabric.id, &pure.project_id, Some("Mundo A"), false)?;
    println!("apagado: {:?}", ls(&dp));
    modrinth::toggle(&paths, &fabric.id, &pure.project_id, Some("Mundo A"), true)?;

    let (ups, complete) = modrinth::check_updates(&client, &paths, &vanilla.id).await?;
    println!("actualizaciones en Vanilla: {} (completo: {complete})", ups.len());
    let vs = modrinth::versions(&client, &paths, &vanilla.id, &hybrid.project_id, false).await?;
    println!("versiones del híbrido como data pack: {}", vs.len());

    // Copiado a mano a otro mundo: adopt lo reconoce.
    let file = modrinth::list(&paths, &vanilla.id).into_iter().find(|i| i.project_id == hybrid.project_id).unwrap().file;
    let dest = world_dir(&fabric.id, "Mundo B");
    std::fs::create_dir_all(&dest)?;
    std::fs::copy(world_dir(&vanilla.id, "Mundo A").join(&file), dest.join(&file))?;
    let reg = paths.instance_dir(&fabric.id).join("content.json");
    let keep = std::fs::read(&reg)?;
    std::fs::write(&reg, "[]")?;
    let n = modrinth::adopt(&client, &paths, &fabric.id).await?;
    let adopted: Vec<_> = modrinth::list(&paths, &fabric.id).into_iter().map(|i| (i.kind, i.world, i.file)).collect();
    println!("adopt (registro vacío) → {n}: {adopted:?}");
    std::fs::write(&reg, keep)?;

    modrinth::remove(&paths, &fabric.id, &pure.project_id, Some("Mundo A"))?;
    println!("después de quitar: {:?}", ls(&dp));
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
