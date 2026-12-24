//! Чтение SQLite-баз браузера через копию.
//!
//! Браузер держит свою базу открытой (и может писать в неё), поэтому мы копируем
//! основной файл и его WAL во временную папку и открываем копию только на чтение.
//! Оригинал не меняется, рядом с ним не появляются `-shm`/`-journal`.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use tempfile::TempDir;

use crate::error::{ImportError, Result};

/// Открытая копия базы. Временная папка удаляется вместе со значением.
pub(crate) struct SqliteCopy {
    // Порядок полей важен: соединение закрывается раньше, чем удаляется папка.
    pub(crate) conn: Connection,
    _dir: TempDir,
    /// Путь к оригиналу — для сообщений об ошибках.
    pub(crate) source: PathBuf,
}

impl SqliteCopy {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        Self::open_limited(path, u64::MAX)
    }

    /// Как [`SqliteCopy::open`], но база и её WAL — не больше `max_bytes` каждый.
    pub(crate) fn open_limited(path: &Path, max_bytes: u64) -> Result<Self> {
        let check_size = |file: &Path| {
            let size = fs::metadata(file)
                .map_err(|e| ImportError::io(file, e))?
                .len();
            if size > max_bytes {
                return Err(ImportError::format(file, "file is too large"));
            }
            Ok(())
        };
        // Сначала проверяем оригинал, чтобы ошибка «нет файла» указывала на него.
        check_size(path)?;

        let dir = tempfile::Builder::new()
            .prefix("encrypt-import-")
            .tempdir()
            // Своя временная папка: это не отказ в доступе к данным браузера.
            .map_err(|source| ImportError::Io {
                path: std::env::temp_dir(),
                source,
            })?;
        let copy = dir.path().join("db.sqlite");
        fs::copy(path, &copy).map_err(|e| ImportError::io(path, e))?;

        // Свежие записи могут лежать только в WAL. -shm не копируем: SQLite
        // восстановит индекс WAL сам. Старый -journal (rollback) тоже не нужен.
        let wal = sidecar(path, "-wal");
        if wal.exists() {
            check_size(&wal)?;
            fs::copy(&wal, sidecar(&copy, "-wal")).map_err(|e| ImportError::io(&wal, e))?;
        }

        let conn = Connection::open_with_flags(
            &copy,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| ImportError::database(path, e))?;

        Ok(Self {
            conn,
            _dir: dir,
            source: path.to_owned(),
        })
    }

    pub(crate) fn err(&self, e: rusqlite::Error) -> ImportError {
        ImportError::database(&self.source, e)
    }
}

impl std::fmt::Debug for SqliteCopy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteCopy")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

pub(crate) fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Целое из SQLite в `u32` с насыщением (отрицательное -> 0).
pub(crate) fn clamp_count(n: i64) -> u32 {
    u32::try_from(n.max(0)).unwrap_or(u32::MAX)
}
