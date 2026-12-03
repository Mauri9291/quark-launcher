//! Reparar a mano un perfil (desarrollo).
//! cargo run --example repair -- <perfil> <título=#número | título=versionId | título> ...
//!   título=#número / título=versionId → pone esa versión (aunque choque).
//!   título solo → la versión estable más nueva que ande con lo que hay (modo estricto).
use quark_lib::mc::{modrinth, paths::Paths};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let id = &a[0];
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let mr = modrinth::client();
    let find = |title: &str| modrinth::list(&paths, id).into_iter().find(|i| i.title == title);

    for arg in &a[1..] {
        let (title, target) = match arg.split_once('=') {
            Some((t, v)) => (t, Some(v)),
            None => (arg.as_str(), None),
        };
        let Some(it) = find(title) else {
            println!("NO ESTÁ: {title}");
            continue;
        };
        match target {
            Some(v) => {
                let vid = match v.strip_prefix('#') {
                    Some(num) => {
                        let all = modrinth::versions(&mr, &paths, id, &it.project_id, true).await?;
                        match all.into_iter().find(|x| x.version_number == num) {
                            Some(x) => x.id,
                            None => {
                                println!("NO HAY: {title} {num}");
                                continue;
                            }
                        }
                    }
                    None => v.to_string(),
                };
                let r = modrinth::set_version(&mr, &paths, id, &it.project_id, it.world.as_deref(), &vid, false).await?;
                println!("{title}: {} → {}{}", it.version_number, find(title).unwrap().version_number, r.warning.map(|w| format!("  (aviso: {w})")).unwrap_or_default());
            }
            None => {
                let opts = modrinth::versions(&mr, &paths, id, &it.project_id, false).await?;
                let mut done = false;
                for v in opts.iter().filter(|v| v.channel == "release" && v.id != it.version_id) {
                    if modrinth::set_version(&mr, &paths, id, &it.project_id, it.world.as_deref(), &v.id, true).await.is_ok() {
                        println!("{title}: {} → {}", it.version_number, v.version_number);
                        done = true;
                        break;
                    }
                }
                if !done {
                    println!("{title}: ninguna versión estable anda");
                }
            }
        }
    }
    Ok(())
}
