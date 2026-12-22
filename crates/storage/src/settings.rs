//! Настройки: пары «ключ — значение JSON» в файле `settings.json` профиля.
//!
//! До появления базы (этап 2) это самое простое надёжное хранилище. API повторяет будущую
//! таблицу `settings(key, value)`: перенести файл в неё — это вставить его пары строками,
//! вызывающий код не изменится.
//!
//! Паролей и ключей API здесь быть не должно, их место — Keychain (CLAUDE.md, правило 6).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// Имя файла настроек в папке профиля.
pub const FILE_NAME: &str = "settings.json";

/// Хранилище настроек. Читается один раз при открытии, пишется при каждом изменении.
#[derive(Debug)]
pub struct Settings {
    /// `None` — настройки только в памяти (профиля нет).
    path: Option<PathBuf>,
    values: Map<String, Value>,
}

impl Settings {
    /// Открывает настройки профиля. Ошибок не возвращает: без файла или с повреждённым
    /// файлом браузер запускается со значениями по умолчанию. Повреждённый файл
    /// сохраняется рядом как `settings.json.corrupt`.
    pub fn open(profile_dir: Option<&Path>) -> Self {
        let path = profile_dir.map(|dir| dir.join(FILE_NAME));
        let values = path.as_deref().map(read).unwrap_or_default();
        Self { path, values }
    }

    /// Значение по ключу. `None` — не задано или не подходит по типу.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        T::deserialize(self.values.get(key)?).ok()
    }

    /// Записывает значение и сразу сохраняет файл. При ошибке записи значение всё равно
    /// действует до выхода из браузера.
    pub fn set<T: Serialize>(&mut self, key: &str, value: &T) -> io::Result<()> {
        self.values
            .insert(key.to_owned(), serde_json::to_value(value)?);
        match &self.path {
            Some(path) => write(path, &self.values),
            None => Ok(()),
        }
    }
}

fn read(path: &Path) -> Map<String, Value> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            if err.kind() != io::ErrorKind::NotFound {
                eprintln!("[encrypt] settings: cannot read, using defaults: {err}");
            }
            return Map::new();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        eprintln!("[encrypt] settings: file is corrupt, using defaults");
        let _ = fs::rename(path, path.with_extension("json.corrupt"));
        Map::new()
    })
}

/// Пишет во временный файл и переименовывает: при сбое остаётся прежний файл целиком.
fn write(path: &Path, values: &Map<String, Value>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("json.tmp");
    let mut file = fs::File::create(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(values)?)?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Пустая папка профиля; удаляется вместе со значением.
    struct Profile(PathBuf);

    impl Profile {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("encrypt-settings-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create profile");
            Self(dir)
        }

        fn open(&self) -> Settings {
            Settings::open(Some(&self.0))
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE_NAME)
        }
    }

    impl Drop for Profile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn keeps_values_between_launches() {
        let profile = Profile::new("keeps");
        assert_eq!(profile.open().get::<String>("a"), None);
        let mut settings = profile.open();
        settings.set("a", &"первое").expect("saved");
        settings.set("b", &2).expect("saved");
        let settings = profile.open();
        assert_eq!(settings.get::<String>("a").as_deref(), Some("первое"));
        assert_eq!(settings.get::<i32>("b"), Some(2));
    }

    #[test]
    fn creates_missing_profile_dir() {
        let profile = Profile::new("missing");
        let dir = profile.0.join("new/profile");
        Settings::open(Some(&dir)).set("a", &1).expect("saved");
        assert_eq!(Settings::open(Some(&dir)).get::<i32>("a"), Some(1));
    }

    #[test]
    fn corrupt_file_gives_defaults_and_is_kept_aside() {
        for (name, text) in [
            ("empty", ""),
            ("cut", r#"{"a":"#),
            ("array", "[1]"),
            ("binary", "\u{0}\u{1}"),
        ] {
            let profile = Profile::new(name);
            fs::write(profile.file(), text).expect("write");
            let mut settings = profile.open();
            assert_eq!(settings.get::<i32>("a"), None, "{name}");
            settings.set("a", &1).expect("saved");
            assert_eq!(profile.open().get::<i32>("a"), Some(1), "{name}");
            let aside = profile.0.join("settings.json.corrupt");
            assert_eq!(fs::read_to_string(aside).ok().as_deref(), Some(text));
        }
    }

    #[test]
    fn value_of_wrong_type_is_ignored() {
        let profile = Profile::new("type");
        fs::write(profile.file(), r#"{"a":"text","b":2}"#).expect("write");
        let settings = profile.open();
        assert_eq!(settings.get::<i32>("a"), None);
        assert_eq!(settings.get::<i32>("b"), Some(2));
    }

    #[test]
    fn works_without_profile() {
        let mut settings = Settings::open(None);
        settings.set("a", &1).expect("kept in memory");
        assert_eq!(settings.get::<i32>("a"), Some(1));
    }
}
