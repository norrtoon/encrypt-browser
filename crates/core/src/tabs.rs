//! Модель вкладок одного окна: порядок, активная вкладка, закреплённые вкладки и выбор
//! следующей активной при закрытии (как в Chrome). Чистая логика без CEF: движок хранит
//! по вкладке свой браузер и синхронизирует его с этой моделью (docs/tabs.md).

use serde::{Deserialize, Serialize};

/// Идентификатор вкладки. Уникален в пределах запуска браузера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

/// Идентификатор окна. Уникален в пределах запуска браузера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WindowId(pub u64);

/// Выдаёт идентификаторы по порядку, начиная с 1.
#[derive(Debug, Default)]
pub struct IdGen {
    last: u64,
}

impl IdGen {
    pub const fn new() -> Self {
        Self { last: 0 }
    }

    pub fn next_tab(&mut self) -> TabId {
        self.last += 1;
        TabId(self.last)
    }

    pub fn next_window(&mut self) -> WindowId {
        self.last += 1;
        WindowId(self.last)
    }
}

/// Состояние вкладки, которое видит интерфейс.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    /// Адрес иконки сайта, если известен.
    pub favicon: Option<String>,
    /// Цвет сайта `#rrggbb`: заданный сайтом (`site_color`), иначе цвет значка
    /// (`icon_color`).
    pub site_color: Option<String>,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub pinned: bool,
    /// На вкладке играет звук.
    pub audible: bool,
    pub muted: bool,
    /// Вкладка, из которой открыта эта (ссылка, `window.open`). Нужна, чтобы при
    /// закрытии вернуться туда, откуда пришли. Интерфейсу не передаётся.
    #[serde(skip)]
    pub opener: Option<TabId>,
}

impl Tab {
    pub fn new(id: TabId, url: impl Into<String>) -> Self {
        Self {
            id,
            url: url.into(),
            title: String::new(),
            favicon: None,
            site_color: None,
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            pinned: false,
            audible: false,
            muted: false,
            opener: None,
        }
    }
}

/// Куда вставить новую вкладку.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insert {
    /// В конец (Cmd+T, «+»).
    End,
    /// Правее вкладки-источника и уже открытых из неё вкладок, как в Chrome для ссылок.
    /// Если источника нет, то в конец.
    AfterOpener,
    /// На позицию (с учётом границы закреплённых вкладок).
    At(usize),
}

/// Окно с упорядоченными вкладками.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub id: WindowId,
    /// Приватное окно: его вкладки не попадают ни в историю, ни в сессию, ни в список
    /// закрытых. Интерфейса у таких окон ещё нет.
    #[serde(skip)]
    pub private: bool,
    tabs: Vec<Tab>,
    active_tab: Option<TabId>,
}

impl Window {
    pub const fn new(id: WindowId) -> Self {
        Self {
            id,
            private: false,
            tabs: Vec::new(),
            active_tab: None,
        }
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_tab(&self) -> Option<TabId> {
        self.active_tab
    }

    pub fn active(&self) -> Option<&Tab> {
        self.active_tab.and_then(|id| self.tab(id))
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// Вкладка на позиции `index` (Cmd+1…8).
    pub fn tab_at(&self, index: usize) -> Option<TabId> {
        self.tabs.get(index).map(|tab| tab.id)
    }

    /// Последняя вкладка (Cmd+9).
    pub fn last_tab(&self) -> Option<TabId> {
        self.tabs.last().map(|tab| tab.id)
    }

    /// Соседняя вкладка по кругу: `step` = 1 — следующая (Ctrl+Tab), −1 — предыдущая.
    pub fn neighbor_of_active(&self, step: isize) -> Option<TabId> {
        let len = self.tabs.len() as isize;
        let index = self.index_of(self.active_tab?)? as isize;
        (len > 0).then(|| self.tabs[(index + step).rem_euclid(len) as usize].id)
    }

    /// Сколько вкладок закреплено (они всегда стоят в начале).
    fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|tab| tab.pinned).count()
    }

