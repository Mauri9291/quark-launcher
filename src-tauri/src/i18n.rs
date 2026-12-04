//! Idioma de los textos que arma el backend (errores, avisos, líneas `[Quark]` del registro).
//!
//! Dos formas:
//! - `tr("Hola", "Hello")` donde se arma un texto nuevo.
//! - `localize(texto)` en el borde (errores de comandos, estado del juego, registro): traduce los
//!   mensajes en español de la tabla `TABLE`. Así los ~150 mensajes de error no se tocan uno por uno
//!   y siguen siendo la fuente en castellano. Los `{…}` de la tabla son las partes variables
//!   (rutas, versiones, nombres); se pasan tal cual, traducidas a su vez si son otro mensaje.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use regex::Regex;

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// es · en
pub fn set(lang: &str) {
    ENGLISH.store(lang == "en", Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// El texto en el idioma elegido.
pub fn tr(es: &str, en: &str) -> String {
    if is_english() { en } else { es }.to_string()
}

/// Idioma para la primera vez: el de Windows ("es-AR" → es; cualquier otro → en).
pub fn from_locale(locale: &str) -> &'static str {
    if locale.to_ascii_lowercase().starts_with("es") { "es" } else { "en" }
}

pub fn system_language() -> &'static str {
    from_locale(&sys_locale::get_locale().unwrap_or_default())
}

