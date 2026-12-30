//! Протокол страницы истории (`encrypt://history`): свой мост и свой набор команд.
//! Настройками, окнами и чужими вкладками отсюда не управлять (docs/ipc.md).
//!
//! Типы на стороне страницы повторены в `ui/src/library/bridge.ts`.

use encrypt_core::theme::ThemeSettings;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{DecodeError, decode};

/// Имя process message с командой страницы истории.
pub const HISTORY_MESSAGE: &str = "encrypt.history";
/// Имя JS-объекта страницы истории: `window.encryptHistory`.
pub const HISTORY_BRIDGE: &str = "encryptHistory";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibrarySection {
    History,
    Bookmarks,
    Downloads,
}

/// Команда страницы истории. `request` возвращается в ответе.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum HistoryCommand {
    Library {
        section: LibrarySection,
    },
    OpenDownloadsFolder,
    ListBookmarks,
    Download {
        action: crate::downloads::Action,
        id: String,
    },
    EditBookmark {
        edit: encrypt_core::bookmarks::Edit,
    },
    /// Прислать часть списка. Ответ — [`HistoryEvent::Found`].
    Find {
        request: u32,
        /// Слова для поиска; пусто — вся история.
        text: String,
        /// `next` из прошлого ответа; `null` — с начала.
        after: Option<Place>,
    },
    /// Посчитать записи за промежуток. Ответ — [`HistoryEvent::Counted`].
    Count {
        request: u32,
        range: TimeRange,
    },
    /// Удалить строку списка: страницу за один день.
    Remove {
        id: i64,
    },
    /// Удалить сайт: `site` из записи.
    RemoveSite {
        site: String,
    },
    RemoveRange {
        range: TimeRange,
    },
    /// Открыть страницу из истории вместо этой вкладки или в новой.
    Open {
        url: String,
        new_tab: bool,
    },
}

/// Промежуток `[from, to)`, мс. `null` — без границы. Пропустить границу нельзя: команда с
/// ошибкой удалила бы лишнее.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeRange {
    #[serde(deserialize_with = "required")]
    pub from: Option<i64>,
    #[serde(deserialize_with = "required")]
    pub to: Option<i64>,
}

/// `null` или число, но не отсутствие поля.
fn required<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Option::deserialize(d)
}

/// Место, на котором кончилась присланная часть списка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub at: i64,
    pub id: i64,
}

/// Событие странице истории.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum HistoryEvent {
    Downloads {
        items: Vec<crate::downloads::Download>,
    },
    Bookmarks {
        items: Vec<encrypt_core::bookmarks::Bookmark>,
    },
    BookmarkFailed,
    FolderFailed,
    /// При загрузке страницы и при каждой смене темы.
    Theme {
        theme: ThemeSettings,
    },
    /// Часть списка, от новых к старым. `next` — откуда продолжить, `null` — дальше пусто.
    Found {
        request: u32,
        entries: Vec<HistoryEntry>,
        next: Option<Place>,
    },
    Counted {
        request: u32,
        count: u64,
    },
    /// Удалить не вышло, записи остались.
    NotRemoved,
    /// Записи удалены, здесь или на другой странице истории.
    Removed {
        what: Removed,
    },
}

/// Строка списка: страница за один день.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    /// Недоверенный текст страницы.
    pub title: String,
    /// Что удалит `RemoveSite`: хост без `www.` и порта.
    pub site: String,
    /// Последнее посещение за день, мс.
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Removed {
    /// Страница за тот день, на который приходится `at`.
    Row {
        url: String,
        at: i64,
    },
    Site {
        site: String,
    },
    Range,
}

impl HistoryCommand {
    pub fn decode(json: &str) -> Result<Self, DecodeError> {
        decode(json)
    }
}

impl HistoryEvent {
    pub fn encode(&self) -> String {
        crate::encode(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_commands() {
        let range = TimeRange {
            from: Some(-5),
            to: None,
        };
        for (json, command) in [
            (
                r#"{"type":"Find","request":1,"text":"а","after":{"at":7,"id":3}}"#,
                HistoryCommand::Find {
                    request: 1,
                    text: "а".into(),
                    after: Some(Place { at: 7, id: 3 }),
                },
            ),
            (
                r#"{"type":"Count","request":2,"range":{"from":-5,"to":null}}"#,
                HistoryCommand::Count { request: 2, range },
            ),
            (
                r#"{"type":"RemoveRange","range":{"from":-5,"to":null}}"#,
                HistoryCommand::RemoveRange { range },
            ),
            (
                r#"{"type":"Open","url":"https://a.b/","newTab":true}"#,
                HistoryCommand::Open {
                    url: "https://a.b/".into(),
                    new_tab: true,
                },
            ),
        ] {
            assert_eq!(HistoryCommand::decode(json).ok(), Some(command), "{json}");
        }
    }

    /// Команды вкладок и настроек этим мостом не разбираются. Неполный промежуток не
    /// должен стать «всей историей».
    #[test]
    fn rejects_foreign_and_incomplete_commands() {
        for json in [
            r#"{"type":"Navigate","url":"https://a.b"}"#,
            r#"{"type":"NewTab"}"#,
            r#"{"type":"CloseTab","id":1}"#,
            r#"{"type":"Reset"}"#,
            r#"{"type":"Change","patch":{}}"#,
            r#"{"type":"RemoveRange"}"#,
            r#"{"type":"RemoveRange","range":null}"#,
            r#"{"type":"RemoveRange","range":{}}"#,
            r#"{"type":"RemoveRange","range":{"from":1}}"#,
            r#"{"type":"RemoveRange","range":{"to":1}}"#,
            r#"{"type":"RemoveRange","range":{"from":"1","to":null}}"#,
            r#"{"type":"RemoveRange","range":{"from":1,"to":null,"all":true}}"#,
            r#"{"type":"Open","url":"https://a.b/"}"#,
        ] {
            assert!(HistoryCommand::decode(json).is_err(), "accepted: {json}");
        }
    }

    #[test]
    fn encodes_events() {
        let found = HistoryEvent::Found {
            request: 4,
            entries: vec![HistoryEntry {
                id: 9,
                url: "https://a.b/".into(),
                title: "</script>\"".into(),
                site: "a.b".into(),
                at: 5,
            }],
            next: Some(Place { at: 5, id: 9 }),
        };
        assert_eq!(
            found.encode(),
            r#"{"type":"Found","request":4,"entries":[{"id":9,"url":"https://a.b/","title":"</script>\"","site":"a.b","at":5}],"next":{"at":5,"id":9}}"#
        );
        let removed = HistoryEvent::Removed {
            what: Removed::Row {
                url: "https://a.b/".into(),
                at: 5,
            },
        };
        assert_eq!(
            removed.encode(),
            r#"{"type":"Removed","what":{"kind":"row","url":"https://a.b/","at":5}}"#
        );
    }
}
