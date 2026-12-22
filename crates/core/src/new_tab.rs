//! Вид страницы новой вкладки. Моста к ядру у неё нет: настройки приходят параметрами
//! адреса, как поисковик (docs/search.md).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wallpaper {
    None,
    #[default]
    Aurora,
    Dusk,
    Mist,
    /// Картинка пользователя. Лежит в хранилище самой страницы, ядро её не видит.
    Custom,
}

impl Wallpaper {
    const ALL: [Self; 5] = [
        Self::None,
        Self::Aurora,
        Self::Dusk,
        Self::Mist,
        Self::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Aurora => "aurora",
            Self::Dusk => "dusk",
            Self::Mist => "mist",
            Self::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|wallpaper| wallpaper.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewTabSettings {
    pub wallpaper: Wallpaper,
    /// Показывать частые сайты. Сам набор хранит страница.
    pub show_sites: bool,
}

impl Default for NewTabSettings {
    fn default() -> Self {
        Self {
            wallpaper: Wallpaper::default(),
            show_sites: true,
        }
    }
}

impl NewTabSettings {
    /// Ключ в хранилище настроек.
    pub const KEY: &'static str = "newTab";

    /// Параметры адреса страницы (`viewFromQuery` в ui/src/newtab/settings.ts).
    pub fn query(&self) -> String {
        format!(
            "wallpaper={}&sites={}",
            self.wallpaper.id(),
            u8::from(self.show_sites)
        )
    }

    /// Настройки из адреса страницы. До 1.5 их хранила она сама: не найдя параметров,
    /// страница один раз дописывает в адрес прежний выбор.
    pub fn from_url(url: &str) -> Option<Self> {
        let query = url.split_once('?')?.1.split('#').next()?;
        let value = |name: &str| {
            query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value)
        };
        Some(Self {
            wallpaper: Wallpaper::from_id(value("wallpaper")?)?,
            show_sites: match value("sites")? {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_round_trips() {
        for wallpaper in Wallpaper::ALL {
            for show_sites in [false, true] {
                let settings = NewTabSettings {
                    wallpaper,
                    show_sites,
                };
                let url = format!("encrypt://newtab/?engine=google&{}#x", settings.query());
                assert_eq!(NewTabSettings::from_url(&url), Some(settings));
            }
        }
    }

    #[test]
    fn bad_or_missing_parameters_are_ignored() {
        for url in [
            "encrypt://newtab/",
            "encrypt://newtab/?engine=google",
            "encrypt://newtab/?wallpaper=dusk",
            "encrypt://newtab/?wallpaper=neon&sites=1",
            "encrypt://newtab/?wallpaper=dusk&sites=yes",
        ] {
            assert_eq!(NewTabSettings::from_url(url), None, "{url}");
        }
    }
}
