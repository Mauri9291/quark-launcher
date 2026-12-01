//! Javas: detecta los de la PC, baja distribuciones y las prueba con `java -version`.
//! cargo run --example jdk -- [fuente:versión ...]   (p. ej. temurin:21 zulu:8; graalvm:25 solo consulta)
use std::sync::Arc;

use quark_lib::mc::{jdks, paths::Paths};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    println!("Detectados en la PC:");
    for f in jdks::detect() {
        println!("  Java {:>2} · {} · {} · {}", f.major, f.version, f.vendor, f.path);
    }
    for arg in std::env::args().skip(1) {
        let (src, major) = arg.split_once(':').expect("fuente:versión");
        let major: u32 = major.parse()?;
        let t = std::time::Instant::now();
        let exe = jdks::ensure(&paths, src, major, Arc::new(|_| {})).await?;
        let info = jdks::inspect(&exe).expect("no se pudo leer el Java bajado");
        let out = std::process::Command::new(&exe).args(["-XX:+UseG1GC", "-XX:+ParallelRefProcEnabled", "-Xmx512M", "-version"]).output()?;
        let first = String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or_default().to_string();
        println!("{src}:{major} → {} ({}) en {:?} · ok={} · {first}", info.version, info.vendor, t.elapsed(), out.status.success());
    }
    Ok(())
}
