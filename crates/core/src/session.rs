//! Открытые окна и вкладки в том виде, в каком они переживают выход из браузера
//! (docs/sessions.md). Чистая логика: хранит `storage`, открывает окна `engine`.

use crate::tabs::{Tab, Window};
use crate::{is_new_tab_url, is_settings_url};

/// Прямоугольник окна на экране в точках: x, y, ширина, высота.
pub type Bounds = (i32, i32, i32, i32);

/// Значок длиннее не сохраняем: `data:`-адрес может весить мегабайты.
const MAX_FAVICON: usize = 32 * 1024;

/// Наименьший размер окна: меньше его не увидеть и не ухватить.
const MIN_SIZE: (i32, i32) = (400, 300);

/// Что нужно, чтобы открыть вкладку заново. Историю переходов CEF отдаёт только на
/// чтение, вернуть её в новую вкладку нельзя (docs/tabs.md).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub favicon: Option<String>,
    pub site_color: Option<String>,
    pub pinned: bool,
    pub muted: bool,
}

impl From<&Tab> for SavedTab {
    fn from(tab: &Tab) -> Self {
        Self {
            url: tab.url.clone(),
            title: tab.title.clone(),
            favicon: tab.favicon.clone(),
            site_color: tab.site_color.clone(),
            pinned: tab.pinned,
            muted: tab.muted,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedWindow {
    pub tabs: Vec<SavedTab>,
    /// Позиция активной вкладки.
    pub active: usize,
    /// `None` — место неизвестно, окно встанет по центру.
    pub bounds: Option<Bounds>,
}

impl SavedWindow {
    /// `None` — сохранять нечего: окно приватное или пустое.
    pub fn new(window: &Window, bounds: Option<Bounds>) -> Option<Self> {
        if window.private || window.is_empty() {
            return None;
        }
        let tabs = window.tabs().iter().map(|tab| SavedTab {
            url: storable_url(&tab.url),
            favicon: tab.favicon.clone().filter(|icon| icon.len() <= MAX_FAVICON),
            ..SavedTab::from(tab)
        });
        Some(Self {
            tabs: tabs.collect(),
            active: window
                .active_tab()
                .and_then(|id| window.index_of(id))
                .unwrap_or(0),
            bounds,
        })
    }
}

/// Адрес для диска: у страниц браузера без параметров (в них тема и поисковик, они
/// меняются), у сайтов без логина и пароля.
fn storable_url(url: &str) -> String {
    if is_new_tab_url(url) || is_settings_url(url) {
        let end = url.find(['?', '#']).unwrap_or(url.len());
        return url[..end].to_owned();
    }
    without_credentials(url).unwrap_or_else(|| url.to_owned())
}

/// Адрес без `логин:пароль@`; `None`, если их и не было.
pub fn without_credentials(url: &str) -> Option<String> {
    let start = url.find("://")? + 3;
    let end = url[start..]
        .find(['/', '?', '#', '\\'])
        .map_or(url.len(), |at| start + at);
    let host = start + url[start..end].rfind('@')? + 1;
    Some(format!("{}{}", &url[..start], &url[host..]))
}

/// Сколько от полосы вкладок должно быть видно, чтобы окно можно было ухватить.
const GRIP: (i32, i32) = (200, 40);

/// Место окна на экране `area`: монитор могли отключить или сменить. Если полосу вкладок
/// видно, окно стоит, где его оставили, иначе целиком переезжает на экран.
pub fn fit((x, y, width, height): Bounds, area: Bounds) -> Bounds {
    let (left, top, area_width, area_height) = area;
    let (right, bottom) = (left + area_width, top + area_height);
    let width = width.max(MIN_SIZE.0).min(area_width);
    let height = height.max(MIN_SIZE.1).min(area_height);
    let visible = x
        .saturating_add(width)
        .min(right)
        .saturating_sub(x.max(left));
    if visible >= GRIP.0 && (top..=bottom - GRIP.1).contains(&y) {
        return (x, y, width, height);
    }
    (
        x.min(right - width).max(left),
        y.min(bottom - height).max(top),
        width,
        height,
    )
}

/// Сколько падений подряд сразу после запуска терпим, прежде чем не загружать вкладки.
pub const MAX_EARLY_CRASHES: u32 = 2;

/// Как закончился прошлый запуск.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastExit {
    /// Обычный выход или первый запуск.
    Clean,
    /// Проработал какое-то время и упал.
    Late,
    /// Упал сразу после запуска; сколько раз подряд.
    Early(u32),
}

impl LastExit {
    /// Вкладки не должны загружаться сами: виновата может быть одна из них.
    pub fn is_crash_loop(self) -> bool {
        matches!(self, Self::Early(times) if times >= MAX_EARLY_CRASHES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs::{Insert, TabId, WindowId};

    #[test]
    fn window_is_saved_with_order_active_and_marks() {
        let mut window = Window::new(WindowId(1));
        for (id, url) in [
            (1, "https://a.example/"),
            (2, "https://b.example/"),
            (3, "encrypt://newtab/?mode=dark"),
        ] {
            window.insert(Tab::new(TabId(id), url), Insert::End, false);
        }
        window.set_pinned(TabId(2), true);
        window.activate(TabId(1));
        let tab = window.tab_mut(TabId(1)).expect("tab");
        tab.muted = true;
        tab.favicon = Some("x".repeat(MAX_FAVICON + 1));
        let saved = SavedWindow::new(&window, Some((1, 2, 3, 4))).expect("saved");
        assert_eq!((saved.active, saved.bounds), (1, Some((1, 2, 3, 4))));
        let tabs: Vec<_> = saved
            .tabs
            .iter()
            .map(|tab| (tab.url.as_str(), tab.pinned, tab.muted))
            .collect();
        assert_eq!(
            tabs,
            [
                ("https://b.example/", true, false),
                ("https://a.example/", false, true),
                ("encrypt://newtab/", false, false),
            ]
        );
        assert_eq!(saved.tabs[1].favicon, None);
    }

    #[test]
    fn private_and_empty_windows_are_not_saved() {
        let mut window = Window::new(WindowId(1));
        assert_eq!(SavedWindow::new(&window, None), None);
        window.insert(Tab::new(TabId(1), "https://a.example/"), Insert::End, true);
        assert!(SavedWindow::new(&window, None).is_some());
        window.private = true;
        assert_eq!(SavedWindow::new(&window, None), None);
    }

    #[test]
    fn credentials_never_reach_the_disk() {
        for (url, stored) in [
            ("https://u:p@a.example/x?y#z", "https://a.example/x?y#z"),
            ("https://u@a.example", "https://a.example"),
            ("https://u:p@w@a.example:80/", "https://a.example:80/"),
        ] {
            assert_eq!(storable_url(url), stored);
            assert!(without_credentials(url).is_some());
        }
        for url in [
            "https://a.example/@user",
            "https://a.example/?mail=a@b.example",
            "https://a.example#a@b",
            "about:blank",
        ] {
            assert_eq!(storable_url(url), url);
            assert_eq!(without_credentials(url), None);
        }
    }

    #[test]
    fn restored_window_stays_on_the_screen() {
        let screen = (0, 25, 1440, 875);
        assert_eq!(fit((100, 50, 800, 600), screen), (100, 50, 800, 600));
        // Немного выходит за край: так его поставил пользователь.
        for bounds in [
            (100, 500, 800, 600),
            (-600, 25, 800, 600),
            (1240, 860, 800, 600),
        ] {
            assert_eq!(fit(bounds, screen), bounds);
        }
        assert_eq!(fit((1241, 100, 800, 600), screen), (640, 100, 800, 600));
        assert_eq!(fit((100, 861, 800, 600), screen), (100, 300, 800, 600));
        // Остался от монитора справа и от монитора слева.
        assert_eq!(fit((2000, 100, 800, 600), screen), (640, 100, 800, 600));
        assert_eq!(fit((-900, -200, 800, 600), screen), (0, 25, 800, 600));
        // Больше экрана и испорченный размер.
        assert_eq!(fit((0, 0, 3000, 2000), screen), screen);
        assert_eq!(fit((10, 30, 0, -5), screen), (10, 30, 400, 300));
        assert_eq!(
            fit((i32::MAX, i32::MIN, 800, 600), screen),
            (640, 25, 800, 600)
        );
    }

    #[test]
    fn two_early_crashes_make_a_loop() {
        assert!(!LastExit::Clean.is_crash_loop());
        assert!(!LastExit::Late.is_crash_loop());
        assert!(!LastExit::Early(1).is_crash_loop());
        assert!(LastExit::Early(2).is_crash_loop());
    }
}
