//! Lista versiones de un mod instalado en un perfil existente:
//! cargo run --example vers -- <perfil> <proyecto o título>
use quark_lib::mc::{modrinth, paths::Paths};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let mr = modrinth::client();
    let project = modrinth::list(&paths, &a[0]).into_iter().find(|i| i.title == a[1]).map(|i| i.project_id).unwrap_or_else(|| a[1].clone());
    let v = modrinth::versions(&mr, &paths, &a[0], &project, false).await?;
    for x in &v {
        println!("{} · {} · {}", x.version_number, x.channel, x.date);
    }
    Ok(())
}
