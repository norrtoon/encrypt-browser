//! Синтетические файлы Safari: двоичный plist и база `SafariTabs.db`.
//!
//! Схема повторяет описания из открытых источников (список — в `src/safari.rs`).
//! Настоящие файлы Safari для образцов не использовались.

use std::error::Error;
use std::path::Path;

use rusqlite::{Connection, params};

/// Значение для сборки двоичного plist.
pub enum Plist {
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(String),
    Data(Vec<u8>),
    Array(Vec<Plist>),
    Dict(Vec<(&'static str, Plist)>),
}

pub fn text(s: &str) -> Plist {
    Plist::Str(s.to_owned())
}

/// Собирает `bplist00`: ссылки по 2 байта, смещения по 4.
pub fn bplist(root: &Plist) -> Vec<u8> {
    fn header(kind: u8, len: usize) -> Vec<u8> {
        if len < 15 {
            vec![kind | len as u8]
        } else {
            let mut out = vec![kind | 0x0f, 0x12];
            out.extend_from_slice(&(len as u32).to_be_bytes());
            out
        }
    }
    fn refs(ids: &[u16]) -> Vec<u8> {
        ids.iter().flat_map(|id| id.to_be_bytes()).collect()
    }
    fn add(value: &Plist, objects: &mut Vec<Vec<u8>>) -> u16 {
        let id = objects.len();
        objects.push(Vec::new());
        let bytes = match value {
            Plist::Bool(b) => vec![if *b { 0x09 } else { 0x08 }],
            Plist::Int(n) => [&[0x13][..], &n.to_be_bytes()].concat(),
            Plist::Real(n) => [&[0x23][..], &n.to_be_bytes()].concat(),
            Plist::Str(s) if s.is_ascii() => [header(0x50, s.len()), s.clone().into()].concat(),
            Plist::Str(s) => {
                let units: Vec<u16> = s.encode_utf16().collect();
                [header(0x60, units.len()), refs(&units)].concat()
            }
            Plist::Data(d) => [header(0x40, d.len()), d.clone()].concat(),
            Plist::Array(items) => {
                let ids: Vec<u16> = items.iter().map(|v| add(v, objects)).collect();
                [header(0xa0, ids.len()), refs(&ids)].concat()
            }
            Plist::Dict(items) => {
                let mut ids: Vec<u16> = items.iter().map(|(k, _)| add(&text(k), objects)).collect();
                ids.extend(items.iter().map(|(_, v)| add(v, objects)));
                [header(0xd0, items.len()), refs(&ids)].concat()
            }
        };
        objects[id] = bytes;
        u16::try_from(id).expect("sample is small")
    }

    let mut objects = Vec::new();
    add(root, &mut objects);
    raw_bplist(&objects, 0)
}

/// Собирает `bplist00` из готовых объектов (для испорченных образцов).
pub fn raw_bplist(objects: &[Vec<u8>], root: u64) -> Vec<u8> {
    let mut out = b"bplist00".to_vec();
    let mut offsets = Vec::new();
    for object in objects {
        offsets.extend_from_slice(&(out.len() as u32).to_be_bytes());
        out.extend_from_slice(object);
    }
    let table = out.len() as u64;
    out.extend_from_slice(&offsets);
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 4, 2]);
    out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
    out.extend_from_slice(&root.to_be_bytes());
    out.extend_from_slice(&table.to_be_bytes());
    out
}

pub fn plist_tab(url: &str, title: &str) -> Plist {
    Plist::Dict(vec![
        ("TabURL", text(url)),
        ("TabTitle", text(title)),
        ("TabUUID", text("00000000-0000-0000-0000-000000000000")),
        // У вкладок открытого окна эта дата тоже есть (DLEAPP, macOS 11.2.1).
        ("DateClosed", Plist::Real(725_000_000.0)),
        ("LastVisitTime", Plist::Real(725_000_000.0)),
        ("SessionState", Plist::Data(vec![0xAB; 300])),
    ])
}

pub fn plist_window(private: bool, selected: i64, tabs: Vec<Plist>) -> Plist {
    Plist::Dict(vec![
        ("IsPrivateWindow", Plist::Bool(private)),
        ("SelectedTabIndex", Plist::Int(selected)),
        ("DateClosed", Plist::Real(725_000_000.0)),
        ("TabStates", Plist::Array(tabs)),
    ])
}

pub fn plist_session(windows: Vec<Plist>) -> Vec<u8> {
    bplist(&Plist::Dict(vec![
        ("SessionVersion", text("1.0")),
        ("SessionWindows", Plist::Array(windows)),
    ]))
}

