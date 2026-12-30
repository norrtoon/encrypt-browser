//! Протокол UI ⇄ ядро (SPEC §3): JSON-сообщения между Svelte-интерфейсом в служебной
//! вьюшке и Rust-ядром.
//!
//! - UI → ядро: [`Command`]
//! - ядро → UI: [`Event`]
//!
//! Транспорт (process messages CEF) описан в `docs/ipc.md`. Типы на стороне UI повторены
//! в `ui/src/chrome/ipc.ts`; при изменении меняйте оба места.
//!
//! У страниц настроек и истории свои протоколы: [`settings`], [`history`].

pub mod downloads;
pub mod history;
pub mod permissions;
pub mod settings;

use encrypt_core::tabs::{Tab, TabId};
use encrypt_core::theme::ThemeSettings;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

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

/// Команда от интерфейса ядру. Навигационные команды относятся к активной вкладке.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Command {
    PermissionDecision {
        id: String,
        decision: permissions::Decision,
    },
    ShowPermissions,
    Star,
    /// Открыть рядом выбранную вкладку или новую, если id отсутствует.
    PairTabs {
        id: Option<TabId>,
    },
    NavigatePane {
        id: TabId,
        url: String,
    },
    UnpairTabs,
    SwapPanes,
    CompareTabs {
        request: u32,
    },
    Download {
        action: crate::downloads::Action,
        id: String,
    },
    EditBarBookmark {
        edit: encrypt_core::bookmarks::Edit,
    },
    EditBookmark {
        edit: encrypt_core::bookmarks::Edit,
    },
    FocusPopup,
    Back,
    Forward,
    Reload,
    /// Остановить загрузку страницы.
    Stop,
    /// Перейти по вводу адресной строки: `url` — адрес или поисковый запрос. На адрес,
    /// который браузер не открывает, ядро отвечает [`Event::AddressUnsupported`].
    Navigate {
        url: String,
    },
    /// Новая вкладка в конце и сразу активная. Без `url` — страница новой вкладки.
    NewTab {
        #[serde(default)]
        url: Option<String>,
    },
    /// Новое окно с пустой вкладкой (Cmd+N).
    NewWindow,
    /// Открыть последнюю закрытую вкладку или окно (Cmd+Shift+T).
    ReopenClosed,
    /// Фокус пришёл в адресную строку или ушёл из неё: пока он там, нужны подсказки.
    EditAddress {
        editing: bool,
    },
    /// Подобрать подсказки к тексту. Ответ — [`Event::Suggestions`] с тем же `request`.
    Suggest {
        request: u32,
        text: String,
    },
    /// Открыть подсказку номер `index` из списка `batch` ([`Event::Suggestions`]).
    OpenSuggestion {
        batch: u64,
        index: usize,
        new_tab: bool,
    },
    /// Показать окошко интерфейса поверх страницы в этом месте окна (docs/suggestions.md).
    ShowPopup {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    HidePopup,
    CloseTab {
        id: TabId,
    },
    /// `keep_focus` — оставить фокус в интерфейсе (выбор вкладки стрелками).
    ActivateTab {
        id: TabId,
        #[serde(default)]
        keep_focus: bool,
    },
    /// Переместить вкладку на позицию `index` (закреплённые остаются впереди).
    MoveTab {
        id: TabId,
        index: usize,
    },
    /// Вкладку вытащили из полосы и отпустили в точке служебной вьюшки (она может быть и
    /// за её пределами). Ядро открывает её в новом окне или переносит в полосу другого.
    DropTab {
        id: TabId,
        x: i32,
        y: i32,
    },
    /// Выключить или включить звук вкладки.
    SetTabMuted {
        id: TabId,
        muted: bool,
    },
    /// Показать меню вкладки в точке служебной вьюшки. Пункты выполняет ядро.
    ShowTabMenu {
        id: TabId,
        x: i32,
        y: i32,
    },
}