/// Mensajes del backend: español (como está en el código) → inglés. Mismo orden de `{…}`.
const TABLE: &[(&str, &str)] = &[
    // Cambio de versión
    ("Este perfil es un modpack: la versión la define el pack", "This profile is a modpack: the pack decides the version"),
    ("El perfil ya está en Minecraft {}", "The profile is already on Minecraft {}"),
    ("No existe la versión {}", "Version {} doesn't exist"),
    ("El perfil cambió, volvé a revisar", "The profile changed, check again"),
    ("No se pudo mover {}", "Couldn't move {}"),
    ("No se pudo volver atrás {}", "Couldn't undo {}"),
    ("y no se pudo volver atrás: {}", "and it couldn't be undone: {}"),
    ("sin versión para {}", "no version for {}"),
    ("no declara versión", "doesn't declare a version"),
    ("necesita {}", "needs {}"),
    ("el autor no deja bajarlo desde launchers", "the author doesn't allow launcher downloads"),
    ("antes de pasar a {}", "before moving to {}"),
    ("No se pudo terminar el cambio: {}", "Couldn't finish the change: {}"),
    // Copias de mundos
    ("No existe el mundo {}", "The world {} doesn't exist"),
    ("No se pudo copiar el mundo {}", "Couldn't copy the world {}"),
    ("No se encontró la copia", "The backup wasn't found"),
    ("No se pudo restaurar la copia", "Couldn't restore the backup"),
    // Cuentas y login
    ("No se pudo abrir el Administrador de credenciales", "Couldn't open the Credential Manager"),
    ("No se pudo guardar la sesión en el Administrador de credenciales", "Couldn't save the session in the Credential Manager"),
    ("No se pudo leer la sesión del Administrador de credenciales", "Couldn't read the session from the Credential Manager"),
    ("No se pudo borrar la sesión del Administrador de credenciales", "Couldn't delete the session from the Credential Manager"),
    ("No se pudo leer la sesión vieja del Administrador de credenciales", "Couldn't read the old session from the Credential Manager"),
    ("Cancelaste el inicio de sesión en Microsoft", "You cancelled the Microsoft sign-in"),
    ("Microsoft rechazó el inicio de sesión: {}", "Microsoft rejected the sign-in: {}"),
    ("La respuesta de Microsoft no corresponde a este inicio de sesión", "Microsoft's answer doesn't match this sign-in"),
    ("No hay conexión con Microsoft", "No connection to Microsoft"),
    ("Microsoft respondió {}: {}", "Microsoft answered {}: {}"),
    ("No se pudo abrir un puerto local", "Couldn't open a local port"),
    ("No se pudo abrir el navegador", "Couldn't open the browser"),
    ("Pasaron 5 minutos sin respuesta del navegador", "5 minutes passed with no answer from the browser"),
    ("Inicio de sesión cancelado", "Sign-in cancelled"),
    ("Iniciá sesión con tu cuenta de Microsoft para jugar", "Sign in with your Microsoft account to play"),
    ("Iniciá sesión con tu cuenta de Microsoft", "Sign in with your Microsoft account"),
    ("La sesión de Microsoft venció: volvé a iniciar sesión", "The Microsoft session expired: sign in again"),
    ("Xbox rechazó la cuenta (XErr {})", "Xbox rejected the account (XErr {})"),
    ("No hay conexión con Xbox Live", "No connection to Xbox Live"),
    ("Xbox Live respondió {}", "Xbox Live answered {}"),
    ("No hay conexión con Minecraft Services", "No connection to Minecraft Services"),
    ("Minecraft Services pidió esperar un rato (demasiados intentos)", "Minecraft Services asked to wait a while (too many attempts)"),
    ("Minecraft Services respondió {}", "Minecraft Services answered {}"),
    ("Mojang todavía no aprobó a Quark para usar la API de Minecraft", "Mojang hasn't approved Quark to use the Minecraft API yet"),
    ("La cuenta {} no tiene Minecraft: Java Edition", "The account {} doesn't own Minecraft: Java Edition"),
    ("No existe esa cuenta", "That account doesn't exist"),
    // Perfiles y ajustes
    ("El cargador «{}» todavía no está disponible", "The «{}» loader isn't available yet"),
    ("Origen de Java desconocido: {}", "Unknown Java source: {}"),
    ("No hay un Java que funcione en «{}» (tiene que ser la ruta a java.exe)", "There's no working Java at «{}» (it has to be the path to java.exe)"),
    ("Perfil de Java desconocido: {}", "Unknown Java preset: {}"),
    ("Ajustes inválidos: {}", "Invalid settings: {}"),
    ("Ajustes inválidos", "Invalid settings"),
    ("Ajuste desconocido: {}", "Unknown setting: {}"),
    ("Opción desconocida: {}", "Unknown option: {}"),
    ("Idioma desconocido: {}", "Unknown language: {}"),
    ("Icono inválido", "Invalid icon"),
    ("Id inválido", "Invalid id"),
    ("Link inválido", "Invalid link"),
    ("Volvé a elegir el archivo del modpack", "Pick the modpack file again"),
    ("Imagen dañada", "Damaged image"),
    ("El archivo está dañado", "The file is damaged"),
    ("La imagen pesa más de 20 MB", "The image is over 20 MB"),
    ("El perfil está en uso: cerrá el juego primero", "The profile is in use: close the game first"),
    ("Ese perfil ya está instalando o jugando", "That profile is already installing or playing"),
    ("Esperá a que termine lo que se está instalando o jugando.", "Wait until what's installing or playing finishes."),
    ("Esperá a que termine la instalación o cerrá el juego para cambiar el contenido", "Wait for the install to finish or close the game to change the content"),
    ("Esa versión no es de este modpack", "That version isn't from this modpack"),
    ("No existe el perfil «{}»", "The profile «{}» doesn't exist"),
    ("El perfil necesita un nombre", "The profile needs a name"),
    ("«{}» no terminó de instalarse. Borralo y volvé a crearlo desde Nuevo perfil.", "«{}» didn't finish installing. Delete it and create it again from New profile."),
    ("Ese perfil ya no está en el otro launcher", "That profile is no longer in the other launcher"),
    ("Quark no soporta el cargador «{}»", "Quark doesn't support the «{}» loader"),
    ("No se encontró la carpeta {}", "Folder not found: {}"),
    ("No se pudo leer {}", "Couldn't read {}"),
    ("No se pudo copiar {}", "Couldn't copy {}"),
    (" · No se pudo borrar el perfil a medio importar: borralo desde sus ajustes.", " · Couldn't delete the half-imported profile: delete it from its settings."),
    ("Id de perfil inválido", "Invalid profile id"),
    ("No se pudo borrar {}", "Couldn't delete {}"),
    ("Falta {}", "Missing {}"),
    ("No existe {}", "{} doesn't exist"),
    ("El índice del modpack está dañado", "The modpack index is damaged"),
    ("{}: ninguna versión para {} anda con tus mods ({}). Cambiá ese mod a otra versión desde Contenido.", "{}: no version for {} works with your mods ({}). Switch that mod to another version from Content."),
    ("«{}» no es un argumento de Java (tienen que empezar con -)", "«{}» isn't a Java argument (they have to start with -)"),
    ("«{}» lo arma Quark: no se puede cambiar", "«{}» is set by Quark: it can't be changed"),
    // Instalación, Java y cargadores
    ("No se pudo bajar {}", "Couldn't download {}"),
    ("SHA-1 distinto ({} en vez de {})", "SHA-1 mismatch ({} instead of {})"),
    ("No se pudo leer la lista de versiones de Mojang", "Couldn't read Mojang's version list"),
    ("Mojang no tiene la versión {}", "Mojang doesn't have version {}"),
    ("Manifest de Mojang sin versiones", "Mojang manifest without versions"),
    ("La versión no trae assetIndex", "The version has no assetIndex"),
    ("La versión no trae el jar del cliente", "The version has no client jar"),
    ("El perfil no tiene versión de {}", "The profile has no {} version"),
    ("No se pudo bajar Fabric {}: {}", "Couldn't download Fabric {}: {}"),
    ("No se pudo bajar Quilt {}: {}", "Couldn't download Quilt {}: {}"),
    ("No se pudo bajar Forge {}: {}", "Couldn't download Forge {}: {}"),
    ("No se pudo bajar NeoForge {}: {}", "Couldn't download NeoForge {}: {}"),
    ("Fabric todavía no soporta Minecraft {}", "Fabric doesn't support Minecraft {} yet"),
    ("Quilt todavía no soporta Minecraft {}", "Quilt doesn't support Minecraft {} yet"),
    ("No se pudo leer la lista de versiones de NeoForge", "Couldn't read NeoForge's version list"),
    ("No se pudo leer la lista de versiones de Forge", "Couldn't read Forge's version list"),
    ("No se pudo leer la lista de versiones de Quilt", "Couldn't read Quilt's version list"),
    ("NeoForge no está disponible para Minecraft {}", "NeoForge isn't available for Minecraft {}"),
    ("Forge no está disponible para Minecraft {}", "Forge isn't available for Minecraft {}"),
    ("El instalador de {} no trae {}", "The {} installer doesn't include {}"),
    ("{} no tiene clase principal", "{} has no main class"),
    ("Coordenada inválida: {}", "Invalid coordinate: {}"),
    ("El instalador de {} usa un dato desconocido: {}", "The {} installer uses an unknown value: {}"),
    ("No se pudo correr Java ({})", "Couldn't run Java ({})"),
    ("Falló la instalación de NeoForge {} (paso {}):\n{}", "NeoForge {} failed to install (step {}):\n{}"),
    ("Falló la instalación de Forge {} (paso {}):\n{}", "Forge {} failed to install (step {}):\n{}"),
    ("NeoForge no generó {}", "NeoForge didn't produce {}"),
    ("Forge no generó {}", "Forge didn't produce {}"),
    ("NeoForge generó {} distinto de lo esperado", "NeoForge produced {} different from what was expected"),
    ("Forge generó {} distinto de lo esperado", "Forge produced {} different from what was expected"),
    ("Minecraft {} necesita Java {} o más nuevo, y el perfil usa Java {}. Cambialo en Ajustes → Java.", "Minecraft {} needs Java {} or newer, and the profile uses Java {}. Change it in Settings → Java."),
    ("No hay un Java {} o más nuevo instalado en la PC. Instalá uno o elegí otra distribución en Ajustes → Java y memoria.", "There's no Java {} or newer installed on this PC. Install one or pick another distribution in Settings → Java and memory."),
    ("Elegí qué Java de la PC usar en Ajustes → Java.", "Pick which Java on this PC to use in Settings → Java."),
    ("No se encontró Java en {}. Elegí otro en Ajustes → Java.", "No Java found at {}. Pick another in Settings → Java."),
    ("Mojang no publica el Java «{}» para Windows x64", "Mojang doesn't publish the «{}» Java for Windows x64"),
    ("Manifest de Java sin archivos", "Java manifest without files"),
    ("{} no publica Java {} para Windows x64", "{} doesn't publish Java {} for Windows x64"),
    ("Quark no baja Java de «{}»", "Quark doesn't download Java from «{}»"),
    ("No se pudo consultar {}: {}", "Couldn't reach {}: {}"),
    ("El Java bajado de {} no coincide con su suma SHA-256: se borró. Probá de nuevo.", "The Java downloaded from {} doesn't match its SHA-256 sum: it was deleted. Try again."),
    ("El zip de {} no trae bin\\java.exe", "The {} zip doesn't include bin\\java.exe"),
    ("No se pudo abrir Java ({}): {}", "Couldn't open Java ({}): {}"),
    ("Todavía no hay ninguna versión de Minecraft descargada", "No Minecraft version is downloaded yet"),
    ("Icono no disponible en esta versión", "Icon not available in this version"),
    ("El perfil no tiene imagen propia", "The profile has no image of its own"),
    ("No se pudo leer la imagen (PNG o JPG)", "Couldn't read the image (PNG or JPG)"),
    ("No se pudo guardar la imagen", "Couldn't save the image"),
    ("Nombre inválido", "Invalid name"),
    ("No existe la captura", "The screenshot doesn't exist"),
    ("No se pudo leer la captura", "Couldn't read the screenshot"),
    // Compatibilidad entre mods (Fabric)
    ("necesita Fabric Loader {} (el perfil tiene {})", "needs Fabric Loader {} (the profile has {})"),
    ("necesita otra versión de {} ({})", "needs another version of {} ({})"),
    ("{} necesita otra versión ({})", "{} needs another version ({})"),
    ("{} no anda con esta versión", "{} doesn't work with this version"),
    ("no anda con {}", "doesn't work with {}"),
    // Modrinth, contenido y modpacks
    ("Los mods necesitan un perfil con un cargador de mods (Fabric, Quilt, Forge o NeoForge)", "Mods need a profile with a mod loader (Fabric, Quilt, Forge or NeoForge)"),
    ("Los shaders necesitan un perfil con un cargador de mods (y el mod Iris u OptiFine)", "Shaders need a profile with a mod loader (and the Iris or OptiFine mod)"),
    ("Tipo de contenido no soportado: {}", "Unsupported content type: {}"),
    ("No hay conexión con Modrinth", "No connection to Modrinth"),
    ("Modrinth no encontró ese proyecto", "Modrinth didn't find that project"),
    ("Modrinth está recibiendo demasiados pedidos: probá en un rato", "Modrinth is getting too many requests: try again in a while"),
    ("Modrinth respondió {}", "Modrinth answered {}"),
    ("Nombre de archivo inválido: {}", "Invalid file name: {}"),
    ("No está instalado", "It isn't installed"),
    ("Tipo sin carpeta", "Type without a folder"),
    ("No se pudo renombrar {}", "Couldn't rename {}"),
    ("No hay una versión para Minecraft {} con {}", "There's no version for Minecraft {} with {}"),
    ("La versión no trae archivos", "The version has no files"),
    ("Quark todavía no instala contenido de tipo «{}»", "Quark doesn't install «{}» content yet"),
    ("Esa versión es de otro proyecto", "That version belongs to another project"),
    ("No se pudo reemplazar {}", "Couldn't replace {}"),
    ("ID de proyecto inválido", "Invalid project ID"),
    ("Ícono ilegible: {}", "Unreadable icon: {}"),
    ("Origen no permitido", "Source not allowed"),
    ("Ícono demasiado grande", "Icon too large"),
    ("Ese proyecto de Modrinth no es un modpack", "That Modrinth project isn't a modpack"),
    ("No se pudo leer el modpack bajado", "Couldn't read the downloaded modpack"),
    ("El modpack pesa más de 300 MB", "The modpack is over 300 MB"),
    ("Ruta inválida en el modpack: {}", "Invalid path in the modpack: {}"),
    ("El archivo no es un modpack válido (.mrpack)", "The file isn't a valid modpack (.mrpack)"),
    ("El archivo no es un modpack de Modrinth (falta modrinth.index.json)", "The file isn't a Modrinth modpack (modrinth.index.json is missing)"),
    ("Un archivo del modpack no tiene SHA-1", "A modpack file has no SHA-1"),
    ("El modpack pide bajar {} de un sitio no permitido", "The modpack asks to download {} from a site that isn't allowed"),
    ("El modpack no dice qué versión de Minecraft usa", "The modpack doesn't say which Minecraft version it uses"),
    ("No se pudo escribir {}", "Couldn't write {}"),
    ("Este modpack necesita {}: Quark todavía no lo soporta", "This modpack needs {}: Quark doesn't support it yet"),
    // Aspectos (skins)
    ("Identificador inválido", "Invalid identifier"),
    ("La skin pesa más de 256 KB: no parece una skin de Minecraft", "The skin is over 256 KB: it doesn't look like a Minecraft skin"),
    ("La skin tiene que ser un PNG", "The skin has to be a PNG"),
    ("El PNG está dañado", "The PNG is damaged"),
    ("Una skin mide 64×64 (o 64×32 las viejas) y esta mide {}×{}", "A skin is 64×64 (or 64×32 for old ones) and this one is {}×{}"),
    ("Modelo de brazos desconocido: {}", "Unknown arm model: {}"),
    ("El aspecto necesita un nombre", "The aspect needs a name"),
    ("Ese aspecto ya no existe", "That aspect no longer exists"),
    ("Textura fuera de textures.minecraft.net", "Texture outside textures.minecraft.net"),
    ("Mojang limita los cambios seguidos: probá de nuevo en un minuto.", "Mojang limits changes in a row: try again in a minute."),
    ("La sesión de Minecraft venció: volvé a abrir Tu personaje.", "The Minecraft session expired: open Your character again."),
    ("Minecraft Services respondió {}{}", "Minecraft Services answered {}{}"),
    ("La cuenta no tiene skin", "The account has no skin"),
    ("Falta el PNG de la skin", "The skin PNG is missing"),
    ("La skin quedó puesta, pero la capa no se pudo cambiar: {}", "The skin is on, but the cape couldn't be changed: {}"),
    // Al jugar
    ("El mod «{}» no pudo cargar: suele pasar cuando choca con otro mod que toca lo mismo. Desactivalo (o el otro) en Contenido; en el registro está el detalle.",
     "The mod «{}» couldn't load: it usually happens when it clashes with another mod that touches the same thing. Disable it (or the other one) in Content; the log has the details."),
    ("Java no arrancó por los argumentos del perfil. En el registro dice cuál: corregilo en Ajustes → Java, o volvé al arranque Equilibrado sin argumentos propios.",
     "Java didn't start because of the profile's arguments. The log says which one: fix it in Settings → Java, or go back to the Balanced preset without custom arguments."),
    ("Fabric encontró mods incompatibles entre sí o con esta versión de Minecraft. En el registro dice cuál cambiar: elegí otra versión desde Contenido.",
     "Fabric found mods that are incompatible with each other or with this Minecraft version. The log says which to change: pick another version from Content."),
    ("Minecraft se cerró con un error (código {}). Mirá el registro.", "Minecraft closed with an error (code {}). Check the log."),
    // Registro ([Quark] …)
    ("[Quark] Minecraft {} · {} MB de RAM{} · {}", "[Quark] Minecraft {} · {} MB of RAM{} · {}"),
    ("[Quark] Arranque de Java «{}»{}: {}", "[Quark] Java launch preset «{}»{}: {}"),
    ("[Quark] Cerrando el juego…", "[Quark] Closing the game…"),
    ("[Quark] Entrando directo al mundo «{}»", "[Quark] Going straight into the world «{}»"),
    ("[Quark] Minecraft {} no permite entrar directo a un mundo (desde 1.20): abre en el menú", "[Quark] Minecraft {} can't open a world directly (1.20 and newer): it opens at the menu"),
    ("Ese mundo ya no existe", "That world no longer exists"),
    ("[Quark] El juego se cerró (código {})", "[Quark] The game closed (code {})"),
    ("[Quark] {}", "[Quark] {}"),
    ("cuenta {}", "account {}"),
    ("sin cuenta (modo desarrollo): {}", "no account (development mode): {}"),
    ("sin cuenta (modo desarrollo)", "no account (development mode)"),
    (" (general)", " (general)"),
    ("Los data packs van dentro de un mundo: elegí cuál", "Data packs go inside a world: pick one"),
    ("No existe el mundo «{}»", "The world «{}» doesn't exist"),
    ("{}: es un data pack, va dentro de un mundo. Instalalo desde Explorar y elegí el mundo.", "{}: it's a data pack, it goes inside a world. Install it from Explore and pick the world."),
    ("{} necesita {}: {}", "{} needs {}: {}"),
    ("Esa dirección no parece la de un servidor: {}", "That doesn't look like a server address: {}"),
    ("Esa dirección no parece la de un servidor", "That doesn't look like a server address"),
    ("Cerrá el juego para cambiar la lista de servidores", "Close the game to change the server list"),
    ("No responde", "Not responding"),
    ("Dirección inválida", "Invalid address"),
    ("servers.dat dañado", "servers.dat is damaged"),
    ("[Quark] Entrando directo al servidor {}", "[Quark] Joining the server {} directly"),
    ("CurseForge no está disponible en esta versión de Quark", "CurseForge isn't available in this Quark build"),
    ("CurseForge rechazó la key de Quark", "CurseForge rejected Quark's key"),
    ("CurseForge no encontró ese proyecto", "CurseForge couldn't find that project"),
    ("CurseForge respondió {}", "CurseForge answered {}"),
    ("No hay conexión con CurseForge", "No connection to CurseForge"),
    ("{}: el autor no deja bajarlo desde launchers. Bajalo de {} y ponelo en la carpeta del perfil.", "{}: its author doesn't allow launcher downloads. Get it from {} and put it in the profile's folder."),
    ("no hay una versión para Minecraft {} con {}", "there's no version for Minecraft {} with {}"),
    ("ninguna versión anda con tus mods ({}). Cambiá ese mod a otra versión desde Contenido.", "no version works with your mods ({}). Change that mod to another version from Content."),
    ("{}: Quark todavía no instala ese tipo de contenido", "{}: Quark can't install that kind of content yet"),
    ("Ese proyecto de CurseForge no es un modpack", "That CurseForge project isn't a modpack"),
    ("El autor de este modpack no deja bajarlo desde launchers: bajá el zip de CurseForge y usá «Desde archivo»", "This modpack's author doesn't allow launcher downloads: get the zip from CurseForge and use «From file»"),
    ("CurseForge ya no tiene un archivo del modpack (proyecto {}, archivo {})", "CurseForge no longer has a file of the modpack (project {}, file {})"),
    ("Los packs en carpeta no se pueden desactivar desde acá: quitalo de los packs activos en el juego, o borralo", "Folder packs can't be disabled from here: remove it from the active packs in game, or delete it"),
    ("No encontré perfiles de Prism, MultiMC, CurseForge ni la Modrinth App en {}", "No Prism, MultiMC, CurseForge or Modrinth App profiles found in {}"),
    ("Id de CurseForge inválido", "Invalid CurseForge id"),
    ("Versión inválida", "Invalid version"),
];

