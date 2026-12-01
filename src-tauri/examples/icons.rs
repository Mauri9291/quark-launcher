//! Prueba (solo desarrollo) de iconos: texturas del jar, colores de perfiles nuevos e imagen propia.
use quark_lib::mc::{icons, paths::Paths, profiles};

fn main() -> anyhow::Result<()> {
    let paths = Paths::new(std::path::PathBuf::from(std::env::var("APPDATA")?).join("com.mauri.quark"));
    let t = std::time::Instant::now();
    let list = icons::ensure_cache(&paths)?;
    println!("Texturas: {} de {} en {:?}", list.len(), icons::MC_ICONS.len(), t.elapsed());
    let missing: Vec<_> = icons::MC_ICONS.iter().filter(|n| !list.iter().any(|l| l == *n)).collect();
    println!("Faltan: {missing:?}");
    let png = icons::mc_icon(&paths, &list[0])?;
    let img = image::load_from_memory(&png)?;
    println!("{}: {}x{}", list[0], img.width(), img.height());

    let a = profiles::create(&paths, "prueba color", "26.3", "vanilla", None)?;
    let b = profiles::create(&paths, "prueba color", "26.3", "vanilla", None)?;
    let used: Vec<u16> = profiles::list(&paths).iter().map(|p| p.hue).collect();
    println!("Perfiles nuevos: {} hue {} icono {:?} · {} hue {} icono {:?} · todos: {used:?}", a.id, a.hue, a.icon, b.id, b.hue, b.icon);
    let big = image::RgbImage::from_fn(1200, 600, |x, _| image::Rgb([(x / 5) as u8, 80, 200]));
    let mut bytes = Vec::new();
    big.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)?;
    icons::save_custom(&paths, &a.id, &bytes)?;
    let c = image::load_from_memory(&icons::custom_icon(&paths, &a.id)?)?;
    println!("Imagen propia: {}x{}", c.width(), c.height());
    profiles::delete(&paths, &a.id)?;
    profiles::delete(&paths, &b.id)?;
    Ok(())
}