/// Событие от ядра интерфейсу.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum Event {
    Permissions {
        request: Option<permissions::Request>,
        captures: Vec<permissions::Capture>,
    },
    ComparisonText {
        request: u32,
        id: TabId,
        text: String,
    },
    Downloads {
        items: Vec<crate::downloads::Download>,
    },
    Bookmarks {
        items: Vec<encrypt_core::bookmarks::Bookmark>,
    },
    BookmarkEditor {
        id: String,
        added: bool,
    },
    BookmarkFailed,
    /// Окно вошло в полноэкранный режим или вышло из него (после завершения перехода).
    /// `content` — полноэкранный режим запросила страница (видео, Fullscreen API).
    FullscreenChanged {
        fullscreen: bool,
        content: bool,
    },
    /// Полный список вкладок окна по порядку и активная вкладка. Приходит при открытии,
    /// закрытии, перемещении, переключении и при загрузке интерфейса.
    TabsChanged {
        tabs: Vec<Tab>,
        active: Option<TabId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pair: Option<[TabId; 2]>,
    },
    /// Вкладку перенесли из другого окна и отпустили в точке `x` служебной вьюшки: место
    /// среди вкладок знает интерфейс, он отвечает `MoveTab`. Приходит после `TabsChanged`.
    TabDropped {
        id: TabId,
        x: i32,
    },
    /// Изменилось состояние одной вкладки (адрес, заголовок, загрузка …).
    TabUpdated {
        tab: Tab,
    },
    /// Поставить фокус в адресную строку (новая вкладка, Cmd+L). `select` — выделить
    /// текст, даже если фокус уже там (Cmd+L).
    FocusAddressBar {
        select: bool,
    },
    /// Введённый адрес не поддерживается: перехода не было, ввод нужно оставить в поле.
    AddressUnsupported,
    /// Тему сменили в настройках. С какой темой интерфейс открывается, сказано в его адресе.
    ThemeChanged {
        theme: ThemeSettings,
    },
    /// Подсказки к тексту запроса `request`, лучшие сначала. Список с тем же `request`
    /// приходит ещё раз, если за это время удалили историю; `batch` у каждого свой.
    Suggestions {
        request: u32,
        batch: u64,
        items: Vec<SuggestionItem>,
    },
    /// Ядро спрятало окошко: окно подвинули, сменили его размер или режим.
    PopupHidden,
}

/// Подсказка адресной строки.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestionItem {
    pub kind: SuggestionKind,
    /// Недоверенный текст страницы.
    pub title: String,
    pub url: String,
    /// Значок есть только у открытых вкладок.
    pub favicon: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SuggestionKind {
    Search,
    History,
    Bookmark,
    Tab,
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
        decode(json)
    }
}

fn decode<T: DeserializeOwned>(json: &str) -> Result<T, DecodeError> {
    if json.len() > MAX_MESSAGE_BYTES {
        return Err(DecodeError::TooLarge(json.len()));
    }
    serde_json::from_str(json).map_err(DecodeError::Invalid)
}

fn encode<T: Serialize>(event: &T) -> String {
    // Сериализация событий не может упасть: только строки, числа и bool.
    serde_json::to_string(event).unwrap_or_else(|_| String::from("null"))
}