    /// Допустимые позиции для вкладки: закреплённые — среди закреплённых, остальные —
    /// после них. `len` — число вкладок без перемещаемой.
    fn clamp_index(&self, index: usize, pinned: bool, pinned_count: usize, len: usize) -> usize {
        if pinned {
            index.min(pinned_count)
        } else {
            index.clamp(pinned_count, len)
        }
    }

    /// Вставляет вкладку и возвращает её позицию. `activate` — сделать её активной.
    /// Первая вкладка окна становится активной всегда. Если вкладка с таким
    /// идентификатором уже есть, ничего не меняет и возвращает `None`.
    pub fn insert(&mut self, tab: Tab, at: Insert, activate: bool) -> Option<usize> {
        if self.tab(tab.id).is_some() {
            return None;
        }
        let pinned_count = self.pinned_count();
        let len = self.tabs.len();
        let wanted = match at {
            Insert::End => len,
            Insert::At(index) => index,
            Insert::AfterOpener => match tab.opener.and_then(|opener| self.index_of(opener)) {
                Some(opener_index) => {
                    // Правее источника и подряд идущих вкладок, открытых из него.
                    let opener = self.tabs[opener_index].id;
                    let mut index = opener_index + 1;
                    while index < len && self.tabs[index].opener == Some(opener) {
                        index += 1;
                    }
                    index
                }
                None => len,
            },
        };
        let index = self.clamp_index(wanted, tab.pinned, pinned_count, len);
        let id = tab.id;
        self.tabs.insert(index, tab);
        if activate || self.active_tab.is_none() {
            self.active_tab = Some(id);
        }
        Some(index)
    }

    /// Делает вкладку активной. `false`, если такой нет.
    pub fn activate(&mut self, id: TabId) -> bool {
        if self.tab(id).is_none() {
            return false;
        }
        if self.active_tab != Some(id) {
            // Пользователь ушёл на другую вкладку сам: как в Chrome, связи «открыта из»
            // больше не влияют на выбор при закрытии.
            for tab in &mut self.tabs {
                tab.opener = None;
            }
        }
        self.active_tab = Some(id);
        true
    }

    /// Закрывает вкладку и возвращает её. Если она была активной, активной становится
    /// следующая по правилам Chrome (`next_active_after_close`).
    pub fn close(&mut self, id: TabId) -> Option<Tab> {
        let index = self.index_of(id)?;
        if self.active_tab == Some(id) {
            self.active_tab = self.next_active_after_close(index);
        }
        let tab = self.tabs.remove(index);
        // Вкладки, открытые из закрытой, теперь ни к чему не привязаны.
        for other in &mut self.tabs {
            if other.opener == Some(id) {
                other.opener = None;
            }
        }
        Some(tab)
    }

    /// Какая вкладка станет активной, если закрыть активную вкладку на позиции `index`:
    /// 1. если её открыли из другой вкладки — соседняя вкладка, открытая из того же
    ///    источника (сначала справа, потом слева), иначе сам источник;
    /// 2. иначе вкладка справа, а если закрывается последняя — слева.
    fn next_active_after_close(&self, index: usize) -> Option<TabId> {
        let closing = &self.tabs[index];
        if let Some(opener) = closing.opener {
            let sibling = |i: &usize| self.tabs[*i].opener == Some(opener);
            let right = (index + 1..self.tabs.len()).find(sibling);
            let left = (0..index).rev().find(sibling);
            if let Some(i) = right.or(left) {
                return Some(self.tabs[i].id);
            }
            if self.tab(opener).is_some() {
                return Some(opener);
            }
        }
        if index + 1 < self.tabs.len() {
            Some(self.tabs[index + 1].id)
        } else if index > 0 {
            Some(self.tabs[index - 1].id)
        } else {
            None
        }
    }

    /// Перемещает вкладку на позицию `index` (в пределах своей группы: закреплённые
    /// или обычные). Возвращает итоговую позицию.
    pub fn move_tab(&mut self, id: TabId, index: usize) -> Option<usize> {
        let from = self.index_of(id)?;
        let tab = self.tabs.remove(from);
        let pinned_count = self.pinned_count();
        let to = self.clamp_index(index, tab.pinned, pinned_count, self.tabs.len());
        self.tabs.insert(to, tab);
        Some(to)
    }

