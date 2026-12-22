//! Ядро блокировщика рекламы на adblock-rust: решение по запросу, скрытие
//! элементов, списки фильтров и их обновление. Без CEF и без сети (SPEC §4).
//!
//! - [`AdBlocker`] — общий для потоков вход: проверка запросов и скрытие
//!   элементов с учётом сайтов-исключений ([`SiteExceptions`]).
//! - [`FilterEngine`] — неизменяемый движок, собранный из текста списков.

mod blocker;
mod engine;
mod sites;
mod stubs;

pub use blocker::AdBlocker;
pub use engine::{Cosmetics, Decision, EngineError, FilterEngine, RequestInfo, ResourceType};
pub use sites::SiteExceptions;

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_core as _;
