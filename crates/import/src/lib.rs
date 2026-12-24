//! Импорт из других браузеров: закладки, история, открытые вкладки.
//!
//! Чистая логика разбора файлов, без зависимости от `engine` и CEF (SPEC §4).
//! Поддерживается:
//! - Chrome / Edge / Brave: `Bookmarks` (JSON), `History` (SQLite), открытые вкладки
//!   `Sessions/Session_*` (SNSS) — [`chromium`];
//! - Firefox: `places.sqlite`, сессии mozLz4 — [`firefox`];
//! - Safari: только открытые вкладки, `SafariTabs.db` и `LastSession.plist` — [`safari`];
//! - поиск профилей по переданному корню — [`profiles`].
//!
//! SQLite-базы браузеров читаются через временную копию, открытую только на чтение.

mod bplist;
mod error;
mod model;
mod snss;
mod sqlite;
mod url;

pub mod chromium;
pub mod firefox;
pub mod profiles;
pub mod safari;
pub mod time;

pub use error::{ImportError, Result};
pub use model::{
    BookmarkKind, ImportedBookmark, ImportedBookmarks, ImportedHistoryEntry, ImportedProfileData,
    ImportedSession, ImportedTab, ImportedTabGroup, ImportedWindow, SessionProblem, TabGroupColor,
};

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_core as _;
use encrypt_storage as _;
