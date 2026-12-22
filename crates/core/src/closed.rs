//! Недавно закрытые вкладки и окна (Cmd+Shift+T). Чистая логика без CEF; хранится только в
//! памяти, сессии на диске — этап 2.

use crate::is_new_tab_url;
use crate::tabs::{Tab, Window, WindowId};

/// Сколько закрытых вкладок и окон помним.
pub const MAX_CLOSED: usize = 25;

/// Что нужно, чтобы открыть вкладку заново. Историю переходов CEF отдаёт только на
/// чтение, вернуть её в новую вкладку нельзя (docs/tabs.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub muted: bool,
}

impl From<&Tab> for SavedTab {
    fn from(tab: &Tab) -> Self {
        Self {
            url: tab.url.clone(),
            title: tab.title.clone(),
            pinned: tab.pinned,
            muted: tab.muted,
        }
    }
}

/// Прямоугольник окна на экране в точках: x, y, ширина, высота.
pub type Bounds = (i32, i32, i32, i32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    Tab {
        window: WindowId,
        index: usize,
        tab: SavedTab,
    },
    Window {
        id: WindowId,
        tabs: Vec<SavedTab>,
        /// Позиция активной вкладки.
        active: usize,
        bounds: Option<Bounds>,
    },
}

/// Стопка закрытого: последнее закрытое восстанавливается первым.
#[derive(Debug, Default)]
pub struct ClosedStack {
    items: Vec<Closed>,
}

impl ClosedStack {
    pub const fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Запоминает вкладку `tab`, которая стояла в окне `window` на позиции `index`.
    /// Пустые новые вкладки пропускает, как Chrome: восстанавливать в них нечего.
    pub fn push_tab(&mut self, window: WindowId, index: usize, tab: &Tab) {
        if !is_new_tab_url(&tab.url) {
            self.push(Closed::Tab {
                window,
                index,
                tab: tab.into(),
            });
        }
    }

    /// Запоминает закрытое окно целиком, если в нём было что-то кроме новых вкладок.
    pub fn push_window(&mut self, window: &Window, bounds: Option<Bounds>) {
        if window.tabs().iter().all(|tab| is_new_tab_url(&tab.url)) {
            return;
        }
        self.push(Closed::Window {
            id: window.id,
            tabs: window.tabs().iter().map(SavedTab::from).collect(),
            active: window
                .active_tab()
                .and_then(|id| window.index_of(id))
                .unwrap_or(0),
            bounds,
        });
    }

    fn push(&mut self, item: Closed) {
        if self.items.len() == MAX_CLOSED {
            self.items.remove(0);
        }
        self.items.push(item);
    }

    /// Последнее закрытое.
    pub fn pop(&mut self) -> Option<Closed> {
        self.items.pop()
    }

    /// Окно `old` восстановлено под номером `new`: вкладки, закрытые в нём раньше,
    /// вернутся в него.
    pub fn window_restored(&mut self, old: WindowId, new: WindowId) {
        for item in &mut self.items {
            if let Closed::Tab { window, .. } = item
                && *window == old
            {
                *window = new;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NEW_TAB_URL;
    use crate::tabs::{Insert, TabId};

    fn tab(id: u64) -> Tab {
        Tab::new(TabId(id), format!("https://{id}.example/"))
    }

    fn url(item: Option<Closed>) -> Option<String> {
        match item? {
            Closed::Tab { tab, .. } => Some(tab.url),
            Closed::Window { .. } => None,
        }
    }

    #[test]
    fn last_closed_comes_first_and_old_ones_are_dropped() {
        let mut stack = ClosedStack::new();
        for id in 1..=30 {
            stack.push_tab(WindowId(1), 0, &tab(id));
        }
        for id in (6..=30).rev() {
            assert_eq!(url(stack.pop()), Some(format!("https://{id}.example/")));
        }
        assert!(stack.is_empty());
        assert_eq!(stack.pop(), None);
    }

    #[test]
    fn empty_new_tabs_are_not_remembered() {
        let mut stack = ClosedStack::new();
        stack.push_tab(WindowId(1), 0, &Tab::new(TabId(1), NEW_TAB_URL));
        let mut window = Window::new(WindowId(1));
        window.insert(Tab::new(TabId(1), NEW_TAB_URL), Insert::End, true);
        stack.push_window(&window, None);
        assert!(stack.is_empty());
    }

    #[test]
    fn window_keeps_order_active_and_pinned() {
        let mut window = Window::new(WindowId(7));
        for id in 1..=3 {
            window.insert(tab(id), Insert::End, false);
        }
        window.set_pinned(TabId(3), true);
        window.activate(TabId(2));
        let mut stack = ClosedStack::new();
        stack.push_window(&window, Some((1, 2, 3, 4)));
        let Some(Closed::Window {
            id,
            tabs,
            active,
            bounds,
        }) = stack.pop()
        else {
            panic!("expected a window");
        };
        assert_eq!((id, active, bounds), (WindowId(7), 2, Some((1, 2, 3, 4))));
        let urls: Vec<_> = tabs
            .iter()
            .map(|tab| (tab.url.as_str(), tab.pinned))
            .collect();
        assert_eq!(
            urls,
            [
                ("https://3.example/", true),
                ("https://1.example/", false),
                ("https://2.example/", false)
            ]
        );
    }

    #[test]
    fn tabs_follow_their_restored_window() {
        let mut stack = ClosedStack::new();
        stack.push_tab(WindowId(1), 4, &tab(1));
        stack.push_tab(WindowId(2), 0, &tab(2));
        stack.window_restored(WindowId(1), WindowId(9));
        assert!(matches!(
            stack.pop(),
            Some(Closed::Tab {
                window: WindowId(2),
                ..
            })
        ));
        assert!(matches!(
            stack.pop(),
            Some(Closed::Tab {
                window: WindowId(9),
                index: 4,
                ..
            })
        ));
    }
}
