//! Idioma de los textos que arma el backend (errores, avisos, líneas `[Quark]` del registro).
//! Cada mensaje se escribe con los dos idiomas juntos donde se arma: `tr("Hola", "Hello")`.

use std::sync::atomic::{AtomicBool, Ordering};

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
    fn tr_elige_por_idioma() {
        set("en");
        assert_eq!(tr("Hola", "Hello"), "Hello");
        set("es");
        assert_eq!(tr("Hola", "Hello"), "Hola");
    }
}
