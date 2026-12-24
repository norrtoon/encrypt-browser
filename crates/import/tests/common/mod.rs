//! Синтетические образцы файлов браузеров для тестов.
//!
//! Все данные вымышленные (`example.com` и т.п.). Реальные профили
//! пользователя тесты не читают и в репозиторий не попадают.

// Каждый тестовый файл подключает модуль целиком и использует часть хелперов.
#![allow(dead_code)]

pub mod safari;
pub mod snss;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, params};

pub type TestResult = Result<(), Box<dyn Error>>;

/// Разница между эпохой Chrome (1601-01-01) и Unix (1970-01-01), мкс.
pub const CHROME_EPOCH_OFFSET_MICROS: i64 = 11_644_473_600_000_000;

/// 2024-01-01T00:00:00Z в секундах Unix.
pub const JAN_2024: i64 = 1_704_067_200;

pub fn unix_secs(secs: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(secs).unwrap_or(0))
}

pub fn chrome_time(unix_secs: i64) -> i64 {
    unix_secs * 1_000_000 + CHROME_EPOCH_OFFSET_MICROS
}

pub fn unix_micros(unix_secs: i64) -> i64 {
    unix_secs * 1_000_000
}

pub fn write(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)?;
    Ok(())
}

// ---------- Chrome / Edge / Brave ----------

/// Строка таблицы `urls`: url, title, visit_count, last_visit (секунды Unix), hidden.
pub struct ChromeUrl<'a> {
    pub url: &'a str,
    pub title: Option<&'a str>,
    pub visit_count: i64,
    pub last_visit_unix: i64,
    pub hidden: bool,
}

/// Схема `History` (урезанная до нужных колонок, имена как у Chrome).
pub const CHROME_HISTORY_SCHEMA: &str = "
    CREATE TABLE urls (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        url LONGVARCHAR,
        title LONGVARCHAR,
        visit_count INTEGER DEFAULT 0 NOT NULL,
        typed_count INTEGER DEFAULT 0 NOT NULL,
        last_visit_time INTEGER NOT NULL,
        hidden INTEGER DEFAULT 0 NOT NULL
    );
    CREATE TABLE visits (
        id INTEGER PRIMARY KEY,
        url INTEGER NOT NULL,
        visit_time INTEGER NOT NULL,
        from_visit INTEGER,
        transition INTEGER DEFAULT 0 NOT NULL
    );
";

pub fn insert_chrome_urls(conn: &Connection, rows: &[ChromeUrl<'_>]) -> rusqlite::Result<()> {
    for row in rows {
        conn.execute(
            "INSERT INTO urls (url, title, visit_count, last_visit_time, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                row.url,
                row.title,
                row.visit_count,
                chrome_time(row.last_visit_unix),
                row.hidden
            ],
        )?;
        let id = conn.last_insert_rowid();
        for _ in 0..row.visit_count {
            conn.execute(
                "INSERT INTO visits (url, visit_time) VALUES (?1, ?2)",
                params![id, chrome_time(row.last_visit_unix)],
            )?;
        }
    }
    Ok(())
}

pub fn chrome_history(path: &Path, rows: &[ChromeUrl<'_>]) -> Result<(), Box<dyn Error>> {
    let conn = Connection::open(path)?;
    conn.execute_batch(CHROME_HISTORY_SCHEMA)?;
    insert_chrome_urls(&conn, rows)?;
    Ok(())
}

/// Типичный набор строк истории с крайними случаями.
pub fn sample_chrome_urls() -> Vec<ChromeUrl<'static>> {
    vec![
        ChromeUrl {
            url: "https://example.com/",
            title: Some("Example Domain"),
            visit_count: 5,
            last_visit_unix: JAN_2024,
            hidden: false,
        },
        ChromeUrl {
            url: "https://example.org/новости",
            title: Some("Новости 📰 — Пример"),
            visit_count: 2,
            last_visit_unix: JAN_2024 + 3600,
            hidden: false,
        },
        ChromeUrl {
            url: "https://example.net/no-title",
            title: None,
            visit_count: 1,
            last_visit_unix: JAN_2024 - 3600,
            hidden: false,
        },
        ChromeUrl {
            url: "chrome://settings/",
            title: Some("Settings"),
            visit_count: 9,
            last_visit_unix: JAN_2024 + 7200,
            hidden: false,
        },
        ChromeUrl {
            url: "https://example.com/hidden-subframe",
            title: Some("Hidden"),
            visit_count: 1,
            last_visit_unix: JAN_2024 + 60,
            hidden: true,
        },
    ]
}

