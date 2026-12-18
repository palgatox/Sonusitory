//! UI language. A global switch because every view reads it and only Settings changes it.

use serde::{Deserialize, Serialize};
use sonusitory_domain::{UNKNOWN_ALBUM, UNKNOWN_ARTIST, UNKNOWN_GENRE};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Spanish,
}

static SPANISH: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    SPANISH.store(language == Language::Spanish, Ordering::Relaxed);
}

/// The text for the current language.
pub fn tr<T>(en: T, es: T) -> T {
    if SPANISH.load(Ordering::Relaxed) { es } else { en }
}

/// Library names as shown: the placeholders for missing tags are translated, real names are not.
pub fn name(s: &str) -> &str {
    match s {
        UNKNOWN_ARTIST => tr(s, "Artista desconocido"),
        UNKNOWN_ALBUM => tr(s, "Álbum desconocido"),
        UNKNOWN_GENRE => tr(s, "Desconocido"),
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_language_and_placeholders() {
        set(Language::Spanish);
        assert_eq!((tr("Play", "Reproducir"), name(UNKNOWN_ALBUM), name("Queen")), ("Reproducir", "Álbum desconocido", "Queen"));
        set(Language::English);
        assert_eq!((tr("Play", "Reproducir"), name(UNKNOWN_ALBUM)), ("Play", UNKNOWN_ALBUM));
    }
}
