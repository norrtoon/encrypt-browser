//! Хранилище паролей: общий вид и реализация в памяти.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Mutex, PoisonError};

use crate::{Secret, Site};

/// Запись без пароля. Личные данные: в `Debug` не видна, в логи и базу не пиши.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Entry {
    pub site: Site,
    /// Может быть пустым: бывают сайты с одним паролем.
    pub username: String,
}

impl Entry {
    #[must_use]
    pub fn new(site: Site, username: impl Into<String>) -> Self {
        Self {
            site,
            username: username.into(),
        }
    }
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Entry(…)")
    }
}

/// Знак, что пользователь подтвердил чтение. Создаёт его только [`Vault`](crate::Vault)
/// после ответа [`Confirm`](crate::Confirm).
#[derive(Debug)]
pub struct Confirmed(pub(crate) ());

/// Где лежат пароли. Ключ записи — сайт и логин вместе.
///
/// Вызовы могут ждать пользователя (macOS спрашивает доступ к Связке), поэтому не
/// делай их из главного потока.
pub trait Store {
    /// Все записи, без паролей.
    ///
    /// # Errors
    /// Хранилище недоступно.
    fn list(&self) -> Result<Vec<Entry>, StoreError>;

    /// Пароль записи.
    ///
    /// # Errors
    /// Записи нет, или хранилище недоступно.
    fn read(&self, entry: &Entry, confirmed: &Confirmed) -> Result<Secret, StoreError>;

    /// Тот же ли пароль сохранён. Сам пароль наружу не отдаёт, поэтому подтверждения
    /// не требует. `false` — другой или записи нет.
    ///
    /// # Errors
    /// Хранилище недоступно.
    fn same(&self, entry: &Entry, password: &Secret) -> Result<bool, StoreError>;

    /// Добавляет запись или заменяет её пароль.
    ///
    /// # Errors
    /// Хранилище недоступно.
    fn put(&self, entry: &Entry, password: &Secret) -> Result<(), StoreError>;

    /// Удаляет запись.
    ///
    /// # Errors
    /// Записи нет, или хранилище недоступно.
    fn delete(&self, entry: &Entry) -> Result<(), StoreError>;
}

/// Ошибка хранилища. Сайтов, логинов и паролей не содержит.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoreError {
    NotFound,
    /// Пользователь не дал доступ к Связке.
    Denied,
    /// Связка заперта, а спросить пользователя нельзя.
    Locked,
    /// Содержимое записи испорчено.
    Damaged,
    /// На этой системе хранилища нет.
    Unsupported,
    /// Код ошибки системы.
    Other(i32),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("no such password"),
            Self::Denied => f.write_str("access to the keychain was denied"),
            Self::Locked => f.write_str("the keychain is locked"),
            Self::Damaged => f.write_str("the saved password is damaged"),
            Self::Unsupported => f.write_str("passwords are not supported on this system"),
            Self::Other(code) => write!(f, "keychain error {code}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Хранилище в памяти: для тестов и временных данных.
#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<Entry, Secret>>);

impl MemoryStore {
    fn with<T>(&self, action: impl FnOnce(&mut BTreeMap<Entry, Secret>) -> T) -> T {
        action(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MemoryStore(…)")
    }
}

impl Store for MemoryStore {
    fn list(&self) -> Result<Vec<Entry>, StoreError> {
        Ok(self.with(|items| items.keys().cloned().collect()))
    }

    fn read(&self, entry: &Entry, _: &Confirmed) -> Result<Secret, StoreError> {
        self.with(|items| items.get(entry).cloned())
            .ok_or(StoreError::NotFound)
    }

    fn same(&self, entry: &Entry, password: &Secret) -> Result<bool, StoreError> {
        Ok(self.with(|items| items.get(entry) == Some(password)))
    }

    fn put(&self, entry: &Entry, password: &Secret) -> Result<(), StoreError> {
        self.with(|items| items.insert(entry.clone(), password.clone()));
        Ok(())
    }

    fn delete(&self, entry: &Entry) -> Result<(), StoreError> {
        self.with(|items| items.remove(entry))
            .map(drop)
            .ok_or(StoreError::NotFound)
    }
}
