//! Пароли пользователя: поиск по сайту, чтение с подтверждением, изменения.

use std::fmt;

use crate::{Confirmed, Entry, Match, Secret, Site, Store, StoreError};

/// Подтверждение личности.
///
/// Чтение пароля через [`Vault`] без него невозможно, но это защита внутри
/// приложения: она останавливает человека за чужим Mac, а не программу, которая
/// обходит Encrypt. Привязать Touch ID к самой записи можно только в защищённой Связке
/// macOS, а ей нужна постоянная подпись приложения.
pub trait Confirm {
    /// Спрашивает пользователя и ждёт ответа. `reason` он увидит в окне macOS.
    ///
    /// # Errors
    /// Пользователь отказался, не прошёл проверку, или спросить нельзя.
    fn confirm(&self, reason: &str) -> Result<(), ConfirmError>;
}

/// Почему подтверждения нет.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmError {
    Cancelled,
    Failed,
    /// Спросить нельзя: на Mac нет пароля, другая система, вызов из главного потока.
    Unavailable,
}

/// Ошибка [`Vault`]. Личных данных не содержит.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VaultError {
    Store(StoreError),
    Confirm(ConfirmError),
    /// Пароль относится к другому сайту.
    WrongSite,
    /// Такая запись уже есть.
    Exists,
    /// Пустой пароль не сохраняется.
    EmptyPassword,
}

impl From<StoreError> for VaultError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<ConfirmError> for VaultError {
    fn from(error: ConfirmError) -> Self {
        Self::Confirm(error)
    }
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => error.fmt(f),
            Self::Confirm(ConfirmError::Cancelled) => f.write_str("cancelled by the user"),
            Self::Confirm(ConfirmError::Failed) => f.write_str("the user was not recognised"),
            Self::Confirm(ConfirmError::Unavailable) => f.write_str("cannot ask the user"),
            Self::WrongSite => f.write_str("the password belongs to another site"),
            Self::Exists => f.write_str("this site and username are already saved"),
            Self::EmptyPassword => f.write_str("the password is empty"),
        }
    }
}

impl std::error::Error for VaultError {}

/// Что сделало сохранение.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Added,
    Updated,
    Unchanged,
}

/// Запись, подходящая открытому сайту.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub entry: Entry,
    pub matched: Match,
}

/// Пароли пользователя.
#[derive(Debug, Default)]
pub struct Vault<S, C> {
    pub(crate) store: S,
    confirm: C,
}

impl<S: Store, C: Confirm> Vault<S, C> {
    pub fn new(store: S, confirm: C) -> Self {
        Self { store, confirm }
    }

    /// Все записи без паролей, по сайту и логину.
    ///
    /// # Errors
    /// Хранилище недоступно.
    pub fn entries(&self) -> Result<Vec<Entry>, VaultError> {
        let mut entries = self.store.list()?;
        entries.sort_by(|a, b| {
            let key = |entry: &Entry| (entry.site.host().to_owned(), entry.clone());
            key(a).cmp(&key(b))
        });
        Ok(entries)
    }

    /// Записи, подходящие странице, сначала самые точные. Подтверждения не требует:
    /// паролей здесь нет.
    ///
    /// # Errors
    /// Хранилище недоступно.
    pub fn find(&self, page: &Site) -> Result<Vec<Found>, VaultError> {
        let mut found: Vec<Found> = (self.entries()?.into_iter())
            .filter_map(|entry| {
                let matched = entry.site.match_page(page)?;
                Some(Found { entry, matched })
            })
            .collect();
        found.sort_by_key(|found| found.matched);
        Ok(found)
    }

    /// Пароль для заполнения на странице `page`. Сайт сверяется ещё раз, до вопроса
    /// пользователю.
    ///
    /// Пока пользователь отвечает, страница может смениться: перед вставкой проверь,
    /// что открыт всё ещё `page`.
    ///
    /// # Errors
    /// [`VaultError::WrongSite`], отказ пользователя или хранилища.
    pub fn password_for(
        &self,
        page: &Site,
        entry: &Entry,
        reason: &str,
    ) -> Result<Secret, VaultError> {
        if entry.site.match_page(page).is_none() {
            return Err(VaultError::WrongSite);
        }
        self.reveal(entry, reason)
    }

    /// Пароль для показа или копирования в настройках.
    ///
    /// # Errors
    /// Отказ пользователя или хранилища.
    pub fn reveal(&self, entry: &Entry, reason: &str) -> Result<Secret, VaultError> {
        self.confirm.confirm(reason)?;
        Ok(self.store.read(entry, &Confirmed(()))?)
    }

    /// Сохраняет пароль: новый или вместо прежнего.
    ///
    /// # Errors
    /// Пароль пустой, или хранилище недоступно.
    pub fn save(&self, entry: &Entry, password: &Secret) -> Result<Saved, VaultError> {
        if password.expose().is_empty() {
            return Err(VaultError::EmptyPassword);
        }
        let exists = self.store.list()?.contains(entry);
        if exists && self.store.same(entry, password)? {
            return Ok(Saved::Unchanged);
        }
        self.store.put(entry, password)?;
        Ok(if exists { Saved::Updated } else { Saved::Added })
    }

    /// Меняет сайт или логин записи, а с `password` — и пароль.
    ///
    /// Без нового пароля нужен старый, поэтому требуется подтверждение: иначе чужой
    /// пароль можно было бы молча перенести на другой сайт.
    ///
    /// # Errors
    /// Новая запись уже есть, отказ пользователя или хранилища. Если не удалось
    /// удалить старую запись, остаются обе: пароль не теряется.
    pub fn change(
        &self,
        old: &Entry,
        new: &Entry,
        password: Option<&Secret>,
        reason: &str,
    ) -> Result<(), VaultError> {
        let entries = self.store.list()?;
        if !entries.contains(old) {
            return Err(StoreError::NotFound.into());
        }
        if old != new && entries.contains(new) {
            return Err(VaultError::Exists);
        }
        match password {
            Some(password) if password.expose().is_empty() => {
                return Err(VaultError::EmptyPassword);
            }
            Some(password) => self.store.put(new, password)?,
            None if old == new => return Ok(()),
            None => self.store.put(new, &self.reveal(old, reason)?)?,
        }
        if old != new {
            self.store.delete(old)?;
        }
        Ok(())
    }

    /// Удаляет запись.
    ///
    /// # Errors
    /// Записи нет, или хранилище недоступно.
    pub fn delete(&self, entry: &Entry) -> Result<(), VaultError> {
        Ok(self.store.delete(entry)?)
    }
}
