//! База профиля в SQLite: история, закладки, настройки, сессия (docs/storage.md).
//!
//! Всё, что пишется на диск, проходит через [`Storage`]. Приватные окна ей ничего не
//! передают (`encrypt_core::tabs::Window::private`).

pub mod bookmarks;
mod db;
pub mod history;
pub mod session;
pub mod settings;
#[cfg(test)]
mod test_profile;

pub use db::{FILE_NAME, NotErased, Storage};
