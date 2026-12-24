//! Пароли: хранилище, соответствие сайту, генератор, импорт из CSV.
//!
//! - **Хранение.** [`Vault`] поверх [`Store`]: [`KeychainStore`] в Связке ключей macOS
//!   или [`MemoryStore`] для тестов. Сайты и логины — тоже личные данные: они есть
//!   только в Связке, в `Debug` и ошибки не попадают.
//! - **Чтение** пароля требует [`Confirm`]: Touch ID или пароль Mac.
//! - **Сайты.** [`Site::match_page`] решает, какой пароль подходит странице.
//! - **Потоки.** Связка и Touch ID ждут ответа пользователя: вызывай не из главного
//!   потока.

#![forbid(unsafe_code)]

mod csv;
pub mod generate;
mod import;
mod secret;
mod site;
mod store;
mod system;
mod vault;

pub use import::{CsvSource, ImportError, ImportReport, MAX_FILE, SkipReason, Skipped};
pub use secret::Secret;
pub use site::{Match, Site};
pub use store::{Confirmed, Entry, MemoryStore, Store, StoreError};
pub use system::{DeviceOwner, KeychainStore};
pub use vault::{Confirm, ConfirmError, Found, Saved, Vault, VaultError};

// Связь задана заранее по SPEC §4; уберётся, когда понадобятся общие типы.
use encrypt_core as _;
