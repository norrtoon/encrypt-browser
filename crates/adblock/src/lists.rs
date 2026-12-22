//! Списки фильтров: откуда берутся и как отличить список от мусора.

use std::fmt;
use std::time::Duration;

use adblock::lists::{ExpiresInterval, read_list_metadata};
use serde::{Deserialize, Serialize};

/// Самый большой список, который имеет смысл принимать.
const MAX_LIST_BYTES: usize = 32 * 1024 * 1024;
/// Срок, если список его не указал. Как у EasyList.
const DEFAULT_EXPIRES: Duration = Duration::from_secs(4 * 24 * 3600);

/// Источник списка. Набор задаёт вызывающий код, [`default_lists`] — начальный.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListSource {
    /// Имя файла в папке списков: латинские буквы, цифры, `-`, `_`.
    pub id: String,
    pub title: String,
    pub url: String,
    /// Меньше правил в исправном списке не бывает. Отсекает обрезанный ответ при
    /// первой загрузке, когда сравнить не с чем.
    #[serde(default)]
    pub min_rules: usize,
}

/// EasyList, EasyPrivacy и RU AdList (дополнение к EasyList для русскоязычных
/// сайтов).
pub fn default_lists() -> Vec<ListSource> {
    let list = |id: &str, title: &str, url: &str, min_rules| ListSource {
        id: id.to_owned(),
        title: title.to_owned(),
        url: url.to_owned(),
        min_rules,
    };
    vec![
        list(
            "easylist",
            "EasyList",
            "https://easylist.to/easylist/easylist.txt",
            20_000,
        ),
        list(
            "easyprivacy",
            "EasyPrivacy",
            "https://easylist.to/easylist/easyprivacy.txt",
            20_000,
        ),
        list(
            "ruadlist",
            "RU AdList",
            "https://easylist-downloads.adblockplus.org/advblock.txt",
            5_000,
        ),
    ]
}

/// Почему скачанное не принято.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ListError {
    /// Сеть или файловая система.
    Transport(String),
    /// Ответ сервера не 200.
    Status(u16),
    Empty,
    /// Вместо списка веб-страница (вход в Wi-Fi, ошибка сервера).
    Html,
    /// Не похоже на список фильтров.
    NotAList,
    TooLarge,
    /// Ответ короче, чем должен быть.
    Truncated,
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(m) => write!(f, "cannot get the list: {m}"),
            Self::Status(code) => write!(f, "server answered {code}"),
            Self::Empty => f.write_str("empty response"),
            Self::Html => f.write_str("got a web page instead of a filter list"),
            Self::NotAList => f.write_str("not a filter list"),
            Self::TooLarge => f.write_str("filter list is too large"),
            Self::Truncated => f.write_str("filter list is truncated"),
        }
    }
}

impl std::error::Error for ListError {}

impl ListSource {
    /// Можно ли использовать `id` как имя файла.
    pub(crate) fn has_valid_id(&self) -> bool {
        !self.id.is_empty()
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }

    /// Проверяет, что это список фильтров, и возвращает его текст.
    pub(crate) fn validate(&self, body: Vec<u8>) -> Result<String, ListError> {
        if body.len() > MAX_LIST_BYTES {
            return Err(ListError::TooLarge);
        }
        let text = String::from_utf8(body).map_err(|_| ListError::NotAList)?;
        let start = text.trim_start_matches('\u{feff}').trim_start();
        if start.is_empty() {
            return Err(ListError::Empty);
        }
        if start.starts_with('<') {
            return Err(ListError::Html);
        }
        // `[Adblock Plus 2.0]` или сразу комментарии заголовка.
        let has_header = start.starts_with('!')
            || start
                .get(..8)
                .is_some_and(|h| h.eq_ignore_ascii_case("[Adblock"));
        if !has_header {
            return Err(ListError::NotAList);
        }
        let rules = start
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with(['!', '[']))
            .count();
        if rules < self.min_rules.max(1) {
            return Err(ListError::Truncated);
        }
        Ok(text)
    }
}

/// Срок годности из заголовка списка (`! Expires: 4 days`), от часа до 14 дней.
pub(crate) fn expires(text: &str) -> Duration {
    const HOUR: u64 = 3600;
    match read_list_metadata(text.trim_start_matches('\u{feff}')).expires {
        Some(ExpiresInterval::Hours(h)) => Duration::from_secs(u64::from(h) * HOUR),
        Some(ExpiresInterval::Days(d)) => Duration::from_secs(u64::from(d) * 24 * HOUR),
        None => DEFAULT_EXPIRES,
    }
}
