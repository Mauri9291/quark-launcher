//! Aspectos y API de skins con la cuenta activa (solo desarrollo).
//! Uso: cargo run --example skins                → lo puesto, capas y aspectos guardados (no cambia nada en Minecraft)
//!      cargo run --example skins -- --apply <id> → pone ese aspecto en Minecraft (¡cambia la skin de verdad!)

use quark_lib::{accounts, auth, skins};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark");
    let paths = quark_lib::mc::paths::Paths::new(root);
    let root = &paths.root;
    let client = quark_lib::mc::download::client();

    let f = accounts::load(root);
    let acc = accounts::active(&f).cloned().ok_or_else(|| anyhow::anyhow!("No hay cuenta activa"))?;
    eprintln!("Cuenta: {} ({})", acc.display_name(), acc.id);
    let ms = auth::refresh_microsoft(&client, &acc.id).await?;
    let (_, sess) = auth::chain(&client, &ms, &|_| {}).await?;
    let token = sess.ok_or_else(|| anyhow::anyhow!("La cuenta no está lista para jugar"))?.token;

    if let Some(i) = std::env::args().position(|a| a == "--apply") {
        let id = std::env::args().nth(i + 1).ok_or_else(|| anyhow::anyhow!("Falta el id del aspecto"))?;
        let r = skins::apply(&client, &token, root, &acc.id, &id).await?;
        eprintln!("Aplicado. Skin {} ({}), capa {:?}", &r.skin_sha1[..8], r.variant, r.cape_id);
        return Ok(());
    }

    let r = skins::remote(&client, &token, root, &acc.id).await?;
    eprintln!("Puesto: skin {} · {} · capa {:?}", &r.skin_sha1[..8], r.variant, r.cape_id);
    for c in &r.capes {
        eprintln!("  Capa: {} ({})", c.alias, c.id);
    }
    if let Some(a) = skins::import_unknown(root, &acc.id, &r)? {
        eprintln!("Guardado como aspecto nuevo: «{}»", a.name);
    }
    let all = skins::list(root, &acc.id);
    let used = skins::matching(&all, &r.skin_sha1, &r.variant, r.cape_id.as_deref()).map(|a| a.id.clone());
    for a in &all {
        eprintln!("  Aspecto {} «{}» · {} · capa {:?}{}", a.id, a.name, a.variant, a.cape_id, if used.as_deref() == Some(&a.id) { " · EN USO" } else { "" });
    }
    Ok(())
}
