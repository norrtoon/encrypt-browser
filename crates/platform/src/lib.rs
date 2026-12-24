//! Код под конкретную ОС (SPEC §4, правило 2). Сейчас только macOS, Windows добавится
//! второй реализацией рядом.

use std::io;
use std::path::{Path, PathBuf};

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

/// Создаёт пустой файл, доступный только пользователю, а у существующего убирает доступ
/// для остальных.
pub fn make_private_file(path: &Path) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let file = options.mode(0o600).open(path)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    options.open(path).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn private_file_is_closed_to_others_and_keeps_its_content() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("encrypt-private-{}", std::process::id()));
        let mode = |path: &Path| {
            let metadata = std::fs::metadata(path).expect("file exists");
            metadata.permissions().mode() & 0o777
        };
        make_private_file(&path).expect("created");
        assert_eq!(mode(&path), 0o600);
        std::fs::write(&path, "x").expect("written");
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(&path, open).expect("changed");
        make_private_file(&path).expect("fixed");
        assert_eq!(mode(&path), 0o600);
        assert_eq!(std::fs::read(&path).expect("read"), b"x");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn profile_dir_is_under_application_support() {
        let dir = profile_dir().expect("HOME is set in tests");
        assert!(dir.ends_with("Library/Application Support/Encrypt"));
    }
}
