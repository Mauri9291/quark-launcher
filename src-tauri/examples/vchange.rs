//! Plan (y con --apply, aplica) el cambio de versión de Minecraft de un perfil EXISTENTE.
//! cargo run --example vchange -- <perfil> <versión> [--apply]
use quark_lib::mc::{paths::Paths, vchange, version};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (id, to) = (args.first().expect("falta el perfil"), args.get(1).expect("falta la versión"));
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let http = quark_lib::mc::modrinth::client();
    let manifest = version::fetch_manifest(&http).await?;
    let t = std::time::Instant::now();
    let plan = vchange::plan(&http, &paths, id, to, &manifest).await?;
    println!("{} → {} ({}) · cargador {} {:?} → {:?} · Java {} (reset: {:?}) · {} mundos, {} MB · {:.1} s",
        plan.from_mc, plan.to_mc, if plan.downgrade { "bajada" } else { "subida" }, plan.loader, plan.loader_from, plan.loader_to,
        plan.java_needed, plan.java_reset, plan.worlds, plan.worlds_bytes / 1048576, t.elapsed().as_secs_f32());
    let show = |name: &str, l: &[vchange::Change]| {
        println!("\n{name} ({})", l.len());
        for c in l {
            println!("  {:<12} {:<36} {} → {} {}", c.kind, c.title, c.from, c.to.as_deref().unwrap_or("-"), c.reason.as_deref().unwrap_or(""));
        }
    };
    show("Se actualizan", &plan.update);
    show("Se reactivan", &plan.reenable);
    show("Apagados con versión nueva", &plan.updated_off);
    show("Puede que no anden", &plan.maybe_broken);
    show("Quedan desactivados", &plan.disable);
    println!("\nSin cambios: {}", plan.keep.len());
    if args.iter().any(|a| a == "--apply") {
        let t = std::time::Instant::now();
        vchange::apply(&http, &paths, &plan, &|stage, d, total| println!("  {stage} {d}/{total}")).await?;
        println!("Aplicado en {:.1} s", t.elapsed().as_secs_f32());
    }
    Ok(())
}