/// Таблицы Safari 15–16 (без профилей).
const SCHEMA: &str = "
    CREATE TABLE bookmarks (
        id INTEGER PRIMARY KEY AUTOINCREMENT, special_id INTEGER DEFAULT 0, parent INTEGER,
        type INTEGER, title TEXT, url TEXT, num_children INTEGER DEFAULT 0,
        hidden INTEGER DEFAULT 0, order_index INTEGER NOT NULL, external_uuid TEXT UNIQUE,
        server_id TEXT, deleted INTEGER DEFAULT 0, extra_attributes BLOB DEFAULT NULL,
        local_attributes BLOB DEFAULT NULL, date_closed REAL DEFAULT NULL,
        subtype INTEGER DEFAULT 0
    );
    CREATE TABLE windows (
        id INTEGER PRIMARY KEY, active_tab_group_id INTEGER DEFAULT NULL,
        date_closed REAL DEFAULT NULL, extra_attributes BLOB DEFAULT NULL,
        is_last_session INTEGER DEFAULT 0, local_tab_group_id INTEGER DEFAULT NULL,
        private_tab_group_id INTEGER DEFAULT NULL, scene_id TEXT DEFAULT NULL,
        uuid TEXT NOT NULL UNIQUE
    );
    CREATE TABLE windows_tab_groups (
        id INTEGER PRIMARY KEY, active_tab_id INTEGER DEFAULT NULL,
        tab_group_id INTEGER NOT NULL, window_id INTEGER NOT NULL,
        UNIQUE (tab_group_id, window_id)
    );
    INSERT INTO bookmarks (id, parent, type, title, order_index, external_uuid)
        VALUES (0, NULL, 1, 'Root', 0, 'Root');
";

/// Дополнения Safari 17+ (профили).
const PROFILES: &str = "
    ALTER TABLE windows ADD COLUMN active_profile_id INTEGER DEFAULT NULL;
    CREATE TABLE windows_unnamed_tab_groups (
        id INTEGER PRIMARY KEY, tab_group_id INTEGER NOT NULL, window_id INTEGER NOT NULL
    );
";

/// База `SafariTabs.db` в процессе заполнения.
pub struct TabsDb {
    pub conn: Connection,
}

impl TabsDb {
    pub fn create(path: &Path) -> Result<Self, Box<dyn Error>> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        let db = Self { conn };
        for name in ["pinned", "privatePinned", "recentlyClosed"] {
            db.folder(None, name, name, 0)?;
        }
        Ok(db)
    }

    pub fn with_profiles(path: &Path) -> Result<Self, Box<dyn Error>> {
        let db = Self::create(path)?;
        db.conn.execute_batch(PROFILES)?;
        Ok(db)
    }

    pub fn folder(
        &self,
        parent: Option<i64>,
        title: &str,
        uuid: &str,
        subtype: i64,
    ) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO bookmarks (parent, type, title, order_index, external_uuid, subtype, hidden)
             VALUES (?1, 1, ?2, (SELECT COUNT(*) FROM bookmarks WHERE parent IS ?1), ?3, ?4, ?5)",
            params![parent, title, uuid, subtype, parent.is_none()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Именованная группа вкладок.
    pub fn group(&self, title: &str) -> rusqlite::Result<i64> {
        self.folder(Some(0), title, &format!("group-{title}"), 0)
    }

    pub fn id_of(&self, uuid: &str) -> rusqlite::Result<i64> {
        self.conn.query_row(
            "SELECT id FROM bookmarks WHERE external_uuid = ?1",
            [uuid],
            |r| r.get(0),
        )
    }

    pub fn tab(&self, parent: i64, url: &str, title: &str) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO bookmarks (parent, type, title, url, order_index)
             VALUES (?1, 0, ?2, ?3, (SELECT COUNT(*) FROM bookmarks WHERE parent = ?1))",
            params![parent, title, url],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Открытое окно. Возвращает (окно, его безымянная группа, приватная группа).
    pub fn window(&self, name: &str) -> rusqlite::Result<(i64, i64, i64)> {
        let local = self.folder(None, "Local", &format!("local-{name}"), 0)?;
        let private = self.folder(None, "Private", &format!("private-{name}"), 0)?;
        self.conn.execute(
            "INSERT INTO windows (active_tab_group_id, is_last_session, local_tab_group_id,
                                  private_tab_group_id, uuid) VALUES (?1, 1, ?1, ?2, ?3)",
            params![local, private, name],
        )?;
        Ok((self.conn.last_insert_rowid(), local, private))
    }

    pub fn show(&self, window: i64, group: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE windows SET active_tab_group_id = ?2 WHERE id = ?1",
            params![window, group],
        )?;
        Ok(())
    }

    /// Группа, которую показывало окно, и её активная вкладка.
    pub fn link(&self, window: i64, group: i64, active: Option<i64>) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO windows_tab_groups (active_tab_id, tab_group_id, window_id)
             VALUES (?1, ?2, ?3)",
            params![active, group, window],
        )?;
        Ok(())
    }
}
