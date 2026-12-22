//! Тема интерфейса: что выбрал пользователь и какого цвета фон до первой отрисовки.
//!
//! Все цвета считает интерфейс (ui/src/theme/palette.ts). Ядру нужен только фон `--bg`: им
//! закрашиваются окна и вьюшки, пока страница не нарисовалась. Формула повторена здесь,
//! общий образец — `tests/theme_backgrounds.json`, его проверяют тесты обеих сторон.

use serde::{Deserialize, Serialize};

/// Режим темы.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    /// Как в системе.
    System,
}

impl ThemeMode {
    pub fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    /// Тёмная ли тема, если система сейчас в тёмном режиме (`system_dark`).
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => system_dark,
        }
    }
}

/// Готовая палитра.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Palette {
    #[default]
    Violet,
    Emerald,
    Blue,
    Amber,
    Rose,
}

impl Palette {
    pub const ALL: [Self; 5] = [
        Self::Violet,
        Self::Emerald,
        Self::Blue,
        Self::Amber,
        Self::Rose,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Violet => "violet",
            Self::Emerald => "emerald",
            Self::Blue => "blue",
            Self::Amber => "amber",
            Self::Rose => "rose",
        }
    }

    /// Основной цвет, как в `PALETTES` (ui/src/theme/palette.ts).
    fn accent(self) -> [u8; 3] {
        match self {
            Self::Violet => [0x8B, 0x5C, 0xF6],
            Self::Emerald => [0x10, 0xB9, 0x81],
            Self::Blue => [0x3B, 0x82, 0xF6],
            Self::Amber => [0xF5, 0x9E, 0x0B],
            Self::Rose => [0xF4, 0x3F, 0x5E],
        }
    }
}

/// Свой цвет. Хранится и передаётся как `#rrggbb`, другое не принимается.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Accent([u8; 3]);

impl Accent {
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Self([channel(0)?, channel(2)?, channel(4)?]))
    }
}

impl From<Accent> for String {
    fn from(Accent([r, g, b]): Accent) -> Self {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

impl TryFrom<String> for Accent {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or("expected a #rrggbb color")
    }
}

/// Выбранная тема. По умолчанию — тёмная фиолетовая, как `DEFAULT_THEME` в
/// ui/src/theme/theme.ts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeSettings {
    pub mode: ThemeMode,
    pub palette: Palette,
    /// Свой цвет, перекрывает палитру.
    pub custom_accent: Option<Accent>,
    /// Окраска панели под сайт.
    pub site_tint: bool,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            mode: ThemeMode::default(),
            palette: Palette::default(),
            custom_accent: None,
            site_tint: true,
        }
    }
}

impl ThemeSettings {
    /// Ключ в хранилище настроек.
    pub const KEY: &'static str = "theme";

    /// Параметры адреса страницы интерфейса: с ними первый кадр уже в нужных цветах
    /// (`themeFromQuery` в ui/src/theme/query.ts).
    pub fn query(&self) -> String {
        let mut query = format!("mode={}&palette={}", self.mode.id(), self.palette.id());
        if let Some(accent) = self.custom_accent {
            query.push_str("&accent=%23");
            query.push_str(&String::from(accent)[1..]);
        }
        if !self.site_tint {
            query.push_str("&tint=0");
        }
        query
    }

    /// Фон страниц интерфейса (`--bg`), ARGB.
    pub fn background(&self, dark: bool) -> u32 {
        let accent = self
            .custom_accent
            .map_or_else(|| self.palette.accent(), |Accent(rgb)| rgb);
        // Светлота и насыщенность — как `bg` в `neutrals()`, ui/src/theme/palette.ts.
        let (lightness, chroma) = if dark { (0.21, 0.009) } else { (0.965, 0.005) };
        let [r, g, b] = oklch_to_rgb(lightness, chroma, hue(accent));
        u32::from_be_bytes([0xFF, r, g, b])
    }
}

/// Тон цвета в OKLCH, радианы (Björn Ottosson, https://bottosson.github.io/posts/oklab/).
fn hue(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb.map(|channel| {
        let v = f64::from(channel) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    b.atan2(a)
}

/// OKLCH → sRGB. Почти серые цвета фона всегда помещаются в sRGB.
fn oklch_to_rgb(lightness: f64, chroma: f64, hue: f64) -> [u8; 3] {
    let (a, b) = (chroma * hue.cos(), chroma * hue.sin());
    let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lightness - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ]
    .map(|v| {
        let v = if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Case {
        palette: Palette,
        accent: Option<Accent>,
        dark: String,
        light: String,
    }

    #[test]
    fn background_matches_the_ui() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/theme_backgrounds.json")).expect("cases");
        assert!(cases.len() >= Palette::ALL.len());
        for case in cases {
            let theme = ThemeSettings {
                palette: case.palette,
                custom_accent: case.accent,
                ..Default::default()
            };
            for (dark, expected) in [(true, &case.dark), (false, &case.light)] {
                let got = format!("#{:06x}", theme.background(dark) & 0xFF_FFFF);
                assert_eq!(&got, expected, "{theme:?} dark={dark}");
            }
        }
    }

    #[test]
    fn accepts_only_full_hex_colors() {
        let accent = Accent::parse("#22C55e").expect("valid");
        assert_eq!(String::from(accent), "#22c55e");
        for bad in [
            "", "#", "22c55e", "#22c55", "#22c55e0", "#gggggg", "red", "#ййй",
        ] {
            assert_eq!(Accent::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn unknown_values_are_rejected_and_missing_are_default() {
        for bad in [
            r#"{"mode":"night"}"#,
            r#"{"palette":"neon"}"#,
            r#"{"customAccent":"red"}"#,
        ] {
            assert!(serde_json::from_str::<ThemeSettings>(bad).is_err(), "{bad}");
        }
        let theme: ThemeSettings = serde_json::from_str("{}").expect("defaults");
        assert_eq!(theme, ThemeSettings::default());
    }

    #[test]
    fn query_describes_the_theme() {
        let theme = ThemeSettings::default();
        assert_eq!(theme.query(), "mode=dark&palette=violet");
        let theme = ThemeSettings {
            mode: ThemeMode::System,
            palette: Palette::Rose,
            custom_accent: Accent::parse("#22c55e"),
            site_tint: false,
        };
        assert_eq!(
            theme.query(),
            "mode=system&palette=rose&accent=%2322c55e&tint=0"
        );
    }

    #[test]
    fn system_mode_follows_the_system() {
        assert!(ThemeMode::System.is_dark(true) && !ThemeMode::System.is_dark(false));
        assert!(ThemeMode::Dark.is_dark(false) && !ThemeMode::Light.is_dark(true));
    }
}