    /// Закрепляет или открепляет вкладку. Закреплённая встаёт в конец закреплённых,
    /// открепленная — сразу после них. Возвращает итоговую позицию.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) -> Option<usize> {
        let from = self.index_of(id)?;
        if self.tabs[from].pinned == pinned {
            return Some(from);
        }
        let mut tab = self.tabs.remove(from);
        tab.pinned = pinned;
        let to = self.pinned_count();
        self.tabs.insert(to, tab);
        Some(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(window: &Window) -> Vec<u64> {
        window.tabs().iter().map(|tab| tab.id.0).collect()
    }

    /// Окно с вкладками 1..=n, активна первая.
    fn window_with(n: u64) -> Window {
        let mut window = Window::new(WindowId(100));
        for id in 1..=n {
            window.insert(Tab::new(TabId(id), "about:blank"), Insert::End, false);
        }
        window
    }

    fn child(id: u64, opener: u64) -> Tab {
        Tab {
            opener: Some(TabId(opener)),
            ..Tab::new(TabId(id), "about:blank")
        }
    }

    #[test]
    fn id_gen_is_monotonic() {
        let mut ids = IdGen::default();
        assert_eq!(ids.next_window(), WindowId(1));
        assert_eq!(ids.next_tab(), TabId(2));
        assert_eq!(ids.next_tab(), TabId(3));
    }

    #[test]
    fn first_tab_becomes_active() {
        let window = window_with(3);
        assert_eq!(ids(&window), [1, 2, 3]);
        assert_eq!(window.active_tab(), Some(TabId(1)));
    }

    #[test]
    fn insert_rejects_duplicates_and_clamps_index() {
        let mut window = window_with(2);
        assert_eq!(
            window.insert(Tab::new(TabId(1), "x"), Insert::End, true),
            None
        );
        assert_eq!(
            window.insert(Tab::new(TabId(3), "x"), Insert::At(99), true),
            Some(2)
        );
        assert_eq!(
            window.insert(Tab::new(TabId(4), "x"), Insert::At(0), false),
            Some(0)
        );
        assert_eq!(ids(&window), [4, 1, 2, 3]);
        assert_eq!(window.active_tab(), Some(TabId(3)));
    }

    #[test]
    fn links_open_after_opener_and_its_children() {
        let mut window = window_with(3);
        window.insert(child(4, 1), Insert::AfterOpener, false);
        window.insert(child(5, 1), Insert::AfterOpener, false);
        assert_eq!(ids(&window), [1, 4, 5, 2, 3]);
        // Без источника — в конец.
        window.insert(child(6, 42), Insert::AfterOpener, false);
        assert_eq!(ids(&window), [1, 4, 5, 2, 3, 6]);
    }

    #[test]
    fn closing_active_selects_right_then_left() {
        let mut window = window_with(3);
        window.activate(TabId(2));
        assert_eq!(window.close(TabId(2)).map(|t| t.id), Some(TabId(2)));
        assert_eq!(window.active_tab(), Some(TabId(3)));
        assert_eq!(window.close(TabId(3)).map(|t| t.id), Some(TabId(3)));
        assert_eq!(window.active_tab(), Some(TabId(1)));
        window.close(TabId(1));
        assert_eq!(window.active_tab(), None);
        assert!(window.is_empty());
    }

    #[test]
    fn closing_inactive_keeps_active() {
        let mut window = window_with(3);
        window.activate(TabId(3));
        window.close(TabId(1));
        assert_eq!(window.active_tab(), Some(TabId(3)));
        assert_eq!(window.close(TabId(42)), None);
    }

    #[test]
    fn closing_child_returns_to_sibling_then_opener() {
        let mut window = window_with(3);
        window.insert(child(4, 1), Insert::AfterOpener, false);
        window.insert(child(5, 1), Insert::AfterOpener, true);
        assert_eq!(ids(&window), [1, 4, 5, 2, 3]);
        // Активна 5: соседа справа из той же группы нет, слева есть 4.
        window.close(TabId(5));
        assert_eq!(window.active_tab(), Some(TabId(4)));
        // Активна 4 (без ручного переключения связь ещё есть): соседей нет → источник.
        window.close(TabId(4));
        assert_eq!(window.active_tab(), Some(TabId(1)));
    }

    #[test]
    fn manual_activation_forgets_openers() {
        let mut window = window_with(3);
        window.insert(child(4, 3), Insert::AfterOpener, true);
        assert_eq!(ids(&window), [1, 2, 3, 4]);
        window.activate(TabId(2));
        window.activate(TabId(4));
        // Связь с 3 забыта: при закрытии 4 выбирается сосед справа, а не источник.
        window.insert(Tab::new(TabId(5), "x"), Insert::End, false);
        window.close(TabId(4));
        assert_eq!(window.active_tab(), Some(TabId(5)));
    }

    #[test]
    fn closing_opener_detaches_children() {
        let mut window = window_with(2);
        window.insert(child(3, 1), Insert::AfterOpener, false);
        window.close(TabId(1));
        assert_eq!(window.tab(TabId(3)).and_then(|t| t.opener), None);
    }

    #[test]
    fn activate_unknown_tab_fails() {
        let mut window = window_with(1);
        assert!(!window.activate(TabId(9)));
        assert_eq!(window.active_tab(), Some(TabId(1)));
    }

    #[test]
    fn moves_tabs_with_clamping() {
        let mut window = window_with(4);
        assert_eq!(window.move_tab(TabId(1), 2), Some(2));
        assert_eq!(ids(&window), [2, 3, 1, 4]);
        assert_eq!(window.move_tab(TabId(2), 99), Some(3));
        assert_eq!(ids(&window), [3, 1, 4, 2]);
        assert_eq!(window.move_tab(TabId(9), 0), None);
    }

    #[test]
    fn pinned_tabs_stay_in_front() {
        let mut window = window_with(4);
        assert_eq!(window.set_pinned(TabId(3), true), Some(0));
        assert_eq!(window.set_pinned(TabId(4), true), Some(1));
        assert_eq!(ids(&window), [3, 4, 1, 2]);
        // Обычную вкладку нельзя поставить среди закреплённых, и наоборот.
        assert_eq!(window.move_tab(TabId(2), 0), Some(2));
        assert_eq!(window.move_tab(TabId(3), 99), Some(1));
        assert_eq!(ids(&window), [4, 3, 2, 1]);
        // Новая обычная вкладка не встаёт перед закреплёнными.
        window.insert(Tab::new(TabId(5), "x"), Insert::At(0), false);
        assert_eq!(ids(&window), [4, 3, 5, 2, 1]);
        // Открепленная встаёт сразу после закреплённых.
        assert_eq!(window.set_pinned(TabId(4), false), Some(1));
        assert_eq!(ids(&window), [3, 4, 5, 2, 1]);
        assert_eq!(window.set_pinned(TabId(3), true), Some(0));
    }

    #[test]
    fn navigation_helpers() {
        let mut window = window_with(3);
        assert_eq!(window.tab_at(1), Some(TabId(2)));
        assert_eq!(window.tab_at(5), None);
        assert_eq!(window.last_tab(), Some(TabId(3)));
        assert_eq!(window.neighbor_of_active(1), Some(TabId(2)));
        assert_eq!(window.neighbor_of_active(-1), Some(TabId(3)));
        window.activate(TabId(3));
        assert_eq!(window.neighbor_of_active(1), Some(TabId(1)));
        assert_eq!(Window::new(WindowId(1)).neighbor_of_active(1), None);
    }

    #[test]
    fn serializes_for_ui() {
        let mut tab = Tab::new(TabId(7), "https://a.b/");
        tab.opener = Some(TabId(1));
        let json = serde_json::to_string(&tab).expect("tab serializes");
        assert_eq!(
            json,
            r#"{"id":7,"url":"https://a.b/","title":"","favicon":null,"siteColor":null,"loading":false,"canGoBack":false,"canGoForward":false,"pinned":false,"audible":false,"muted":false}"#
        );
    }
}