struct Entry {
    re: Regex,
    en: &'static str,
}

/// Cada plantilla en español se vuelve una regex anclada: los `{}` capturan (el último, todo lo que sigue).
fn entries() -> &'static [Entry] {
    static E: OnceLock<Vec<Entry>> = OnceLock::new();
    E.get_or_init(|| {
        let mut v: Vec<(&str, &str)> = TABLE.to_vec();
        // Las más largas primero: una plantilla corta no tiene que ganarle a una más específica.
        v.sort_by_key(|(es, _)| std::cmp::Reverse(es.len()));
        v.into_iter()
            .map(|(es, en)| {
                let parts: Vec<&str> = es.split("{}").collect();
                let mut pat = String::from("(?s)^");
                for (i, p) in parts.iter().enumerate() {
                    pat.push_str(&regex::escape(p));
                    if i + 1 < parts.len() {
                        pat.push_str(if i + 2 == parts.len() && parts[i + 1].is_empty() { "(.*)" } else { "(.*?)" });
                    }
                }
                pat.push('$');
                Entry { re: Regex::new(&pat).expect("plantilla de i18n"), en }
            })
            .collect()
    })
}

fn translate_full(s: &str, depth: u8) -> Option<String> {
    for e in entries() {
        if let Some(c) = e.re.captures(s) {
            let mut out = String::new();
            let mut groups = c.iter().skip(1);
            for (i, piece) in e.en.split("{}").enumerate() {
                if i > 0 {
                    let g = groups.next().flatten().map(|m| m.as_str()).unwrap_or_default();
                    out.push_str(&translate(g, depth + 1));
                }
                out.push_str(piece);
            }
            return Some(out);
        }
    }
    None
}

