//! Настройки: пары «ключ — значение JSON» в таблице `settings`.
//!
//! До этапа 2 они лежали в файле `settings.json` профиля: его пары переносятся в таблицу,
//! когда база создаётся (`db::prepare`).
//!
//! Паролей и ключей API здесь быть не должно, их место — Keychain (CLAUDE.md, правило 6).

use std::path::Path;
use std::{fs, io};

use rusqlite::Connection;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::Storage;

/// Имя прежнего файла настроек в папке профиля.
pub const FILE_NAME: &str = "settings.json";

pub(crate) type Values = Map<String, Value>;

/// Хранилище настроек. Читается один раз при открытии, пишется при каждом изменении.
#[derive(Debug)]
pub struct Settings {
    storage: Storage,
    values: Values,
}

impl Settings {
    /// Открывает настройки профиля отдельно от остальной базы. Ошибок не возвращает: без
    /// файла или с повреждённой базой браузер запускается со значениями по умолчанию.
    pub fn open(profile_dir: Option<&Path>) -> Self {
        Storage::open(profile_dir).settings()
    }

    pub(crate) fn new(storage: Storage) -> Self {
        let values = storage.read_blocking(read);
        Self { storage, values }
    }

    /// Значение по ключу. `None` — не задано или не подходит по типу.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        T::deserialize(self.values.get(key)?).ok()
    }

    /// Записывает значение. На диск оно попадает сразу, но в потоке базы: об ошибке
    /// записи скажет лог, а значение всё равно действует до выхода из браузера.
    pub fn set<T: Serialize>(&mut self, key: &str, value: &T) -> io::Result<()> {
        let value = serde_json::to_value(value)?;
        let (row_key, text) = (key.to_owned(), value.to_string());
        self.values.insert(key.to_owned(), value);
        self.storage
            .write_now(move |conn| insert(conn, &row_key, &text));
        Ok(())
    }
}

fn insert(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        [key, value],
    )
    .map(drop)
}

pub(crate) fn insert_all(conn: &Connection, values: &Values) -> rusqlite::Result<()> {
    values
        .iter()
        .try_for_each(|(key, value)| insert(conn, key, &value.to_string()))
}

/// Все настройки; значения, которые не разбираются, пропускаются.
pub(crate) fn read(conn: &Connection) -> rusqlite::Result<Values> {
    let mut query = conn.prepare("SELECT key, value FROM settings")?;
    let rows = query.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut values = Values::new();
    for row in rows {
        let (key, text) = row?;
        if let Ok(value) = serde_json::from_str(&text) {
            values.insert(key, value);
        }
    }
    Ok(values)
}

/// Настройки из прежнего файла. Файл не меняется.
pub(crate) fn read_file(profile_dir: &Path) -> Values {
    let bytes = match fs::read(profile_dir.join(FILE_NAME)) {
        Ok(bytes) => bytes,
        Err(err) => {
            if err.kind() != io::ErrorKind::NotFound {
                eprintln!("[encrypt] settings: cannot read the old file: {err}");
            }
            return Values::new();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        eprintln!("[encrypt] settings: the old file is corrupt, using defaults");
        Values::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_profile::Profile;

    fn open(profile: &Profile) -> Settings {
        Settings::open(Some(profile))
    }

    #[test]
    fn keeps_values_between_launches() {
        let profile = Profile::new("keeps");
        assert_eq!(open(&profile).get::<String>("a"), None);
        let mut settings = open(&profile);
        settings.set("a", &"первое").expect("saved");
        settings.set("b", &1).expect("saved");
        settings.set("b", &2).expect("saved");
        drop(settings);
        let settings = open(&profile);
        assert_eq!(settings.get::<String>("a").as_deref(), Some("первое"));
        assert_eq!(settings.get::<i32>("b"), Some(2));
    }

    #[test]
    fn creates_missing_profile_dir() {
        let profile = Profile::new("missing");
        let dir = profile.join("new/profile");
        Settings::open(Some(&dir)).set("a", &1).expect("saved");
        assert_eq!(Settings::open(Some(&dir)).get::<i32>("a"), Some(1));
    }

    #[test]
    fn old_file_is_moved_once_and_kept() {
        let profile = Profile::new("old-file");
        let file = profile.join(FILE_NAME);
        let text = r#"{"theme":{"mode":"light"},"b":2}"#;
        fs::write(&file, text).expect("write");
        let mut settings = open(&profile);
        assert_eq!(
            settings.get::<Value>("theme").expect("moved")["mode"],
            "light"
        );
        settings.set("b", &3).expect("saved");
        drop(settings);
        assert_eq!(open(&profile).get::<i32>("b"), Some(3));
        assert_eq!(fs::read_to_string(&file).expect("kept"), text);
        assert_eq!(profile.others(), [FILE_NAME]);
    }

    #[test]
    fn corrupt_old_file_gives_defaults_and_is_kept() {
        for (name, text) in [
            ("empty", ""),
            ("cut", r#"{"a":"#),
            ("array", "[1]"),
            ("binary", "\u{0}\u{1}"),
        ] {
            let profile = Profile::new(name);
            let file = profile.join(FILE_NAME);
            fs::write(&file, text).expect("write");
            let mut settings = open(&profile);
            assert_eq!(settings.get::<i32>("a"), None, "{name}");
            settings.set("a", &1).expect("saved");
            drop(settings);
            assert_eq!(open(&profile).get::<i32>("a"), Some(1), "{name}");
            assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some(text));
        }
    }

    #[test]
    fn value_of_wrong_type_is_ignored() {
        let profile = Profile::new("type");
        fs::write(profile.join(FILE_NAME), r#"{"a":"text","b":2}"#).expect("write");
        let settings = open(&profile);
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
