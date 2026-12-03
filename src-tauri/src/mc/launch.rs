//! Armar la línea de comandos del juego a partir del JSON de la versión.

use std::path::PathBuf;

use md5::{Digest, Md5};
use serde_json::Value;

use super::install::Prepared;
use super::paths::Paths;
use super::profiles::Profile;
use super::version::rules_allow;

/// Datos de la cuenta con la que se lanza.
#[derive(Debug, Clone)]
pub struct Auth {
    pub name: String,
    pub uuid: String,
    pub token: String,
    pub xuid: String,
    pub user_type: String,
    pub client_id: String,
}

impl Auth {
    /// SOLO DESARROLLO: perfil sin cuenta para probar descargas y lanzamiento mientras Mojang
    /// aprueba la app. Se juega en un mundo de un jugador; el multijugador queda desactivado.
    /// No existe en el build que se distribuye (ver `commands::launch_profile`).
    pub fn offline_dev(name: &str) -> Self {
        let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
        h[6] = (h[6] & 0x0f) | 0x30; // UUID v3
        h[8] = (h[8] & 0x3f) | 0x80;
        Self {
            name: name.into(),
            uuid: hex::encode(h),
            token: "0".into(),
            xuid: "0".into(),
            user_type: "legacy".into(),
            client_id: String::new(),
        }
    }
}

/// Perfiles de arranque de Java (`Profile::java_preset`). Todos andan con cualquier PC y con
/// los tres Java de Mojang (8, 21 y 25; probados con `java -version`).
pub const JAVA_PRESETS: [&str; 3] = ["basic", "balanced", "optimized"];

/// Flags de memoria y GC según el perfil de arranque.
/// - `basic`: solo memoria (para descartar problemas o armar todo a mano).
/// - `balanced`: los del launcher oficial (por defecto).
/// - `optimized`: G1 afinado para pausas cortas (flags de Aikar adaptados al cliente: sin
///   `AlwaysPreTouch`, que con poca RAM hace lento el arranque). Arranca con la mitad de la RAM.
fn memory_flags(ram_mb: u32, preset: &str) -> Vec<String> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match preset {
        "basic" => vec![format!("-Xmx{ram_mb}M"), "-Xms512M".into()],
        "optimized" => {
            let mut v = vec![format!("-Xmx{ram_mb}M"), format!("-Xms{}M", (ram_mb / 2).max(512))];
            v.extend(s(&[
                "-XX:+UnlockExperimentalVMOptions",
                "-XX:+UseG1GC",
                "-XX:+ParallelRefProcEnabled",
                "-XX:MaxGCPauseMillis=50",
                "-XX:+DisableExplicitGC",
                "-XX:G1NewSizePercent=30",
                "-XX:G1MaxNewSizePercent=40",
                "-XX:G1HeapRegionSize=8M",
                "-XX:G1ReservePercent=20",
                "-XX:G1HeapWastePercent=5",
                "-XX:G1MixedGCCountTarget=4",
                "-XX:InitiatingHeapOccupancyPercent=15",
                "-XX:G1MixedGCLiveThresholdPercent=90",
                "-XX:SurvivorRatio=32",
                "-XX:MaxTenuringThreshold=1",
                "-XX:+PerfDisableSharedMem",
            ]));
            v
        }
        _ => {
            let mut v = vec![format!("-Xmx{ram_mb}M"), "-Xms512M".into()];
            v.extend(s(&[
                "-XX:+UnlockExperimentalVMOptions",
                "-XX:+UseG1GC",
                "-XX:G1NewSizePercent=20",
                "-XX:G1ReservePercent=20",
                "-XX:MaxGCPauseMillis=50",
                "-XX:G1HeapRegionSize=32M",
            ]));
            v
        }
    }
}

