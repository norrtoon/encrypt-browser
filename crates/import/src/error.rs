//! Единый тип ошибок импорта.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Результат операций импорта.
pub type Result<T, E = ImportError> = std::result::Result<T, E>;

/// Ошибка импорта. Всегда содержит путь к файлу, который не удалось прочитать.
#[derive(Debug)]
#[non_exhaustive]
pub enum ImportError {
    /// Файл не найден, ошибка чтения или копирования.
    Io { path: PathBuf, source: io::Error },
    /// Система не пускает к файлу. Для Safari на macOS это значит, что приложению
    /// не дали «Полный доступ к диску».
    AccessDenied { path: PathBuf },
    /// SQLite-база повреждена, не является базой или имеет неожиданную схему.
    Database {
        path: PathBuf,
        source: rusqlite::Error,
    },
    /// Файл прочитан, но его содержимое не соответствует формату.
    Format { path: PathBuf, message: String },
    /// Содержимое зашифровано браузером, прочитать его нельзя.
    Encrypted { path: PathBuf },
}

impl ImportError {
    pub(crate) fn io(path: &Path, source: io::Error) -> Self {
        // macOS отвечает EPERM, обычные права — EACCES; в Rust это один вид.
        if source.kind() == io::ErrorKind::PermissionDenied {
            return Self::AccessDenied {
                path: path.to_owned(),
            };
        }
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn database(path: &Path, source: rusqlite::Error) -> Self {
        Self::Database {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn format(path: &Path, message: impl Into<String>) -> Self {
        Self::Format {
            path: path.to_owned(),
            message: message.into(),
        }
    }

    /// Путь к файлу, на котором произошла ошибка.
    pub fn path(&self) -> &Path {
        match self {
            Self::Io { path, .. }
            | Self::AccessDenied { path }
            | Self::Database { path, .. }
            | Self::Format { path, .. }
            | Self::Encrypted { path } => path,
        }
    }

    /// Файл отсутствует.
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Io { source, .. } if source.kind() == io::ErrorKind::NotFound)
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
            }
            Self::AccessDenied { path } => {
                write!(f, "no permission to read {}", path.display())
            }
            Self::Database { path, source } => {
                write!(f, "cannot read database {}: {source}", path.display())
            }
            Self::Format { path, message } => {
                write!(f, "unexpected format of {}: {message}", path.display())
            }
            Self::Encrypted { path } => {
                write!(f, "{} is encrypted by the browser", path.display())
            }
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Database { source, .. } => Some(source),
            Self::AccessDenied { .. } | Self::Format { .. } | Self::Encrypted { .. } => None,
        }
    }
}