impl Event {
    /// Кодирует событие в JSON для UI.
    pub fn encode(&self) -> String {
        encode(self)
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
            Command::decode(r#"{"type":"Stop"}"#).ok(),
            Some(Command::Stop)
        );
        assert_eq!(
            Command::decode(r#"{"type":"Navigate","url":"https://example.com"}"#).ok(),
            Some(Command::Navigate {
                url: "https://example.com".into()
            })
        );
    }

    #[test]
    fn decodes_tab_commands() {
        assert_eq!(
            Command::decode(r#"{"type":"NewTab"}"#).ok(),
            Some(Command::NewTab { url: None })
        );
        assert_eq!(
            Command::decode(r#"{"type":"NewTab","url":"https://a.b/"}"#).ok(),
            Some(Command::NewTab {
                url: Some("https://a.b/".into())
            })
        );
        assert_eq!(
            Command::decode(r#"{"type":"NewWindow"}"#).ok(),
            Some(Command::NewWindow)
        );
        assert_eq!(
            Command::decode(r#"{"type":"OpenSuggestion","batch":2,"index":0,"newTab":true}"#).ok(),
            Some(Command::OpenSuggestion {
                batch: 2,
                index: 0,
                new_tab: true
            })
        );
        assert!(
            Command::decode(r#"{"type":"OpenSuggestion","batch":2,"index":-1,"newTab":true}"#)
                .is_err()
        );
        assert_eq!(
            Command::decode(r#"{"type":"ReopenClosed"}"#).ok(),
            Some(Command::ReopenClosed)
        );
        assert_eq!(
            Command::decode(r#"{"type":"CloseTab","id":3}"#).ok(),
            Some(Command::CloseTab { id: TabId(3) })
        );
        assert_eq!(
            Command::decode(r#"{"type":"DropTab","id":3,"x":-5,"y":300}"#).ok(),
            Some(Command::DropTab {
                id: TabId(3),
                x: -5,
                y: 300
            })
        );
        assert_eq!(
            Command::decode(r#"{"type":"ActivateTab","id":4}"#).ok(),
            Some(Command::ActivateTab {
                id: TabId(4),
                keep_focus: false
            })
        );
        assert_eq!(
            Command::decode(r#"{"type":"ActivateTab","id":4,"keepFocus":true}"#).ok(),
            Some(Command::ActivateTab {
                id: TabId(4),
                keep_focus: true
            })
        );
        assert_eq!(
            Command::decode(r#"{"type":"SetTabMuted","id":4,"muted":true}"#).ok(),
            Some(Command::SetTabMuted {
                id: TabId(4),
                muted: true
            })
        );
        assert_eq!(
            Command::decode(r#"{"type":"ShowTabMenu","id":4,"x":10,"y":20}"#).ok(),
            Some(Command::ShowTabMenu {
                id: TabId(4),
                x: 10,
                y: 20
            })
        );
        assert_eq!(
            Command::decode(r#"{"type":"MoveTab","id":4,"index":0}"#).ok(),
            Some(Command::MoveTab {
                id: TabId(4),
                index: 0
            })
        );
    }

    #[test]
    fn rejects_bad_commands() {
        for bad in [
            r#"{"type":"CloseTab"}"#,
            r#"{"type":"CloseTab","id":-1}"#,
            r#"{"type":"CloseTab","id":"3"}"#,
            r#"{"type":"MoveTab","id":1}"#,
            r#"{"type":"NewTab","url":1}"#,
            r#"{"type":"SetTabMuted","id":1}"#,
            r#"{"type":"ShowTabMenu","id":1,"x":1.5,"y":0}"#,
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
    fn encodes_tab_events() {
        let mut tab = Tab::new(TabId(2), "https://a.b/");
        tab.title = "A \"Б\"".into();
        let event = Event::TabsChanged {
            tabs: vec![tab.clone()],
            active: Some(TabId(2)),
            pair: None,
        };
        assert_eq!(
            event.encode(),
            r#"{"type":"TabsChanged","tabs":[{"id":2,"url":"https://a.b/","title":"A \"Б\"","favicon":null,"siteColor":null,"loading":false,"canGoBack":false,"canGoForward":false,"pinned":false,"audible":false,"muted":false}],"active":2}"#
        );
        assert!(
            Event::TabUpdated { tab }
                .encode()
                .starts_with(r#"{"type":"TabUpdated","tab":{"id":2,"#)
        );
        assert_eq!(
            Event::FocusAddressBar { select: true }.encode(),
            r#"{"type":"FocusAddressBar","select":true}"#
        );
        assert_eq!(
            Event::AddressUnsupported.encode(),
            r#"{"type":"AddressUnsupported"}"#
        );
        let item = SuggestionItem {
            kind: SuggestionKind::Tab,
            title: "A".into(),
            url: "https://a.b/".into(),
            favicon: None,
        };
        let suggestions = Event::Suggestions {
            request: 1,
            batch: 2,
            items: vec![item],
        };
        assert_eq!(
            suggestions.encode(),
            r#"{"type":"Suggestions","request":1,"batch":2,"items":[{"kind":"tab","title":"A","url":"https://a.b/","favicon":null}]}"#
        );
        let theme = ThemeSettings::default();
        assert_eq!(
            Event::ThemeChanged { theme }.encode(),
            r#"{"type":"ThemeChanged","theme":{"mode":"dark","palette":"violet","customAccent":null,"siteTint":true}}"#
        );
    }

    #[test]
    fn ui_constants_are_consistent() {
        assert_eq!(UI_ORIGIN, format!("{UI_SCHEME}://{UI_HOST}"));
        assert!(UI_START_URL.starts_with(UI_ORIGIN));
    }
}
