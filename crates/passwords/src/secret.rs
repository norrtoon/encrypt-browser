//! Пароль в памяти.

use std::fmt;

use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// Пароль. Стирается из памяти при уничтожении, не печатается и не сериализуется.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Secret(String);

impl Secret {
    /// Забирает строку. Копии, сделанные раньше, стереть уже нельзя.
    #[must_use]
    pub fn new(password: String) -> Self {
        Self(password)
    }

    pub(crate) fn from_utf8(mut bytes: Zeroizing<Vec<u8>>) -> Option<Self> {
        String::from_utf8(std::mem::take(&mut *bytes))
            .map_err(|error| error.into_bytes().zeroize())
            .ok()
            .map(Self)
    }

    /// Сам пароль. Не сохраняй копию дольше, чем нужно.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}
