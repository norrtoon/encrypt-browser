//! Протокол UI ⇄ ядро (SPEC §3): JSON-сообщения между Svelte-интерфейсом в служебной
//! вьюшке и Rust-ядром.
//!
//! - UI → ядро: [`Command`]
//! - ядро → UI: [`Event`]
//!
//! Транспорт (process messages CEF) описан в `docs/ipc.md`. Типы на стороне UI повторены
//! в `ui/src/chrome/ipc.ts`; при изменении меняйте оба места.

use serde::{Deserialize, Serialize};

// Связь задана заранее по SPEC §4; уберётся, когда появится реальный код.
use encrypt_core as _;

/// Схема, по которой отдаётся интерфейс из ресурсов `.app`.
pub const UI_SCHEME: &str = "encrypt";
/// Хост интерфейса: `encrypt://ui/...`.
pub const UI_HOST: &str = "ui";
/// Origin интерфейса. Команды принимаются только от главного фрейма с этим origin.
pub const UI_ORIGIN: &str = "encrypt://ui";
/// Стартовая страница интерфейса.
pub const UI_START_URL: &str = "encrypt://ui/index.html";

/// Имя process message с командой (renderer → browser).
pub const COMMAND_MESSAGE: &str = "encrypt.command";
/// Имя JS-объекта, который получает служебная вьюшка: `window.encryptIpc`.
pub const JS_BRIDGE: &str = "encryptIpc";
/// Предел размера одного сообщения от UI: защита от мусора и злоупотреблений.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Команда от интерфейса ядру.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Command {
    Back,
    Forward,
    Reload,
    Navigate { url: String },
}

/// Событие от ядра интерфейсу.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum Event {
    /// Состояние навигации страницы сайта.
    NavigationState {
        url: String,
        title: String,
        can_go_back: bool,
        can_go_forward: bool,
        loading: bool,
    },
    /// Окно вошло в полноэкранный режим или вышло из него (после завершения перехода).
    /// `content` — полноэкранный режим запросила страница (видео, Fullscreen API);
    /// тогда подсказку о выходе показывает Chromium, а не интерфейс.
    FullscreenChanged { fullscreen: bool, content: bool },
}

/// Ошибка разбора сообщения от UI.
#[derive(Debug)]
pub enum DecodeError {
    TooLarge(usize),
    Invalid(serde_json::Error),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::TooLarge(len) => write!(f, "message too large: {len} bytes"),
            DecodeError::Invalid(err) => write!(f, "invalid message: {err}"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl Command {
    /// Разбирает команду из JSON, пришедшего от UI.
    pub fn decode(json: &str) -> Result<Self, DecodeError> {
        if json.len() > MAX_MESSAGE_BYTES {
            return Err(DecodeError::TooLarge(json.len()));
        }
        serde_json::from_str(json).map_err(DecodeError::Invalid)
    }
}

impl Event {
    /// Кодирует событие в JSON для UI.
    pub fn encode(&self) -> String {
        // Сериализация этих типов не может упасть: только строки и bool.
        serde_json::to_string(self).unwrap_or_else(|_| String::from("null"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_commands() {
        assert_eq!(
            Command::decode(r#"{"type":"Back"}"#).ok(),
            Some(Command::Back)
        );
        assert_eq!(
            Command::decode(r#"{"type":"Forward"}"#).ok(),
            Some(Command::Forward)
        );
        assert_eq!(
            Command::decode(r#"{"type":"Reload"}"#).ok(),
            Some(Command::Reload)
        );
        assert_eq!(
            Command::decode(r#"{"type":"Navigate","url":"https://example.com"}"#).ok(),
            Some(Command::Navigate {
                url: "https://example.com".into()
            })
        );
    }

    #[test]
    fn rejects_bad_commands() {
        for bad in [
            "",
            "null",
            r#"{"type":"Exit"}"#,
            r#"{"type":"Navigate"}"#,
            r#"{"type":"Navigate","url":"https://a.b","extra":1}"#,
            r#"{"type":"Navigate","url":42}"#,
        ] {
            assert!(Command::decode(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn rejects_oversized_messages() {
        let url = "a".repeat(MAX_MESSAGE_BYTES);
        let json = format!(r#"{{"type":"Navigate","url":"{url}"}}"#);
        assert!(matches!(
            Command::decode(&json),
            Err(DecodeError::TooLarge(_))
        ));
    }

    #[test]
    fn encodes_navigation_state_in_camel_case() {
        let event = Event::NavigationState {
            url: "https://example.com/".into(),
            title: "Example \"Domain\"".into(),
            can_go_back: true,
            can_go_forward: false,
            loading: false,
        };
        assert_eq!(
            event.encode(),
            r#"{"type":"NavigationState","url":"https://example.com/","title":"Example \"Domain\"","canGoBack":true,"canGoForward":false,"loading":false}"#
        );
    }

    #[test]
    fn encodes_fullscreen_changed() {
        let event = Event::FullscreenChanged {
            fullscreen: true,
            content: false,
        };
        assert_eq!(
            event.encode(),
            r#"{"type":"FullscreenChanged","fullscreen":true,"content":false}"#
        );
    }

    #[test]
    fn ui_constants_are_consistent() {
        assert_eq!(UI_ORIGIN, format!("{UI_SCHEME}://{UI_HOST}"));
        assert!(UI_START_URL.starts_with(UI_ORIGIN));
    }
}
