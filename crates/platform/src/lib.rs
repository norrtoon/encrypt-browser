//! Код под конкретную ОС (SPEC §4, правило 2). Сейчас только macOS, Windows добавится
//! второй реализацией рядом.

use std::path::PathBuf;

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_core as _;

#[cfg(target_os = "macos")]
pub mod macos;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_dir_is_under_application_support() {
        let dir = profile_dir().expect("HOME is set in tests");
        assert!(dir.ends_with("Library/Application Support/Encrypt"));
    }
}
