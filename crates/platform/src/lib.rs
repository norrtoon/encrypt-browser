//! Код под конкретную ОС (SPEC §4, правило 2). Сейчас только macOS, Windows добавится
//! второй реализацией рядом.

use std::path::PathBuf;

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_core as _;

pub mod keychain;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub mod macos_hint;
#[cfg(target_os = "macos")]
pub mod macos_window;
pub mod user_auth;

/// Папка профиля Encrypt (SPEC §5): `~/Library/Application Support/Encrypt/`.
///
/// Возвращает `None`, если не задана переменная `HOME`.
pub fn profile_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Encrypt"),
    )
}

/// Предпочитаемые языки системы по порядку, как BCP 47-теги (`["ru-RU", "en-US"]`).
/// Из них ядро выбирает язык интерфейса Chromium и `Accept-Language`
/// (`encrypt_core::locale`). Пустой список — язык неизвестен.
pub fn preferred_languages() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        macos::preferred_languages()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_dir_is_under_application_support() {
        let dir = profile_dir().expect("HOME is set in tests");
        assert!(dir.ends_with("Library/Application Support/Encrypt"));
    }
}
