//! Explorar sin perfil: busca con filtros y muestra con qué versiones/cargadores anda el primero.
//! No toca nada. cargo run --example explore
use quark_lib::mc::modrinth::{self, BrowseFilters, Cache};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = quark_lib::mc::download::client();
    let cache = tokio::sync::Mutex::new(Cache::default());
    for (kind, f) in [
        ("mod", BrowseFilters { categories: vec!["magic".into()], version: Some("1.20.1".into()), loader: Some("forge".into()) }),
        ("mod", BrowseFilters { loader: Some("quilt".into()), version: Some("1.21.1".into()), ..Default::default() }),
        ("resourcepack", BrowseFilters { categories: vec!["32x".into()], ..Default::default() }),
        ("shader", BrowseFilters { categories: vec!["potato".into()], ..Default::default() }),
    ] {
        let page = modrinth::browse(&client, &cache, "", kind, 0, &f).await?;
        let first = &page.hits[0];
        let c = modrinth::compat(&client, &cache, &first.project_id).await?;
        let mut keys: Vec<_> = c.iter().map(|(k, v)| format!("{k}:{}", v.len())).collect();
        keys.sort();
        println!("{kind} {:?} → {} resultados; 1.º {} · {:?}", f.categories, page.total, first.title, keys);
    }
    Ok(())
}
