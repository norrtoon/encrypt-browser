//! Записи приложения в Связке ключей: «пароли приложений» одного сервиса.
//!
//! Используется обычная (файловая) Связка входа. Защищённая Связка с Touch ID на самой
//! записи требует права `keychain-access-groups`, а его даёт только профиль Apple
//! Developer (Apple TN3137). Доступ к записи без вопроса есть у программы, которая её
//! создала; остальных macOS спрашивает у пользователя.

/// Записи одного сервиса. Чужие записи не читает и не перечисляет.
#[derive(Debug, Clone)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct Keychain {
    service: String,
}

/// Ошибка Связки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeychainError {
    NotFound,
    /// Пользователь отказал или ввёл неверный пароль.
    Denied,
    /// Связка заперта, а спросить пользователя нельзя.
    Locked,
    Unsupported,
    /// Код `OSStatus`.
    Other(i32),
}

impl Keychain {
    /// `service` — имя сервиса записей; пустым быть не должно.
    #[must_use]
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use security_framework::base::Error;
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
    use security_framework::passwords::{
        delete_generic_password, generic_password, set_generic_password,
    };
    use security_framework::passwords_options::PasswordOptions;

    use super::{Keychain, KeychainError};

    impl From<Error> for KeychainError {
        fn from(error: Error) -> Self {
            // Коды из Security/SecBase.h.
            match error.code() {
                -25300 => Self::NotFound,        // errSecItemNotFound
                -128 | -25293 => Self::Denied,   // errSecUserCanceled, errSecAuthFailed
                -25308 | -25315 => Self::Locked, // errSecInteraction{NotAllowed,Required}
                code => Self::Other(code),
            }
        }
    }

    impl Keychain {
        /// Имена записей сервиса, без содержимого.
        ///
        /// # Errors
        /// Связка недоступна.
        pub fn accounts(&self) -> Result<Vec<String>, KeychainError> {
            if self.service.is_empty() {
                return Ok(Vec::new());
            }
            let found = ItemSearchOptions::new()
                .class(ItemClass::generic_password())
                .service(&self.service)
                .load_attributes(true)
                .limit(Limit::All)
                .search();
            match found.map_err(KeychainError::from) {
                Ok(items) => Ok((items.iter())
                    .filter_map(|item| item.simplify_dict()?.remove("acct"))
                    .collect()),
                Err(KeychainError::NotFound) => Ok(Vec::new()),
                Err(error) => Err(error),
            }
        }

        /// Содержимое записи. Вызывающий обязан стереть его из памяти.
        ///
        /// # Errors
        /// Записи нет, или Связка недоступна.
        pub fn read(&self, account: &str) -> Result<Vec<u8>, KeychainError> {
            let options = PasswordOptions::new_generic_password(&self.service, account);
            Ok(generic_password(options)?)
        }

        /// Создаёт или заменяет запись.
        ///
        /// # Errors
        /// Связка недоступна.
        pub fn write(&self, account: &str, secret: &[u8]) -> Result<(), KeychainError> {
            Ok(set_generic_password(&self.service, account, secret)?)
        }

        /// Удаляет запись.
        ///
        /// # Errors
        /// Записи нет, или Связка недоступна.
        pub fn delete(&self, account: &str) -> Result<(), KeychainError> {
            Ok(delete_generic_password(&self.service, account)?)
        }
    }
}

/// Заглушка: на других системах Связки нет.
#[cfg(not(target_os = "macos"))]
#[allow(clippy::missing_errors_doc)]
impl Keychain {
    pub fn accounts(&self) -> Result<Vec<String>, KeychainError> {
        Err(KeychainError::Unsupported)
    }

    pub fn read(&self, _account: &str) -> Result<Vec<u8>, KeychainError> {
        Err(KeychainError::Unsupported)
    }

    pub fn write(&self, _account: &str, _secret: &[u8]) -> Result<(), KeychainError> {
        Err(KeychainError::Unsupported)
    }

    pub fn delete(&self, _account: &str) -> Result<(), KeychainError> {
        Err(KeychainError::Unsupported)
    }
}
