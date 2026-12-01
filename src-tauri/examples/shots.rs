//! Prueba (solo desarrollo) de capturas: lista y miniaturas con una imagen generada.
use quark_lib::mc::{paths::Paths, profiles, shots};

fn main() -> anyhow::Result<()> {
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let p = profiles::create(&paths, "prueba capturas", "1.21.10", "vanilla", None)?;
    let r = (|| {
        let dir = paths.game_dir(&p.id).join("screenshots");
        std::fs::create_dir_all(&dir)?;
        let img = image::RgbImage::from_fn(1920, 1080, |x, y| image::Rgb([(x / 8) as u8, (y / 5) as u8, 140]));
        img.save(dir.join("2026-12-01_10.00.00.png"))?;
        std::thread::sleep(std::time::Duration::from_millis(20));
        img.save(dir.join("2026-12-01_10.05 con espacio.png"))?;

        let list = shots::list(&paths, &p.id)?;
        println!("Capturas: {:?}", list.iter().map(|s| &s.name).collect::<Vec<_>>());
        let t0 = std::time::Instant::now();
        let thumb = shots::thumbnail(&paths, &p.id, &list[0].name)?;
        let first = t0.elapsed();
        let t1 = std::time::Instant::now();
        let again = shots::thumbnail(&paths, &p.id, &list[0].name)?;
        let dims = image::load_from_memory(&thumb)?;
        println!(
            "Miniatura: {} KB, {}x{}, primera vez {:?}, de caché {:?} (iguales: {})",
            thumb.len() / 1024, dims.width(), dims.height(), first, t1.elapsed(), thumb == again
        );
        let (orig, mime) = shots::original(&paths, &p.id, &list[1].name)?;
        println!("Original: {} KB {mime}", orig.len() / 1024);
        println!("Nombre peligroso rechazado: {}", shots::original(&paths, &p.id, "../quark.json").is_err());
        anyhow::Ok(())
    })();
    profiles::delete(&paths, &p.id)?;
    let _ = std::fs::remove_dir_all(paths.root.join("cache").join("thumbs").join(&p.id));
    println!("RESULTADO: {}", if r.is_ok() { "OK".to_string() } else { format!("FALLÓ {:?}", r.err()) });
    Ok(())
}
