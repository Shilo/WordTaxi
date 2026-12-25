//! The words in the menu of the icon beside the clock. The windows have all the others, but none of them
//! is open when the app starts quietly.

use crate::languages::LANGUAGES;

struct Words {
    language: &'static str,
    settings: &'static str,
    quit: &'static str,
}

/// From `src/locales`, for each language of `src/i18n.ts`.
const WORDS: [Words; LANGUAGES.len()] = include!(concat!(env!("OUT_DIR"), "/tray.rs"));

/// What "Settings" and "Quit" are called in this language.
pub fn words(language: &str) -> (&'static str, &'static str) {
    let words = WORDS.iter().find(|w| w.language == language);
    words.map_or(("Settings", "Quit"), |w| (w.settings, w.quit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_speaks_every_language() {
        for language in LANGUAGES {
            assert!(WORDS.iter().any(|w| w.language == language), "{language}");
        }
        assert_eq!(words("English"), ("Settings", "Quit"));
        assert_eq!(words("Portuguese"), ("Configurações", "Sair"));
        assert_eq!(words("Chinese (Traditional)"), ("設定", "結束"));
        assert_eq!(words("Klingon"), ("Settings", "Quit"));
    }
}