fn translate(s: &str, depth: u8) -> String {
    if s.is_empty() || depth > 4 {
        return s.to_string();
    }
    if let Some(t) = translate_full(s, depth) {
        return t;
    }
    // Cadena de contexto de anyhow ("contexto: causa"): probar cada corte en ": " (de izquierda a
    // derecha: el mensaje mismo puede tener ": " adentro) hasta que el principio sea un mensaje.
    for (i, _) in s.match_indices(": ") {
        let (head, tail) = (&s[..i], &s[i + 2..]);
        if let Some(t) = translate_full(head, depth) {
            return format!("{t}: {}", translate(tail, depth + 1));
        }
    }
    s.to_string()
}

/// Un mensaje del backend (en español) en el idioma elegido.
pub fn localize(s: &str) -> String {
    if is_english() { translate(s, 0) } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idioma_de_windows() {
        assert_eq!(from_locale("es-AR"), "es");
        assert_eq!(from_locale("es"), "es");
        assert_eq!(from_locale("en-US"), "en");
        assert_eq!(from_locale("pt-BR"), "en");
        assert_eq!(from_locale(""), "en");
    }

    #[test]
    fn motivos_del_cambio_de_version() {
        assert_eq!(translate("sin versión para 1.21.10", 0), "no version for 1.21.10");
        assert_eq!(translate("necesita Iris Extension", 0), "needs Iris Extension");
        assert_eq!(translate("no declara versión", 0), "doesn't declare a version");
        assert_eq!(translate("antes de pasar a 1.21.10", 0), "before moving to 1.21.10");
    }

    #[test]
    fn tabla_traduce_con_partes_variables() {
        assert_eq!(translate("Mojang no tiene la versión 1.21.10", 0), "Mojang doesn't have version 1.21.10");
        assert_eq!(
            translate("No se pudo bajar NeoForge 21.1.268: No hay conexión con Modrinth", 0),
            "Couldn't download NeoForge 21.1.268: No connection to Modrinth"
        );
        assert_eq!(
            translate("No hay conexión con Modrinth: error sending request", 0),
            "No connection to Modrinth: error sending request"
        );
        assert_eq!(translate("[Quark] El juego se cerró (código 1)", 0), "[Quark] The game closed (code 1)");
        assert_eq!(translate("Un texto que no está", 0), "Un texto que no está");
    }

    #[test]
    fn traduce_aunque_la_plantilla_tenga_dos_puntos() {
        assert_eq!(
            translate("La sesión de Microsoft venció: volvé a iniciar sesión: invalid_grant", 0),
            "The Microsoft session expired: sign in again: invalid_grant"
        );
        assert_eq!(translate("No se pudo abrir el navegador", 0), "Couldn't open the browser");
    }

    #[test]
    fn todas_las_plantillas_compilan() {
        assert_eq!(entries().len(), TABLE.len());
    }
}