/// `Bookmarks` Chrome: панель, «Другие» с вложенными папками, мобильные.
pub fn sample_chrome_bookmarks_json() -> String {
    let added = chrome_time(JAN_2024).to_string();
    serde_json::json!({
        "checksum": "00000000000000000000000000000000",
        "version": 1,
        "roots": {
            "bookmark_bar": {
                "type": "folder",
                "name": "Bookmarks bar",
                "date_added": added,
                "children": [
                    { "type": "url", "name": "Example", "url": "https://example.com/", "date_added": added },
                    { "type": "url", "name": "Settings", "url": "chrome://settings/", "date_added": added },
                    {
                        "type": "folder",
                        "name": "Работа",
                        "date_added": added,
                        "children": [
                            {
                                "type": "folder",
                                "name": "Глубже 🗂",
                                "children": [
                                    { "type": "url", "name": "Docs", "url": "https://docs.example.org/" }
                                ]
                            },
                            { "type": "url", "name": "Почта ✉️", "url": "https://mail.example.org/", "date_added": "0" }
                        ]
                    }
                ]
            },
            "other": {
                "type": "folder",
                "name": "Other bookmarks",
                "children": [
                    { "type": "url", "name": "Bookmarklet", "url": "javascript:alert(1)" }
                ]
            },
            "synced": {
                "type": "folder",
                "name": "Mobile bookmarks",
                "children": [
                    { "type": "url", "name": "Phone", "url": "https://m.example.com/" }
                ]
            }
        }
    })
    .to_string()
}

// ---------- Firefox ----------

/// Схема `places.sqlite` (урезанная до нужных колонок, имена как у Firefox).
pub const FIREFOX_PLACES_SCHEMA: &str = "
    CREATE TABLE moz_places (
        id INTEGER PRIMARY KEY,
        url LONGVARCHAR,
        title LONGVARCHAR,
        rev_host LONGVARCHAR,
        visit_count INTEGER DEFAULT 0,
        hidden INTEGER DEFAULT 0 NOT NULL,
        typed INTEGER DEFAULT 0 NOT NULL,
        frecency INTEGER DEFAULT -1 NOT NULL,
        last_visit_date INTEGER,
        guid TEXT
    );
    CREATE TABLE moz_historyvisits (
        id INTEGER PRIMARY KEY,
        from_visit INTEGER,
        place_id INTEGER,
        visit_date INTEGER,
        visit_type INTEGER,
        session INTEGER
    );
    CREATE TABLE moz_bookmarks (
        id INTEGER PRIMARY KEY,
        type INTEGER,
        fk INTEGER DEFAULT NULL,
        parent INTEGER,
        position INTEGER,
        title LONGVARCHAR,
        keyword_id INTEGER,
        folder_type TEXT,
        dateAdded INTEGER,
        lastModified INTEGER,
        guid TEXT
    );
";

pub struct Places {
    pub conn: Connection,
}

impl Places {
    pub fn create(path: &Path) -> Result<Self, Box<dyn Error>> {
        let conn = Connection::open(path)?;
        conn.execute_batch(FIREFOX_PLACES_SCHEMA)?;
        // Служебные корни, как в настоящем places.sqlite.
        let roots = [
            (1, 0, "root________", ""),
            (2, 1, "menu________", "menu"),
            (3, 1, "toolbar_____", "toolbar"),
            (4, 1, "tags________", "tags"),
            (5, 1, "unfiled_____", "unfiled"),
            (6, 1, "mobile______", "mobile"),
        ];
        for (pos, (id, parent, guid, title)) in roots.iter().enumerate() {
            conn.execute(
                "INSERT INTO moz_bookmarks (id, type, parent, position, title, guid, dateAdded)
                 VALUES (?1, 2, ?2, ?3, ?4, ?5, 0)",
                params![id, parent, pos as i64, title, guid],
            )?;
        }
        Ok(Self { conn })
    }

    pub fn place(&self, url: &str, title: Option<&str>, hidden: bool) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO moz_places (url, title, hidden) VALUES (?1, ?2, ?3)",
            params![url, title, hidden],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn visit(&self, place_id: i64, unix_secs: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO moz_historyvisits (place_id, visit_date, visit_type) VALUES (?1, ?2, 1)",
            params![place_id, unix_micros(unix_secs)],
        )?;
        self.conn.execute(
            "UPDATE moz_places SET visit_count = visit_count + 1,
                 last_visit_date = MAX(IFNULL(last_visit_date, 0), ?2) WHERE id = ?1",
            params![place_id, unix_micros(unix_secs)],
        )?;
        Ok(())
    }

    pub fn folder(&self, parent: i64, position: i64, title: &str) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO moz_bookmarks (type, parent, position, title, dateAdded)
             VALUES (2, ?1, ?2, ?3, ?4)",
            params![parent, position, title, unix_micros(JAN_2024)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn bookmark(
        &self,
        parent: i64,
        position: i64,
        title: Option<&str>,
        url: &str,
    ) -> rusqlite::Result<i64> {
        let place = self.place(url, title, false)?;
        self.conn.execute(
            "INSERT INTO moz_bookmarks (type, fk, parent, position, title, dateAdded)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![place, parent, position, title, unix_micros(JAN_2024)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn separator(&self, parent: i64, position: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO moz_bookmarks (type, parent, position) VALUES (3, ?1, ?2)",
            params![parent, position],
        )?;
        Ok(())
    }
}

