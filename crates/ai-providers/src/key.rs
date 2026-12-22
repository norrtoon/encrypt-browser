//! Ключ API в памяти.

use std::fmt;

use crate::{Error, ErrorKind};

/// Самый длинный текст сервера, который попадает в ошибку.
const MAX_DETAIL: usize = 500;

/// Ключ API. Не печатается через `Debug`, не сериализуется.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    /// Принимает ключ, убирая пробелы по краям.
    ///
    /// # Errors
    /// Ключ пустой или содержит символы, которые нельзя передать в заголовке.
    pub fn new(key: &str) -> Result<Self, Error> {
        let key = key.trim();
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::new(ErrorKind::Auth, "the key is empty or malformed"));
        }
        Ok(Self(key.to_owned()))
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(…)")
    }
}

/// Готовит текст сервера для ошибки: убирает ключ и управляющие символы, обрезает.
///
/// Ключ убирается до обрезки, чтобы на границе не остался его кусок.
pub(crate) fn clean(text: &str, key: Option<&ApiKey>) -> String {
    let text = match key {
        Some(key) => text.replace(key.expose(), "[key]"),
        None => text.to_owned(),
    };
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_DETAIL)
        .collect::<String>()
        .trim()
        .to_owned()
}
