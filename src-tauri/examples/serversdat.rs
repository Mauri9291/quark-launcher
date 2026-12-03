//! Lee un servers.dat real sin tocarlo: lo copia a una carpeta temporal, lo lista, lo reescribe y
//! comprueba que quedó igual byte a byte. cargo run --example serversdat -- <ruta a servers.dat>
use quark_lib::mc::{nbt, paths::Paths, servers};

fn main() -> anyhow::Result<()> {
    let src = std::env::args().nth(1).expect("ruta a servers.dat");
    let bytes = std::fs::read(&src)?;
    let (name, root) = nbt::read(&bytes)?;
    println!("igual al reescribir: {}", nbt::write(&name, &root) == bytes);
    let dir = std::env::temp_dir().join(format!("quark-sdat-{}", std::process::id()));
    let paths = Paths::new(dir.clone());
    std::fs::create_dir_all(paths.game_dir("p"))?;
    std::fs::write(paths.game_dir("p").join("servers.dat"), &bytes)?;
    for s in servers::list(&paths, "p")? {
        println!("  {} · {} · ícono {}", s.name, s.address, s.icon.map(|i| i.len()).unwrap_or(0));
    }
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}
