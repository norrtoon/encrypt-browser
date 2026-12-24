//! Данные, импортированные из другого браузера (без привязки к формату источника).

use std::time::SystemTime;

/// Закладка или папка закладок.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedBookmark {
    /// Заголовок; пустая строка, если в источнике его нет.
    pub title: String,
    /// Дата добавления, если известна.
    pub date_added: Option<SystemTime>,
    pub kind: BookmarkKind,
}

/// Закладка — это ссылка или папка с вложенными закладками.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarkKind {
    Url(String),
    Folder(Vec<ImportedBookmark>),
}

impl ImportedBookmark {
    /// Число ссылок в узле, включая вложенные папки.
    pub fn url_count(&self) -> usize {
        match &self.kind {
            BookmarkKind::Url(_) => 1,
            BookmarkKind::Folder(children) => children.iter().map(Self::url_count).sum(),
        }
    }
}

/// Все закладки профиля, разложенные по стандартным корням.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedBookmarks {
    /// Панель закладок (Chrome: `bookmark_bar`, Firefox: `toolbar_____`).
    pub toolbar: Vec<ImportedBookmark>,
    /// Меню закладок (только Firefox: `menu________`).
    pub menu: Vec<ImportedBookmark>,
    /// Прочие закладки (Chrome: `other`, Firefox: `unfiled_____`).
    pub other: Vec<ImportedBookmark>,
    /// Мобильные закладки (Chrome: `synced`, Firefox: `mobile______`).
    pub mobile: Vec<ImportedBookmark>,
}

impl ImportedBookmarks {
    fn roots(&self) -> [&[ImportedBookmark]; 4] {
        [&self.toolbar, &self.menu, &self.other, &self.mobile]
    }

    /// Нет ни одного узла ни в одном корне.
    pub fn is_empty(&self) -> bool {
        self.roots().iter().all(|r| r.is_empty())
    }

    /// Общее число ссылок во всех корнях.
    pub fn url_count(&self) -> usize {
        self.roots()
            .iter()
            .flat_map(|r| r.iter())
            .map(ImportedBookmark::url_count)
            .sum()
    }
}

/// Запись истории: один URL со сводкой по визитам.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedHistoryEntry {
    pub url: String,
    /// Заголовок; пустая строка, если в источнике его нет.
    pub title: String,
    pub last_visit: Option<SystemTime>,
    pub visit_count: u32,
}

/// Открытая вкладка.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedTab {
    /// Текущий URL вкладки (активная запись её истории).
    pub url: String,
    pub title: String,
    /// Номер окна в [`ImportedSession::windows`].
    pub window: usize,
    /// Порядок вкладки в окне, с нуля.
    pub index: usize,
    pub pinned: bool,
    /// Номер группы в [`ImportedWindow::groups`].
    pub group: Option<usize>,
}

/// Группа вкладок (Chrome / Edge / Brave / Safari).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedTabGroup {
    /// Название; пустая строка, если его не задали.
    pub title: String,
    /// `None`, если цвет неизвестен.
    pub color: Option<TabGroupColor>,
    /// Группа свёрнута.
    pub collapsed: bool,
}

/// Цвета групп вкладок Chromium.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabGroupColor {
    Grey,
    Blue,
    Red,
    Yellow,
    Green,
    Pink,
    Purple,
    Cyan,
    Orange,
}

/// Окно с вкладками.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedWindow {
    pub tabs: Vec<ImportedTab>,
    /// Индекс активной вкладки в `tabs`, если известен.
    pub selected_tab: Option<usize>,
    /// Группы, в которых есть вкладки, по порядку появления.
    pub groups: Vec<ImportedTabGroup>,
}

/// Сессия: окна с открытыми вкладками.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedSession {
    pub windows: Vec<ImportedWindow>,
}

impl ImportedSession {
    /// Общее число вкладок во всех окнах.
    pub fn tab_count(&self) -> usize {
        self.windows.iter().map(|w| w.tabs.len()).sum()
    }
}

/// Всё, что удалось импортировать из одного профиля.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedProfileData {
    pub bookmarks: ImportedBookmarks,
    pub history: Vec<ImportedHistoryEntry>,
    /// `None`, если файла сессии нет или его не удалось прочитать
    /// (тогда причина в `session_problem`).
    pub session: Option<ImportedSession>,
    /// Почему не прочитаны вкладки. Остальные данные при этом импортированы.
    pub session_problem: Option<SessionProblem>,
}

/// Причина, по которой вкладки не импортированы.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SessionProblem {
    /// Браузер хранит вкладки зашифрованными.
    Encrypted,
    /// Система не пускает к файлу вкладок.
    AccessDenied,
    /// Файл повреждён или не читается; текст ошибки для журнала.
    Unreadable(String),
}
