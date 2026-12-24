//! Сессия: открытые окна и вкладки и то, как закончился прошлый запуск (docs/sessions.md).

use encrypt_core::session::{LastExit, SavedTab, SavedWindow};
use rusqlite::{Connection, OptionalExtension, params};

use crate::Storage;

#[derive(Debug, Clone)]
pub struct Sessions(Storage);

/// Ключи таблицы `state`.
const RUN: &str = "run";
const EARLY_CRASHES: &str = "early_crashes";

/// Значения `run`: только что запущен, работает давно, вышел сам.
const STARTED: &str = "started";
const SETTLED: &str = "settled";
const CLOSED: &str = "closed";

impl Sessions {
    pub(crate) fn new(storage: Storage) -> Self {
        Self(storage)
    }

    /// Окна прошлого запуска; последнее было активным.
    pub fn load(&self) -> Vec<SavedWindow> {
        self.0.read_blocking(read)
    }

    /// Заменяет сохранённые окна.
    pub fn save(&self, windows: Vec<SavedWindow>) {
        self.0.write(move |conn| write(conn, &windows));
    }

    /// Отмечает запуск и сообщает, чем кончился прошлый. Вызывать один раз.
    pub fn launched(&self) -> LastExit {
        let last = self.0.read_blocking(|conn| last_exit(conn).map(Some));
        let last = last.unwrap_or(LastExit::Clean);
        let crashes = match last {
            LastExit::Early(times) => times,
            LastExit::Clean | LastExit::Late => 0,
        };
        self.0.write_now(move |conn| {
            set_state(conn, EARLY_CRASHES, &crashes.to_string())?;
            set_state(conn, RUN, STARTED)
        });
        last
    }

    /// Браузер проработал достаточно: падение теперь не считается ранним.
    pub fn settled(&self) {
        self.0.write_now(|conn| set_state(conn, RUN, SETTLED));
    }

    /// Обычный выход.
    pub fn closed(&self) {
        self.0.write_now(|conn| set_state(conn, RUN, CLOSED));
    }
}

fn last_exit(conn: &Connection) -> rusqlite::Result<LastExit> {
    let state = |key: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row("SELECT value FROM state WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
    };
    Ok(match state(RUN)?.as_deref() {
        Some(STARTED) => {
            let before: u32 = state(EARLY_CRASHES)?
                .and_then(|times| times.parse().ok())
                .unwrap_or(0);
            LastExit::Early(before.saturating_add(1))
        }
        Some(SETTLED) => LastExit::Late,
        _ => LastExit::Clean,
    })
}

fn set_state(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO state (key, value) VALUES (?1, ?2)",
        [key, value],
    )
    .map(drop)
}

pub(crate) fn write(conn: &Connection, windows: &[SavedWindow]) -> rusqlite::Result<()> {
    conn.execute_batch("DELETE FROM session_tabs; DELETE FROM session_windows")?;
    let mut add_window = conn.prepare(
        "INSERT INTO session_windows (position, active, x, y, width, height)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    let mut add_tab = conn.prepare(
        "INSERT INTO session_tabs
             (window, position, url, title, favicon, site_color, pinned, muted)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for (position, window) in windows.iter().enumerate() {
        let bounds = window.bounds;
        add_window.execute(params![
            position,
            window.active,
            bounds.map(|bounds| bounds.0),
            bounds.map(|bounds| bounds.1),
            bounds.map(|bounds| bounds.2),
            bounds.map(|bounds| bounds.3),
        ])?;
        for (index, tab) in window.tabs.iter().enumerate() {
            add_tab.execute(params![
                position,
                index,
                tab.url,
                tab.title,
                tab.favicon,
                tab.site_color,
                tab.pinned,
                tab.muted,
            ])?;
        }
    }
    Ok(())
}

pub(crate) fn read(conn: &Connection) -> rusqlite::Result<Vec<SavedWindow>> {
    let mut windows = conn.prepare(
        "SELECT position, active, x, y, width, height FROM session_windows ORDER BY position",
    )?;
    let mut tabs = conn.prepare(
        "SELECT url, title, favicon, site_color, pinned, muted FROM session_tabs
         WHERE window = ?1 ORDER BY position",
    )?;
    let mut saved = Vec::new();
    let mut rows = windows.query([])?;
    while let Some(row) = rows.next()? {
        let position: i64 = row.get(0)?;
        let bounds = (row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?);
        let tabs = tabs
            .query_map([position], |row| {
                Ok(SavedTab {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    favicon: row.get(2)?,
                    site_color: row.get(3)?,
                    pinned: row.get(4)?,
                    muted: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if tabs.is_empty() {
            continue;
        }
        saved.push(SavedWindow {
            active: row.get::<_, usize>(1)?.min(tabs.len() - 1),
            tabs,
            bounds: match bounds {
                (Some(x), Some(y), Some(width), Some(height)) => Some((x, y, width, height)),
                _ => None,
            },
        });
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_profile::Profile;

    fn window(urls: &[&str], active: usize) -> SavedWindow {
        SavedWindow {
            tabs: urls
                .iter()
                .map(|url| SavedTab {
                    url: (*url).to_owned(),
                    title: format!("Страница {url}"),
                    favicon: Some(format!("{url}icon.png")),
                    site_color: Some("#112233".to_owned()),
                    pinned: url.contains("pin"),
                    muted: url.contains("mute"),
                })
                .collect(),
            active,
            bounds: Some((-10, 20, 800, 600)),
        }
    }

    #[test]
    fn windows_come_back_as_they_were() {
        let profile = Profile::new("session");
        assert_eq!(profile.open().sessions().load(), []);
        let windows = vec![
            window(&["https://pin.example/", "https://a.example/"], 1),
            SavedWindow {
                bounds: None,
                ..window(&["https://mute.example/"], 0)
            },
        ];
        profile
            .open()
            .sessions()
            .save(vec![window(&["https://old.example/"], 0); 3]);
        profile.open().sessions().save(windows.clone());
        assert_eq!(profile.open().sessions().load(), windows);
    }

    #[test]
    fn early_crashes_are_counted_until_the_browser_settles() {
        let profile = Profile::new("launches");
        // Падение: запуск отмечен, выход — нет.
        let launch = || profile.open().sessions().launched();
        assert_eq!(launch(), LastExit::Clean);
        assert_eq!(launch(), LastExit::Early(1));
        assert_eq!(launch(), LastExit::Early(2));
        profile.open().sessions().settled();
        assert_eq!(launch(), LastExit::Late);
        assert_eq!(launch(), LastExit::Early(1));
        profile.open().sessions().closed();
        assert_eq!(launch(), LastExit::Clean);
    }
}
