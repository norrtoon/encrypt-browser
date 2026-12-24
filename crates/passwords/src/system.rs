//! Связка ключей и Touch ID: переходник к `platform`.

use encrypt_platform::keychain::{Keychain, KeychainError};
use encrypt_platform::user_auth::{self, AuthError};
use zeroize::Zeroizing;

use crate::{Confirm, ConfirmError, Confirmed, Entry, Secret, Site, Store, StoreError};

/// Имя сервиса паролей Encrypt в Связке. Чужие записи модуль не видит.
const SERVICE: &str = "app.encrypt.browser.passwords";

/// Пароли в Связке ключей macOS.
///
/// Запись — «пароль приложения»: сервис Encrypt, имя `<сайт> <логин>`. Имена записей
/// в файле Связки не зашифрованы, зашифрован только пароль.
#[derive(Debug, Clone)]
pub struct KeychainStore(Keychain);

impl Default for KeychainStore {
    fn default() -> Self {
        Self::with_service(SERVICE)
    }
}

impl KeychainStore {
    /// Отдельное имя сервиса — для проверок, чтобы не задеть настоящие пароли.
    #[must_use]
    pub fn with_service(service: &str) -> Self {
        Self(Keychain::new(service))
    }

    fn load(&self, entry: &Entry) -> Result<Secret, StoreError> {
        let bytes = Zeroizing::new(self.0.read(&account(entry))?);
        Secret::from_utf8(bytes).ok_or(StoreError::Damaged)
    }
}

/// В адресе сайта нет пробелов, поэтому первый пробел — всегда граница.
fn account(entry: &Entry) -> String {
    format!("{} {}", entry.site.as_str(), entry.username)
}

fn entry(account: &str) -> Option<Entry> {
    let (site, username) = account.split_once(' ')?;
    let parsed = Site::parse(site).filter(|parsed| parsed.as_str() == site)?;
    Some(Entry::new(parsed, username))
}

impl Store for KeychainStore {
    fn list(&self) -> Result<Vec<Entry>, StoreError> {
        Ok((self.0.accounts()?.iter())
            .filter_map(|account| entry(account))
            .collect())
    }

    fn read(&self, entry: &Entry, _: &Confirmed) -> Result<Secret, StoreError> {
        self.load(entry)
    }

    fn same(&self, entry: &Entry, password: &Secret) -> Result<bool, StoreError> {
        match self.load(entry) {
            Ok(saved) => Ok(saved == *password),
            Err(StoreError::NotFound | StoreError::Damaged) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn put(&self, entry: &Entry, password: &Secret) -> Result<(), StoreError> {
        Ok(self
            .0
            .write(&account(entry), password.expose().as_bytes())?)
    }

    fn delete(&self, entry: &Entry) -> Result<(), StoreError> {
        Ok(self.0.delete(&account(entry))?)
    }
}

impl From<KeychainError> for StoreError {
    fn from(error: KeychainError) -> Self {
        match error {
            KeychainError::NotFound => Self::NotFound,
            KeychainError::Denied => Self::Denied,
            KeychainError::Locked => Self::Locked,
            KeychainError::Unsupported => Self::Unsupported,
            KeychainError::Other(code) => Self::Other(code),
        }
    }
}

/// Подтверждение через Touch ID, Apple Watch или пароль Mac.
///
/// Это проверка в самом Encrypt, а не в Связке: см. [`Confirm`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DeviceOwner;

impl Confirm for DeviceOwner {
    fn confirm(&self, reason: &str) -> Result<(), ConfirmError> {
        user_auth::confirm_owner(reason).map_err(|error| match error {
            AuthError::Cancelled => ConfirmError::Cancelled,
            AuthError::Failed => ConfirmError::Failed,
            AuthError::Unavailable | AuthError::MainThread => ConfirmError::Unavailable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keychain_names_survive_a_round_trip() {
        for (site, username) in [
            ("https://example.com", "user"),
            ("https://example.com:8443", "имя с пробелом "),
            ("http://[::1]:3000", ""),
            ("https://xn--e1afmkfd.xn--p1ai", "a@b.c\nx"),
        ] {
            let one = Entry::new(Site::parse(site).expect("site"), username);
            assert!(entry(&account(&one)) == Some(one));
        }
        for foreign in [
            "",
            "example.com user",
            "https://example.com",
            "https://a.b/path x",
        ] {
            assert!(entry(foreign).is_none());
        }
    }
}
