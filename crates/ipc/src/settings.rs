//! Протокол страницы настроек (`encrypt://settings`): свой мост и свой набор команд.
//! Управлять вкладками, окнами и навигацией отсюда нельзя (docs/ipc.md).
//!
//! Типы на стороне страницы повторены в `ui/src/settings/bridge.ts`.

use encrypt_core::new_tab::Wallpaper;
use encrypt_core::theme::{Accent, Palette, ThemeMode};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{DecodeError, decode};

/// Имя process message с командой настроек.
pub const SETTINGS_MESSAGE: &str = "encrypt.settings";
/// Имя JS-объекта страницы настроек: `window.encryptSettings`.
pub const SETTINGS_BRIDGE: &str = "encryptSettings";

/// Команда страницы настроек. Неизвестные палитра, режим, обои и плохой цвет не
/// разбираются, поэтому и не сохраняются.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SettingsCommand {
    ForgetSite {
        host: String,
    },
    SetPermission {
        host: String,
        kind: crate::permissions::Kind,
        value: crate::permissions::Rule,
    },
    /// Изменить и сохранить.
    Change {
        patch: SettingsPatch,
    },
    /// Показать цвет, не сохраняя: пользователь ведёт мышью по выбору цвета.
    PreviewAccent {
        color: Accent,
    },
    /// Добавить (`id` пустой) или изменить свой поисковик. Ответ —
    /// [`SettingsEvent::EngineSaved`] с тем же `request`.
    SaveEngine {
        request: u32,
        id: Option<String>,
        name: String,
        template: String,
    },
    DeleteEngine {
        id: String,
    },
    /// Вернуть значения по умолчанию. Свои поисковики остаются.
    Reset,
}

/// Изменённые настройки; остальных полей нет.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SettingsPatch {
    /// Идентификатор поисковика.
    pub engine: Option<String>,
    pub mode: Option<ThemeMode>,
    pub palette: Option<Palette>,
    /// `Some(None)` — вернуться к палитре.
    #[serde(deserialize_with = "present")]
    pub custom_accent: Option<Option<Accent>>,
    pub site_tint: Option<bool>,
    pub network_suggestions: Option<bool>,
    pub wallpaper: Option<Wallpaper>,
    pub show_sites: Option<bool>,
}

/// Отличает `null` от отсутствия поля.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Раздел, который открывает ссылка из другого места браузера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsSection {
    NewTab,
    Sites,
}

impl SettingsSection {
    pub fn id(self) -> &'static str {
        match self {
            Self::NewTab => "newtab",
            Self::Sites => "sites",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [Self::NewTab, Self::Sites]
            .into_iter()
            .find(|section| section.id() == id)
    }
}

/// Событие странице настроек.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum SettingsEvent {
    Sites {
        sites: crate::permissions::Sites,
    },
    /// Все значения: при загрузке страницы и при каждом изменении, откуда бы оно ни было.
    Values {
        values: SettingsValues,
    },
    /// Ответ на `SaveEngine`: `error` — текст для пользователя, `null` — сохранено.
    EngineSaved {
        request: u32,
        error: Option<String>,
    },
    OpenSection {
        section: SettingsSection,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsValues {
    pub engine: String,
    pub custom_engines: Vec<EngineInfo>,
    pub mode: ThemeMode,
    pub palette: Palette,
    pub custom_accent: Option<Accent>,
    pub site_tint: bool,
    pub network_suggestions: bool,
    pub wallpaper: Wallpaper,
    pub show_sites: bool,
}

/// Свой поисковик.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineInfo {
    pub id: String,
    pub name: String,
    pub template: String,
}

impl SettingsCommand {
    pub fn decode(json: &str) -> Result<Self, DecodeError> {
        decode(json)
    }
}

impl SettingsEvent {
    pub fn encode(&self) -> String {
        crate::encode(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(json: &str) -> Option<SettingsPatch> {
        match SettingsCommand::decode(&format!(r#"{{"type":"Change","patch":{json}}}"#)) {
            Ok(SettingsCommand::Change { patch }) => Some(patch),
            _ => None,
        }
    }

    #[test]
    fn decodes_changes() {
        assert_eq!(patch("{}"), Some(SettingsPatch::default()));
        assert_eq!(
            patch(r#"{"mode":"light","palette":"rose","customAccent":null}"#),
            Some(SettingsPatch {
                mode: Some(ThemeMode::Light),
                palette: Some(Palette::Rose),
                custom_accent: Some(None),
                ..Default::default()
            })
        );
        assert_eq!(
            patch(r##"{"customAccent":"#22c55e","wallpaper":"mist","showSites":false}"##),
            Some(SettingsPatch {
                custom_accent: Some(Accent::parse("#22c55e")),
                wallpaper: Some(Wallpaper::Mist),
                show_sites: Some(false),
                ..Default::default()
            })
        );
    }

    #[test]
    fn rejects_bad_values() {
        for bad in [
            r#"{"palette":"neon"}"#,
            r#"{"mode":"night"}"#,
            r#"{"customAccent":"red"}"#,
            r#"{"customAccent":"url(https://evil.example/)"}"#,
            r#"{"wallpaper":"https://evil.example/x.png"}"#,
            r#"{"siteTint":"yes"}"#,
            r#"{"tabLayout":"vertical"}"#,
        ] {
            assert_eq!(patch(bad), None, "accepted: {bad}");
        }
    }

    /// Команды вкладок этим мостом не разбираются, и наоборот.
    #[test]
    fn has_no_tab_commands() {
        for json in [
            r#"{"type":"Navigate","url":"https://a.b"}"#,
            r#"{"type":"NewTab"}"#,
            r#"{"type":"CloseTab","id":1}"#,
            r#"{"type":"Back"}"#,
        ] {
            assert!(crate::Command::decode(json).is_ok(), "{json}");
            assert!(SettingsCommand::decode(json).is_err(), "accepted: {json}");
        }
        assert!(crate::Command::decode(r#"{"type":"Reset"}"#).is_err());
    }

    #[test]
    fn decodes_engine_commands() {
        let json = r#"{"type":"SaveEngine","request":3,"id":null,"name":"A","template":"b"}"#;
        assert_eq!(
            SettingsCommand::decode(json).ok(),
            Some(SettingsCommand::SaveEngine {
                request: 3,
                id: None,
                name: "A".into(),
                template: "b".into()
            })
        );
        assert!(SettingsCommand::decode(r#"{"type":"DeleteEngine"}"#).is_err());
    }

    #[test]
    fn encodes_events() {
        let event = SettingsEvent::Values {
            values: SettingsValues {
                engine: "own1".into(),
                custom_engines: vec![EngineInfo {
                    id: "own1".into(),
                    name: "A".into(),
                    template: "https://a.b/?q=%s".into(),
                }],
                mode: ThemeMode::Dark,
                palette: Palette::Violet,
                custom_accent: None,
                site_tint: true,
                network_suggestions: false,
                wallpaper: Wallpaper::Aurora,
                show_sites: true,
            },
        };
        assert_eq!(
            event.encode(),
            r#"{"type":"Values","values":{"engine":"own1","customEngines":[{"id":"own1","name":"A","template":"https://a.b/?q=%s"}],"mode":"dark","palette":"violet","customAccent":null,"siteTint":true,"networkSuggestions":false,"wallpaper":"aurora","showSites":true}}"#
        );
        let section = SettingsEvent::OpenSection {
            section: SettingsSection::NewTab,
        };
        assert_eq!(
            section.encode(),
            r#"{"type":"OpenSection","section":"newtab"}"#
        );
    }
}
