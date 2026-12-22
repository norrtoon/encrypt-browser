//! Ядро блокировщика рекламы на adblock-rust: решение по запросу, скрытие
//! элементов, списки фильтров и их обновление. Без CEF и без сети (SPEC §4).
//!
//! - [`AdBlocker`] — общий для потоков вход: проверка запросов и скрытие
//!   элементов с учётом сайтов-исключений ([`SiteExceptions`]).
//! - [`FilterEngine`] — неизменяемый движок, собранный из текста списков.
//! - [`ListStore`] — папка со списками и готовым движком, правила обновления.
//!   Скачивание — за trait [`Fetcher`].
//!
//! Обычный порядок: при старте создать пустой [`AdBlocker`] (он всё пропускает),
//! в фоновом потоке вызвать [`ListStore::load_engine`] и
//! [`AdBlocker::set_engine`], затем по таймеру [`ListStore::update`] и, если
//! что-то обновилось, снова `load_engine` и `set_engine`.

mod blocker;
mod engine;
mod lists;
mod sites;
mod store;
mod stubs;

pub use blocker::AdBlocker;
pub use engine::{Cosmetics, Decision, EngineError, FilterEngine, RequestInfo, ResourceType};
pub use lists::{ListError, ListSource, default_lists};
pub use sites::SiteExceptions;
pub use store::{EngineOrigin, Fetcher, ListStore, LoadedEngine, Response, UpdateReport};

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_core as _;
