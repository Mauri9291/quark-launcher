//! Iconos de perfil.
//!
//! - De Minecraft: texturas de ítems y bloques sacadas del `client.jar` de alguna versión ya
//!   instalada (Quark no reparte texturas de Mojang; las lee del juego del usuario). Se copian
//!   una vez a `cache/icons/<nombre>.png` (16×16, el primer cuadro si es animada).
//! - Propio: una imagen del usuario recortada al centro en cuadrado, `instances/<perfil>/icon.png`.
//!
//! En el perfil: `icon = "mc:<nombre>"`, `"custom:<n>"` (n cambia en cada subida, para la caché)
//! o nada (inicial del nombre).

use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use image::GenericImageView;

use super::paths::Paths;
use super::shots::safe;

/// Texturas que quedan bien solas en un cuadrado. Las que no existan en la versión instalada se saltean.
pub const MC_ICONS: &[&str] = &[
    // Ítems
    "diamond", "emerald", "gold_ingot", "iron_ingot", "netherite_ingot", "redstone", "lapis_lazuli", "amethyst_shard",
    "apple", "golden_apple", "bread", "cookie", "cake", "carrot", "golden_carrot", "melon_slice", "sweet_berries",
    "diamond_sword", "iron_sword", "netherite_sword", "diamond_pickaxe", "iron_pickaxe", "golden_pickaxe",
    "diamond_axe", "bow", "fishing_rod", "ender_pearl", "ender_eye", "blaze_rod", "blaze_powder",
    "nether_star", "totem_of_undying", "heart_of_the_sea", "nautilus_shell", "slime_ball", "magma_cream",
    "experience_bottle", "enchanted_book", "book", "writable_book", "map", "name_tag", "saddle",
    "firework_rocket", "music_disc_cat", "music_disc_pigstep", "egg", "feather", "bone", "honeycomb",
    "glow_ink_sac", "prismarine_shard", "echo_shard", "spyglass", "lead", "bucket", "water_bucket", "lava_bucket",
    "minecart", "elytra", "trident", "porkchop", "cooked_beef", "pufferfish", "tropical_fish",
    // Bloques
    "crafting_table_front", "furnace_front", "tnt_side", "bookshelf", "jack_o_lantern", "carved_pumpkin",
    "glowstone", "diamond_ore", "emerald_ore", "gold_ore", "ancient_debris_side", "obsidian", "crying_obsidian",
    "oak_log", "cherry_log", "cobblestone", "mossy_cobblestone", "bricks", "netherrack", "end_stone", "sand",
    "honeycomb_block", "slime_block", "beehive_front_honey", "note_block", "jukebox_side", "enchanting_table_top",
    "sea_lantern", "magma", "sculk", "amethyst_block", "copper_block", "melon_side", "hay_block_side",
];

fn cache_dir(paths: &Paths) -> PathBuf {
    paths.root.join("cache").join("icons")
}

static EXTRACT: Mutex<()> = Mutex::new(());

/// El `client.jar` más nuevo que haya en `versions/`.
fn newest_jar(paths: &Paths) -> Option<PathBuf> {
    let rd = std::fs::read_dir(paths.root.join("versions")).ok()?;
    rd.flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let jar = paths.client_jar(&id);
            let t = std::fs::metadata(&jar).ok()?.modified().ok()?;
            // Los jars de Fabric no tienen texturas; solo sirven los de Vanilla (pesan varios MB).
            (std::fs::metadata(&jar).ok()?.len() > 2_000_000).then_some((t, jar))
        })
        .max_by_key(|(t, _)| *t)
        .map(|(_, j)| j)
}

/// Copia los iconos del juego a la caché (una vez). Devuelve los que hay.
pub fn ensure_cache(paths: &Paths) -> Result<Vec<String>> {
    let _guard = EXTRACT.lock().unwrap_or_else(|e| e.into_inner());
    let dir = cache_dir(paths);
    let marker = dir.join(".ok");
    let done = std::fs::read_to_string(&marker).ok();
    let jar = newest_jar(paths);
    // Se rehace si apareció una versión más nueva (trae más texturas).
    if done.is_none() || jar.as_ref().is_some_and(|j| Some(j.to_string_lossy().into_owned()) != done) {
        let jar = jar.context("Todavía no hay ninguna versión de Minecraft descargada")?;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&jar)?)?;
        std::fs::create_dir_all(&dir)?;
        for name in MC_ICONS {
            let candidates = ["item", "items", "block", "blocks"].map(|d| format!("assets/minecraft/textures/{d}/{name}.png"));
            for c in candidates {
                let Ok(mut f) = zip.by_name(&c) else { continue };
                let mut bytes = Vec::new();
                f.read_to_end(&mut bytes)?;
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let (w, h) = img.dimensions();
                    // Animadas: tira vertical de cuadros; quedarse con el primero.
                    let img = if h > w { img.crop_imm(0, 0, w, w) } else { img };
                    let _ = img.save(dir.join(format!("{name}.png")));
                }
                break;
            }
        }
        std::fs::write(&marker, jar.to_string_lossy().as_bytes())?;
    }
    Ok(MC_ICONS.iter().filter(|n| dir.join(format!("{n}.png")).exists()).map(|n| n.to_string()).collect())
}

pub fn mc_icon(paths: &Paths, name: &str) -> Result<Vec<u8>> {
    if !MC_ICONS.contains(&name) {
        bail!("Icono desconocido");
    }
    let file = cache_dir(paths).join(format!("{name}.png"));
    if !file.exists() {
        ensure_cache(paths)?;
    }
    std::fs::read(&file).context("Icono no disponible en esta versión")
}

pub fn custom_file(paths: &Paths, profile: &str) -> Result<PathBuf> {
    Ok(paths.instance_dir(safe(profile)?).join("icon.png"))
}

pub fn custom_icon(paths: &Paths, profile: &str) -> Result<Vec<u8>> {
    std::fs::read(custom_file(paths, profile)?).context("El perfil no tiene imagen propia")
}

/// Imagen del usuario → cuadrado centrado de 256 px (pixel art chico se agranda sin suavizar).
pub fn save_custom(paths: &Paths, profile: &str, bytes: &[u8]) -> Result<()> {
    let img = image::load_from_memory(bytes).context("No se pudo leer la imagen (PNG o JPG)")?;
    let (w, h) = img.dimensions();
    let side = w.min(h);
    let sq = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let filter = if side <= 64 { image::imageops::FilterType::Nearest } else { image::imageops::FilterType::Lanczos3 };
    let out = if side == 256 { sq } else { sq.resize_exact(256, 256, filter) };
    out.save(custom_file(paths, profile)?).context("No se pudo guardar la imagen")?;
    Ok(())
}

/// Un icono de Minecraft al azar, evitando los que ya usan otros perfiles.
/// Si ya hay texturas copiadas, elige entre esas (así se ve seguro).
pub fn random_mc(paths: &Paths, used: &[String]) -> String {
    use rand::seq::IndexedRandom;
    let available = ensure_cache(paths).unwrap_or_default();
    let pool: Vec<String> = if available.is_empty() { MC_ICONS.iter().map(|s| s.to_string()).collect() } else { available };
    let free: Vec<&String> = pool.iter().filter(|n| !used.iter().any(|u| *u == format!("mc:{n}"))).collect();
    let pick = free.choose(&mut rand::rng()).copied().or_else(|| pool.choose(&mut rand::rng())).unwrap();
    format!("mc:{pick}")
}
