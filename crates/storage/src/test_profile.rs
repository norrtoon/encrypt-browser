//! Папка профиля для тестов.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{fs, ops};

use crate::Storage;

/// Пустая папка профиля; удаляется вместе со значением.
pub(crate) struct Profile(PathBuf);

impl Profile {
    pub(crate) fn new(name: &str) -> Self {
        // Тесты идут одновременно: одинаковые имена не должны дать одну папку.
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "encrypt-storage-{}-{}-{name}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create profile");
        Self(dir)
    }

    pub(crate) fn open(&self) -> Storage {
        Storage::open(Some(&self.0))
    }

    pub(crate) fn db(&self) -> PathBuf {
        self.0.join(crate::FILE_NAME)
    }

    /// Имена файлов в папке, кроме самой базы и журналов.
    pub(crate) fn others(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).expect("read profile");
        let mut names: Vec<_> = entries
            .map(|entry| entry.expect("entry").file_name().into_string())
            .map(|name| name.expect("utf-8"))
            .filter(|name| name != crate::FILE_NAME)
            .filter(|name| !name.ends_with("-wal") && !name.ends_with("-shm"))
            .collect();
        names.sort();
        names
    }
}

impl ops::Deref for Profile {
    type Target = PathBuf;

    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