/// Parte los argumentos propios como una línea de comandos: espacios separan, las comillas
/// dobles agrupan (`-Dalgo="con espacios"`).
pub fn split_args(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

/// Argumentos que romperían el arranque: no van, o los arma Quark.
pub fn check_args(line: &str) -> Result<(), String> {
    for a in split_args(line) {
        if !a.starts_with('-') {
            return Err(format!("«{a}» no es un argumento de Java (tienen que empezar con -)"));
        }
        if matches!(a.as_str(), "-cp" | "-classpath" | "--class-path" | "-jar") {
            return Err(format!("«{a}» lo arma Quark: no se puede cambiar"));
        }
    }
    Ok(())
}

/// ¿Elige un recolector (`-XX:+UseZGC`, `-XX:+UseShenandoahGC`…)? Dos a la vez y Java no arranca.
fn picks_gc(a: &str) -> bool {
    a.starts_with("-XX:+Use") && a.ends_with("GC")
}

/// Flags de Java del perfil: los del perfil de arranque más los propios (que van después, así
/// pisan a los anteriores). Si los propios eligen recolector, del perfil quedan solo los de memoria.
pub fn java_flags(profile: &Profile) -> Vec<String> {
    let extra = split_args(&profile.java_args);
    let preset = if extra.iter().any(|a| picks_gc(a)) { "basic" } else { profile.java_preset.as_str() };
    let mut v = memory_flags(profile.ram_mb, preset);
    v.extend(extra);
    v
}

/// Lista de argumentos nueva (1.13+): strings o `{ rules, value }` con value string o lista.
fn collect_args(list: &Value, out: &mut Vec<String>) {
    let Some(items) = list.as_array() else { return };
    for item in items {
        match item {
            Value::String(s) => out.push(s.clone()),
            Value::Object(_) => {
                if !rules_allow(item.get("rules")) {
                    continue;
                }
                match &item["value"] {
                    Value::String(s) => out.push(s.clone()),
                    Value::Array(a) => out.extend(a.iter().filter_map(|x| x.as_str().map(String::from))),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

pub struct Command {
    pub java: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
}

const OUTPUT_UTF8: &[&str] = &["-Dstdout.encoding=UTF-8", "-Dstderr.encoding=UTF-8", "-Dsun.stdout.encoding=UTF-8", "-Dsun.stderr.encoding=UTF-8"];

pub fn build(paths: &Paths, profile: &Profile, prep: &Prepared, auth: &Auth) -> Command {
    let v = &prep.version;
    let game_dir = paths.game_dir(&profile.id);
    let classpath = prep.classpath.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join(";");
    let s = |p: &PathBuf| p.to_string_lossy().into_owned();

    let vars: Vec<(&str, String)> = vec![
        ("auth_player_name", auth.name.clone()),
        ("version_name", profile.mc_version.clone()),
        ("game_directory", s(&game_dir)),
        ("assets_root", s(&prep.assets_root)),
        ("game_assets", s(&prep.game_assets)),
        ("assets_index_name", prep.assets_index.clone()),
        ("auth_uuid", auth.uuid.clone()),
        ("auth_access_token", auth.token.clone()),
        ("auth_session", auth.token.clone()),
        ("auth_xuid", auth.xuid.clone()),
        ("clientid", auth.client_id.clone()),
        ("user_type", auth.user_type.clone()),
        ("user_properties", "{}".into()),
        ("version_type", v["type"].as_str().unwrap_or("release").into()),
        ("natives_directory", s(&prep.natives_dir)),
        ("launcher_name", "Quark".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
        ("classpath", classpath),
        ("classpath_separator", ";".into()),
        ("library_directory", s(&paths.libraries())),
    ];
    let fill = |arg: &str| {
        let mut a = arg.to_string();
        for (k, val) in &vars {
            a = a.replace(&format!("${{{k}}}"), val);
        }
        a
    };

    let mut jvm = Vec::new();
    let mut game = Vec::new();
    if v.get("arguments").is_some() {
        collect_args(&v["arguments"]["jvm"], &mut jvm);
        collect_args(&v["arguments"]["game"], &mut game);
    }
    if jvm.is_empty() {
        jvm = vec!["-Djava.library.path=${natives_directory}".into(), "-cp".into(), "${classpath}".into()];
    }
    if game.is_empty() {
        if let Some(legacy) = v["minecraftArguments"].as_str() {
            game = legacy.split_whitespace().map(String::from).collect();
        }
    }

    // Salida de Java en UTF-8 (Quark la lee como UTF-8): sin esto, en Windows sale en Cp1252 y
    // los acentos o el "©" de algunos mods llegaban rotos al registro. stdout.encoding es de
    // Java 18+; sun.* lo respetan las anteriores. Van primero para que los argumentos propios
    // del perfil puedan pisarlos.
    let mut args = OUTPUT_UTF8.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    args.extend(java_flags(profile));
    if let Some(l) = &prep.logging_arg {
        args.push(l.clone());
    }
    args.extend(jvm.iter().map(|a| fill(a)));
    args.push(v["mainClass"].as_str().unwrap_or("net.minecraft.client.main.Main").into());
    args.extend(game.iter().map(|a| fill(a)));

    Command { java: prep.java.clone(), args, cwd: game_dir }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(preset: &str, args: &str) -> Profile {
        let mut p: Profile = serde_json::from_value(serde_json::json!({
            "id": "x", "name": "x", "mcVersion": "1.21.10", "loader": "vanilla", "hue": 0, "ramMb": 6144, "createdAt": 0
        }))
        .unwrap();
        p.java_preset = preset.into();
        p.java_args = args.into();
        p
    }

    #[test]
    fn perfil_viejo_queda_equilibrado() {
        let p = profile("balanced", "");
        assert_eq!(p.java_preset, "balanced");
        let f = java_flags(&p);
        assert_eq!(f[0], "-Xmx6144M");
        assert!(f.contains(&"-XX:G1HeapRegionSize=32M".to_string()));
    }

    #[test]
    fn optimizado_arranca_con_la_mitad() {
        let f = java_flags(&profile("optimized", ""));
        assert!(f.contains(&"-Xms3072M".to_string()));
        assert!(f.contains(&"-XX:+ParallelRefProcEnabled".to_string()));
    }

    #[test]
    fn propios_van_al_final_y_respetan_comillas() {
        let f = java_flags(&profile("basic", r#"-Dfoo="a b" -XX:+UseStringDeduplication"#));
        assert_eq!(&f[f.len() - 2..], ["-Dfoo=a b", "-XX:+UseStringDeduplication"]);
    }

    #[test]
    fn otro_gc_saca_el_del_perfil() {
        let f = java_flags(&profile("optimized", "-XX:+UseZGC -XX:+ZGenerational"));
        assert!(!f.iter().any(|a| a == "-XX:+UseG1GC"));
        assert!(f.contains(&"-XX:+UseZGC".to_string()));
        assert_eq!(f[0], "-Xmx6144M");
    }

    #[test]
    fn rechaza_lo_que_rompe() {
        assert!(check_args("-XX:+UseZGC -Dx=1").is_ok());
        assert!(check_args("").is_ok());
        assert!(check_args("Xmx4G").is_err());
        assert!(check_args("-cp algo.jar").is_err());
    }
}