pub const FX_MENU: i64 = 2;
pub const FX_TOOLBAR: i64 = 3;
pub const FX_UNFILED: i64 = 5;
pub const FX_MOBILE: i64 = 6;

/// Типичный `places.sqlite` с закладками и историей.
pub fn sample_places(path: &Path) -> Result<Places, Box<dyn Error>> {
    let p = Places::create(path)?;
    // Панель: закладка, разделитель, папка с вложенной папкой.
    p.bookmark(FX_TOOLBAR, 0, Some("Example"), "https://example.com/")?;
    p.separator(FX_TOOLBAR, 1)?;
    let work = p.folder(FX_TOOLBAR, 2, "Работа")?;
    let deep = p.folder(work, 0, "Глубже 🗂")?;
    p.bookmark(deep, 0, Some("Docs"), "https://docs.example.org/")?;
    p.bookmark(work, 1, Some("Почта ✉️"), "https://mail.example.org/")?;
    // Меню: «умная папка» place: и обычная закладка без заголовка.
    p.bookmark(FX_MENU, 0, Some("Recent"), "place:sort=8&maxResults=10")?;
    p.bookmark(FX_MENU, 1, None, "https://untitled.example.com/")?;
    // Прочие и мобильные.
    p.bookmark(
        FX_UNFILED,
        0,
        Some("Unfiled"),
        "https://unfiled.example.com/",
    )?;
    p.bookmark(FX_MOBILE, 0, Some("Phone"), "https://m.example.com/")?;

    // История.
    let a = p.place(
        "https://example.com/history",
        Some("История — Пример 🕰"),
        false,
    )?;
    p.visit(a, JAN_2024)?;
    p.visit(a, JAN_2024 + 100)?;
    p.visit(a, JAN_2024 + 50)?;
    let b = p.place("https://example.org/b", None, false)?;
    p.visit(b, JAN_2024 + 1000)?;
    let about = p.place("about:preferences", Some("Settings"), false)?;
    p.visit(about, JAN_2024 + 2000)?;
    let hidden = p.place("https://example.com/hidden", Some("Hidden"), true)?;
    p.visit(hidden, JAN_2024 + 3000)?;
    Ok(p)
}

/// Упаковка в mozLz4: магия, размер (u32 LE), LZ4-блок.
pub fn mozlz4(json: &[u8]) -> Vec<u8> {
    let mut out = b"mozLz40\0".to_vec();
    out.extend_from_slice(&lz4_flex::block::compress_prepend_size(json));
    out
}

/// Сессия Firefox: два окна, закреплённая вкладка, история вкладки, служебные URL.
pub fn sample_session_json() -> serde_json::Value {
    serde_json::json!({
        "version": ["sessionrestore", 1],
        "selectedWindow": 1,
        "windows": [
            {
                "selected": 3,
                "tabs": [
                    {
                        "pinned": true,
                        "index": 1,
                        "entries": [ { "url": "https://mail.example.org/", "title": "Почта ✉️" } ]
                    },
                    {
                        "index": 1,
                        "entries": [ { "url": "about:newtab", "title": "New Tab" } ]
                    },
                    {
                        "index": 2,
                        "entries": [
                            { "url": "https://example.com/page1", "title": "Page 1" },
                            { "url": "https://example.com/page2", "title": "Страница 2 🚀" },
                            { "url": "https://example.com/page3", "title": "Page 3" }
                        ]
                    }
                ]
            },
            {
                "tabs": [
                    { "entries": [ { "url": "about:blank" } ] }
                ]
            },
            {
                "selected": 1,
                "tabs": [
                    { "index": 1, "entries": [ { "url": "https://example.net/", "title": "Net" } ] }
                ]
            }
        ],
        "_closedWindows": [
            { "tabs": [ { "index": 1, "entries": [ { "url": "https://closed.example.com/" } ] } ] }
        ]
    })
}
