//! Окно браузера на CEF Views: сверху служебная вьюшка с интерфейсом, под ней вкладки.
//! Каждая вкладка — своя Alloy BrowserView, видна только активная (docs/tabs.md). Окон
//! может быть несколько, у каждого своя полоса и свои вкладки (docs/windows.md).
//! Основано на примере cefsimple из cef-rs 158.1.1.
//!
//! У вьюшек разные `Client`: [`UiClient`] принимает команды интерфейса, [`SiteClient`]
//! (по одному на вкладку) сообщает о навигации сайта и не принимает process messages.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Instant, SystemTime};

use cef::*;
use encrypt_core::closed::{Closed, ClosedStack};
use encrypt_core::icon_color::{self, IconColors};
use encrypt_core::session::{Bounds, SavedTab, SavedWindow};
use encrypt_core::tabs::{IdGen, Insert, Tab, TabId, Window as TabStrip, WindowId};
use encrypt_core::{NEW_TAB_URL, OwnPage, is_new_tab_url};
use encrypt_ipc::{COMMAND_MESSAGE, Command, Event, UI_START_URL};
use encrypt_platform::{macos, macos_hint, macos_window};
use encrypt_search::{Destination, SearchSettings, destination};
use encrypt_storage::Storage;
use encrypt_storage::settings::Settings;

use super::scheme;
use crate::Config;
use crate::ui_url::{DEV_ORIGIN_SWITCH, is_ui_url, origin_of};

mod bookmarks;
mod downloads;
mod duet;
mod history;
pub use bookmarks::star_active;
mod media;
mod pages;
mod popup;
mod session;
mod settings;
mod suggest;

use pages::PageClient;
pub use pages::open_page;
use settings::{Preferences, new_tab_url};
pub use settings::{search_engine_names, select_search_engine, selected_search_engine};

/// Стиль окна: Chrome style (по умолчанию в CEF). Вкладки в нём — Alloy, потому что
/// Chrome-style вьюшка в окне может быть только одна (docs/tabs.md).
const WINDOW_RUNTIME_STYLE: RuntimeStyle = RuntimeStyle::DEFAULT;

/// Стиль вьюшек вкладок и всплывающих окон сайтов.
const TAB_RUNTIME_STYLE: RuntimeStyle = RuntimeStyle::ALLOY;

/// Стиль служебной вьюшки интерфейса.
const UI_RUNTIME_STYLE: RuntimeStyle = RuntimeStyle::ALLOY;

/// Высота полосы вкладок в точках. По ней же выравниваются кнопки окна («светофор»).
/// Должна совпадать с `.strip` в ui/src/chrome/TabStrip.svelte.
const TAB_STRIP_HEIGHT: i32 = 40;

/// Высота полосы интерфейса: полоса вкладок, панель навигации (40, `.nav` в
/// ui/src/chrome/NavBar.svelte), закладки (32) и нижняя граница (1).
const UI_BAR_HEIGHT: i32 = TAB_STRIP_HEIGHT + 40 + 32 + 1;

/// Подсказка о выходе из полноэкранного режима: сколько видна и сколько ждать, пока она
/// погаснет (длительность `FADE` в platform/src/macos_hint.rs с запасом).
const HINT_MS: i64 = 2500;
const HINT_FADE_MS: i64 = 300;

/// Сколько держать Esc, чтобы выйти из полноэкранного режима окна (docs/fullscreen.md).
const ESC_HOLD_MS: i64 = 500;

/// Windows virtual key code клавиши Escape (`VKEY_ESCAPE`).
const VK_ESCAPE: i32 = 0x1B;

/// Shift, Control, Alt (Option) и Command в `cef_event_flags_t`
/// (include/internal/cef_types_input.h). Esc с ними — другое сочетание.
const MODIFIER_FLAGS: u32 = (1 << 1) | (1 << 2) | (1 << 3) | (1 << 7);

/// `EVENTFLAG_COMMAND_DOWN`.
const COMMAND_FLAG: u32 = 1 << 7;

/// `EVENTFLAG_CONTROL_DOWN` и `EVENTFLAG_SHIFT_DOWN`.
const CONTROL_FLAG: u32 = 1 << 2;
const SHIFT_FLAG: u32 = 1 << 1;

/// Windows virtual key code клавиши Tab (`VKEY_TAB`).
const VK_TAB: i32 = 0x09;

/// Windows virtual key codes цифр `1`…`9` (`VKEY_1`…`VKEY_9`).
const VK_DIGITS: std::ops::RangeInclusive<i32> = 0x31..=0x39;

/// `EVENTFLAG_IS_REPEAT`: автоповтор зажатой клавиши.
const REPEAT_FLAG: u32 = 1 << 13;

/// Браузер вкладки: вьюшка есть сразу, браузер появляется в `on_after_created`.
#[derive(Clone)]
struct TabView {
    id: TabId,
    view: BrowserView,
    browser: Option<Browser>,
    /// Переход из адресной строки, на который сайт ещё не ответил.
    navigating: bool,
    theme: ThemeColor,
    /// Посещение, записанное в историю последним.
    last_visit: Option<history::LastVisit>,
    bookmark_undo: encrypt_storage::bookmarks::Undo,
    /// Вкладка из прошлого запуска, её страница ещё не открылась. Это не новое посещение.
    restored: bool,
}

/// Задал ли сайт цвет сам (`theme-color`). Цвет значка нужен, только если не задал.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeColor {
    /// HTML страницы ещё не прочитан.
    Unknown,
    Missing,
    Set,
}

/// Окно браузера: полоса интерфейса и вкладки.
struct WindowState {
    id: WindowId,
    window: Option<Window>,
    /// Служебная вьюшка интерфейса. Команды окну принимаются только от неё.
    ui: Option<Browser>,
    /// Модель вкладок.
    strip: TabStrip,
    /// Общий горизонтальный контейнер. Порядок в паре независим от полосы вкладок.
    content: Option<Panel>,
    pair: Option<[TabId; 2]>,
    /// Вьюшки вкладок. У восстановленной вкладки, на которую ещё не переходили, её нет.
    tabs: Vec<TabView>,
    /// Окно закрывается: вкладки закрываются вместе с ним, а не по одной.
    closing: bool,
    /// Последнее место на экране не в полноэкранном режиме, для восстановления окна.
    last_bounds: Option<Bounds>,
    /// Окно входит в полноэкранный режим или выходит из него: размеры промежуточные.
    in_transition: bool,
    /// Активная вкладка в полноэкранном режиме Fullscreen API (видео, элемент).
    /// `on_fullscreen_mode_change` приходит раньше, чем `host.is_fullscreen()` начинает
    /// возвращать `true`, поэтому учитываем оба признака.
    content_fullscreen: bool,
    /// Окно перешло в полноэкранный режим из-за страницы: при выходе страницы окно
    /// возвращается в обычный режим.
    window_fullscreen_for_content: bool,
    /// Области полосы вкладок, за которые перетаскивается окно.
    drag_regions: Vec<DraggableRegion>,
    /// Окошко интерфейса поверх страницы. Появляется, когда впервые понадобилось.
    popup: Option<popup::Popup>,
    popup_input: bool,
    /// Номер показанной подсказки: устаревшие задачи новую подсказку не трогают.
    hint: u64,
}

impl WindowState {
    fn new(id: WindowId) -> Self {
        Self {
            id,
            window: None,
            ui: None,
            strip: TabStrip::new(id),
            content: None,
            pair: None,
            tabs: Vec::new(),
            closing: false,
            last_bounds: None,
            in_transition: false,
            content_fullscreen: false,
            window_fullscreen_for_content: false,
            drag_regions: Vec::new(),
            popup: None,
            popup_input: false,
            hint: 0,
        }
    }

    fn browser(&self, tab: TabId) -> Option<Browser> {
        self.tabs
            .iter()
            .find(|view| view.id == tab)
            .and_then(|view| view.browser.clone())
    }

    fn unpair_closed(&mut self, id: TabId, was_active: bool) {
        if let Some([left, right]) = self.pair.filter(|pair| pair.contains(&id)) {
            self.pair = None;
            if was_active {
                self.strip.activate(if left == id { right } else { left });
            }
        }
    }

    fn visible_pair(&self) -> Option<[TabId; 2]> {
        let active = self.strip.active_tab()?;
        self.pair.filter(|ids| {
            ids.contains(&active) && ids.iter().all(|id| self.strip.tab(*id).is_some())
        })
    }

    fn active_browser(&self) -> Option<Browser> {
        self.browser(self.strip.active_tab()?)
    }
}

/// Окна, браузеры и замеры старта. Все обращения идут из UI-потока CEF; блокировку нельзя
/// держать во время вызовов CEF: они могут сразу вызвать колбэки.
#[derive(Default)]
struct State {
    browsers: Vec<Browser>,
    /// Окна браузера по давности: последнее — то, что было активным позже всех.
    windows: Vec<WindowState>,
    /// Всплывающие окна сайтов: без полосы интерфейса и вкладок.
    popups: Vec<(WindowId, Window)>,
    /// Всплывающее окно, которое сейчас активно.
    active_popup: Option<WindowId>,
    ids: IdGen,
    /// Закрытые вкладки и окна для Cmd+Shift+T.
    closed: ClosedStack,
    /// Подсказки той адресной строки, где стоит фокус, и сколько раз он там был.
    suggestions: Option<suggest::Session>,
    suggestion_sessions: u64,
    /// Цвета значков сайтов.
    icon_colors: IconColors,
    prefs: Preferences,
    session: session::SessionSaver,
    /// База профиля. `None` — ещё не открыта: до `on_context_initialized` неизвестно, не
    /// работает ли с профилем другая копия.
    storage: Option<Storage>,
    bookmarks: Vec<encrypt_core::bookmarks::Bookmark>,
    ui_url: String,
    app_name: String,
    dev_origin: Option<String>,
    started_at: Option<Instant>,
    first_window_logged: bool,
    first_load_logged: bool,
    window_size: (i32, i32),
    /// Замер новой вкладки (`ENCRYPT_DEBUG_TABS`): вкладка и момент команды.
    new_tab_timer: Option<(TabId, Instant)>,
}

impl State {
    fn window(&self, id: WindowId) -> Option<&WindowState> {
        self.windows.iter().find(|window| window.id == id)
    }

    fn window_mut(&mut self, id: WindowId) -> Option<&mut WindowState> {
        self.windows.iter_mut().find(|window| window.id == id)
    }

    /// Окно, в котором стоит вкладка.
    fn window_of(&self, tab: TabId) -> Option<&WindowState> {
        self.windows
            .iter()
            .find(|window| window.strip.tab(tab).is_some())
    }

    fn window_of_mut(&mut self, tab: TabId) -> Option<&mut WindowState> {
        self.windows
            .iter_mut()
            .find(|window| window.strip.tab(tab).is_some())
    }

    /// Окно, которому принадлежит браузер (вкладка или интерфейс). `None` — всплывающее.
    fn window_of_browser(&self, browser: &Browser) -> Option<&WindowState> {
        self.windows.iter().find(|window| {
            same(browser, window.ui.as_ref())
                || window
                    .tabs
                    .iter()
                    .any(|tab| same(browser, tab.browser.as_ref()))
        })
    }

    /// Последнее активное окно браузера.
    fn recent_window(&self) -> Option<&WindowState> {
        self.windows.last()
    }

    /// Окно браузера, к которому относятся меню и сочетания. `None`, если активно
    /// всплывающее окно сайта: вкладок у него нет.
    fn active_window(&self) -> Option<&WindowState> {
        match self.active_popup {
            Some(_) => None,
            None => self.recent_window(),
        }
    }

    /// Активное окно CEF, в том числе всплывающее.
    fn active_cef_window(&self) -> Option<Window> {
        match self.active_popup {
            Some(id) => self
                .popups
                .iter()
                .find(|(popup, _)| *popup == id)
                .map(|(_, window)| window.clone()),
            None => self.recent_window()?.window.clone(),
        }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn log_startup(event: &str) {
    if let Some(started_at) = state().started_at {
        eprintln!(
            "[encrypt] startup: {event} in {} ms",
            started_at.elapsed().as_millis()
        );
    }
}

fn debug_tabs() -> bool {
    std::env::var_os("ENCRYPT_DEBUG_TABS").is_some()
}

fn same(a: &Browser, b: Option<&Browser>) -> bool {
    b.is_some_and(|b| a.identifier() == b.identifier())
}

/// Закрывает все браузеры по порядку. После закрытия последнего останавливается цикл
/// событий (см. `on_before_close`).
pub fn close_all_browsers() {
    if currently_on(ThreadId::UI) == 0 {
        let mut task = CloseAllBrowsersTask::new();
        post_task(ThreadId::UI, Some(&mut task));
        return;
    }
    session::quitting();
    let (browsers, windows) = {
        let mut state = state();
        let mut windows = Vec::new();
        for window in &mut state.windows {
            window.closing = true;
            windows.extend(window.window.clone());
        }
        (state.browsers.clone(), windows)
    };
    if browsers.is_empty() {
        quit_message_loop();
        return;
    }
    // Окна закрываем целиком: can_close спросит вкладки (onbeforeunload).
    for window in windows {
        window.close();
    }
    for browser in browsers {
        if let Some(host) = browser.host() {
            host.close_browser(0);
        }
    }
}

/// Пользователь отменил выход или закрытие окна.
pub fn closing_cancelled() {
    for window in &mut state().windows {
        window.closing = false;
    }
    session::resumed();
}

wrap_task! {
    struct CloseAllBrowsersTask;

    impl Task {
        fn execute(&self) {
            close_all_browsers();
        }
    }
}

// ---------------------------------------------------------------------------
// Вкладки

/// Браузер активной вкладки окна.
fn active_browser(window: WindowId) -> Option<Browser> {
    state().window(window)?.active_browser()
}

/// Адрес для адресной строки: на странице новой вкладки строка пустая, у страниц браузера —
/// без служебных параметров.
fn shown_url(url: &str) -> String {
    if is_new_tab_url(url) {
        String::new()
    } else if let Some(page) = OwnPage::of(url) {
        page.origin().to_owned()
    } else {
        url.to_owned()
    }
}

/// Отправляет интерфейсу окна полный список вкладок.
fn push_tabs(window: WindowId) {
    session::changed();
    let event = {
        let state = state();
        let Some(window) = state.window(window) else {
            return;
        };
        Event::TabsChanged {
            tabs: window.strip.tabs().iter().map(tab_for_ui).collect(),
            active: window.strip.active_tab(),
            pair: window.visible_pair(),
        }
    };
    send_to_ui(window, &event);
    media::sync(window);
}

/// Вкладка в том виде, в каком её видит интерфейс.
fn tab_for_ui(tab: &Tab) -> Tab {
    Tab {
        url: shown_url(&tab.url),
        ..tab.clone()
    }
}

/// Обновляет вкладку в модели и сообщает интерфейсу.
fn update_tab(id: TabId, change: impl FnOnce(&mut Tab)) {
    let (window, tab, before) = {
        let mut state = state();
        let Some(window) = state.window_of_mut(id) else {
            return;
        };
        let window_id = window.id;
        let Some(tab) = window.strip.tab_mut(id) else {
            return;
        };
        let before = tab.clone();
        change(tab);
        if *tab == before {
            return;
        }
        (window_id, tab.clone(), before)
    };
    if (&tab.url, tab.muted) != (&before.url, before.muted) {
        session::changed();
    } else if SavedTab::from(&tab) != SavedTab::from(&before) {
        session::details_changed();
    }
    let tab = tab_for_ui(&tab);
    send_to_ui(window, &Event::TabUpdated { tab });
}

/// Отмечает, что вкладка ждёт ответа на переход из адресной строки. Возвращает прежнее
/// значение.
fn set_navigating(id: TabId, navigating: bool) -> bool {
    with_view(id, |view| {
        std::mem::replace(&mut view.navigating, navigating)
    })
    .unwrap_or(false)
}

/// Меняет запись о вкладке в движке.
fn with_view<T>(id: TabId, change: impl FnOnce(&mut TabView) -> T) -> Option<T> {
    state()
        .window_of_mut(id)
        .and_then(|window| window.tabs.iter_mut().find(|tab| tab.id == id))
        .map(change)
}

/// Наибольший размер значка для расчёта цвета, пикселей: больше не загружаем и не храним.
const ICON_SIZE: u32 = 32;

/// Окрашивает вкладку в цвет значка, если сайт не задал цвет сам. Значок загружает CEF
/// (без cookies, из кеша, если он там есть), посчитанный цвет запоминается по адресу.
fn tint_from_icon(id: TabId) {
    let (icon, known, host) = {
        let state = state();
        let Some(window) = state.window_of(id) else {
            return;
        };
        let missing = window
            .tabs
            .iter()
            .any(|tab| tab.id == id && tab.theme == ThemeColor::Missing);
        if !missing {
            return;
        }
        let icon = window.strip.tab(id).and_then(|tab| tab.favicon.clone());
        let known = icon.as_deref().map(|icon| state.icon_colors.get(icon));
        let host = window.browser(id).and_then(|browser| browser.host());
        (icon, known.flatten(), host)
    };
    let (icon, host) = match (icon, known, host) {
        (None, _, _) => return update_tab(id, |tab| tab.site_color = None),
        (Some(_), Some(color), _) => return update_tab(id, |tab| tab.site_color = color),
        (Some(icon), None, Some(host)) => (icon, host),
        (Some(_), None, None) => return,
    };
    host.download_image(
        Some(&CefString::from(icon.as_str())),
        1,
        ICON_SIZE,
        0,
        Some(&mut IconCallback::new(id.0, icon.clone())),
    );
}

wrap_download_image_callback! {
    struct IconCallback {
        tab: u64,
        icon: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(
            &self,
            _image_url: Option<&CefString>,
            _http_status_code: i32,
            image: Option<&mut Image>,
        ) {
            let started = Instant::now();
            let rgba = image.and_then(|image| icon_pixels(image));
            let color = rgba.as_deref().and_then(icon_color::from_rgba);
            if debug_tabs() {
                eprintln!(
                    "[encrypt] tabs: tab {} icon color {color:?} from {} px in {:.2} ms",
                    self.tab,
                    rgba.as_ref().map_or(0, |rgba| rgba.len() / 4),
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            // Не загрузился — не запоминаем: в следующий раз может получиться.
            if rgba.is_some() {
                state().icon_colors.insert(&self.icon, color.clone());
            }
            // Пока значок загружался, страница могла задать цвет или смениться.
            let id = TabId(self.tab);
            if with_view(id, |view| view.theme) != Some(ThemeColor::Missing) {
                return;
            }
            update_tab(id, |tab| {
                if tab.favicon.as_deref() == Some(self.icon.as_str()) {
                    tab.site_color = color;
                }
            });
        }
    }
}

/// Пиксели значка: RGBA без умножения на прозрачность.
fn icon_pixels(image: &Image) -> Option<Vec<u8>> {
    let (mut width, mut height) = (0, 0);
    let bitmap = image.as_bitmap(
        1.0,
        ColorType::RGBA_8888,
        AlphaType::POSTMULTIPLIED,
        Some(&mut width),
        Some(&mut height),
    )?;
    let mut rgba = vec![0; bitmap.size()];
    let read = bitmap.data(Some(&mut rgba), 0);
    rgba.truncate(read);
    (!rgba.is_empty()).then_some(rgba)
}

/// Записывает адрес вкладки.
fn set_tab_url(id: TabId, url: String) {
    let same_site = state()
        .window_of(id)
        .and_then(|window| window.strip.tab(id))
        .is_some_and(|tab| origin_of(&tab.url) == origin_of(&url));
    if !same_site {
        with_view(id, |view| view.theme = ThemeColor::Unknown);
    }
    update_tab(id, |tab| {
        // Иконка и цвет относятся к прежнему сайту. Внутри сайта оставляем их до новых:
        // иначе панель мигала бы при каждом переходе.
        if !same_site {
            tab.favicon = None;
            tab.site_color = None;
        }
        tab.url = url;
    });
}

/// Вкладка, которую предстоит открыть; номер ей даст [`add_tab`].
fn tab_to_open(url: Option<&str>) -> Tab {
    let url = url.map_or_else(new_tab_url, str::to_owned);
    let title = if is_new_tab_url(&url) {
        "Новая вкладка".to_owned()
    } else if let Some(page) = OwnPage::of(&url) {
        page.title().to_owned()
    } else {
        String::new()
    };
    Tab {
        title,
        ..Tab::new(TabId(0), url)
    }
}

/// Закрытая вкладка, которую открываем заново.
fn tab_to_restore(saved: SavedTab) -> Tab {
    if is_new_tab_url(&saved.url) {
        // Поисковик мог смениться: берём нынешний адрес новой вкладки.
        return tab_to_open(None);
    }
    if let Some(page) = OwnPage::of(&saved.url) {
        return tab_to_open(Some(&pages::themed_url(page)));
    }
    Tab {
        title: saved.title,
        favicon: saved.favicon,
        site_color: saved.site_color,
        pinned: saved.pinned,
        muted: saved.muted,
        ..Tab::new(TabId(0), saved.url)
    }
}

/// Открывает вкладку в окне.
fn add_tab(window_id: WindowId, tab: Tab, at: Insert, activate: bool) {
    let started = Instant::now();
    session::resumed();
    let Some(id) = insert_tab(window_id, tab, at, activate) else {
        return;
    };
    if debug_tabs() {
        state().new_tab_timer = Some((id, started));
    }
    load_tab(id, false);
    push_tabs(window_id);
    let is_active = state()
        .window(window_id)
        .is_some_and(|window| window.strip.active_tab() == Some(id));
    if is_active {
        show_active_tab(window_id, true);
    }
    if debug_tabs() {
        eprintln!(
            "[encrypt] tabs: tab {} created and shown in {:.1} ms",
            id.0,
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// Ставит вкладку в полосу окна, не загружая: в полосе видны её заголовок и значок.
/// Загрузит её [`load_tab`], самое позднее — при переходе на неё.
fn insert_tab(window_id: WindowId, tab: Tab, at: Insert, activate: bool) -> Option<TabId> {
    let mut state = state();
    let id = state.ids.next_tab();
    let window = state.window_mut(window_id)?;
    window.window.as_ref()?;
    window.strip.insert(Tab { id, ..tab }, at, activate)?;
    Some(id)
}

/// Создаёт вкладке браузер, если его ещё нет. `restored` — вкладка из прошлого запуска.
fn load_tab(id: TabId, restored: bool) {
    let (window, mut tab, size) = {
        let state = state();
        let Some(own) = state.window_of(id) else {
            return;
        };
        let is_loaded = own.tabs.iter().any(|view| view.id == id);
        let (Some(window), Some(tab), false) = (&own.content, own.strip.tab(id), is_loaded) else {
            return;
        };
        (window.clone(), tab.clone(), state.window_size)
    };
    // Тема и поисковик в адресе могли устареть, пока вкладка ждала.
    if restored && is_new_tab_url(&tab.url) {
        tab.url = new_tab_url();
    } else if restored && let Some(page) = OwnPage::of(&tab.url) {
        tab.url = match page {
            OwnPage::Settings => settings::settings_url(settings::section_of(&tab.url)),
            OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads => pages::themed_url(page),
        };
    }
    // Только от страниц браузера ядро принимает команды: у их вкладок свой Client, и на сайты
    // они не переходят. Адреса со страниц и от других программ сюда не попадают: они проходят
    // `is_web_url`.
    let (mut client, browser_settings) = if let Some(page) = OwnPage::of(&tab.url) {
        let browser_settings = BrowserSettings {
            background_color: settings::background(),
            ..Default::default()
        };
        (PageClient::new(id.0, page), browser_settings)
    } else {
        (SiteClient::new(id.0), BrowserSettings::default())
    };
    let Some(view) = browser_view_create(
        Some(&mut client),
        Some(&CefString::from(tab.url.as_str())),
        Some(&browser_settings),
        None,
        None,
        Some(&mut SiteViewDelegate::new(size)),
    ) else {
        return;
    };
    // Вьюшку записываем до добавления в окно: браузер создаётся прямо в
    // `add_child_view`, и `on_after_created` должен её найти.
    {
        let mut state = state();
        let Some(window) = state.window_of_mut(id) else {
            return;
        };
        window.tabs.push(TabView {
            id,
            view: view.clone(),
            browser: None,
            navigating: false,
            theme: ThemeColor::Unknown,
            last_visit: None,
            bookmark_undo: Default::default(),
            restored,
        });
    }
    // Вьюшка сначала скрыта: показывает её `show_active_tab`.
    let mut child = View::from(&view);
    child.set_visible(0);
    window.add_child_view(Some(&mut child));
    if let Some(layout) = window
        .get_layout()
        .and_then(|layout| layout.as_box_layout())
    {
        layout.set_flex_for_view(Some(&mut child), 1);
    }
    if tab.muted {
        set_tab_muted(id, true);
    }
}

/// Открывает адрес, на который сослалась страница вкладки `tab` (0 — всплывающее окно):
/// рядом с этой вкладкой, а из всплывающего окна — в последнем активном окне.
fn open_from_page(tab: u64, url: &str, background: bool) {
    let opener = tab_id(tab);
    let window = {
        let state = state();
        match opener {
            Some(id) => state.window_of(id),
            None => state.recent_window(),
        }
        .map(|window| window.id)
    };
    let tab = Tab {
        opener,
        ..tab_to_open(Some(url))
    };
    match window {
        Some(window) => {
            add_tab(window, tab, Insert::AfterOpener, !background);
            if opener.is_none() && !background {
                raise_window(window);
            }
        }
        // Остались только всплывающие окна.
        None => {
            open_window(vec![tab], 0, None);
        }
    }
}

/// Выводит вперёд последнее окно браузера и открывает в нём адрес, пришедший от другой
/// программы. Адрес недоверенный: годится только тот, что могла бы открыть ссылка на сайте.
fn open_from_outside(url: &str) {
    let tab = is_web_url(url).then(|| tab_to_open(Some(url)));
    if tab.is_none() && !url.is_empty() {
        eprintln!("[encrypt] relaunch: unsupported address ignored");
    }
    let window = state().recent_window().map(|window| window.id);
    match (window, tab) {
        (Some(window), tab) => {
            if let Some(tab) = tab {
                add_tab(window, tab, Insert::End, true);
            }
            raise_window(window);
        }
        // Остались только всплывающие окна сайтов.
        (None, tab) => {
            open_window(vec![tab.unwrap_or_else(|| tab_to_open(None))], 0, None);
        }
    }
}

/// Показывает активную вкладку и её пару, если есть. Остальные вкладки скрыты.
/// `focus` — перевести на неё фокус (на
/// новой вкладке — в адресную строку).
fn show_active_tab(window_id: WindowId, focus: bool) {
    let active = state()
        .window(window_id)
        .and_then(|window| window.strip.active_tab());
    if let Some(id) = active {
        load_tab(id, true);
    }
    let (window, active, views, pair) = {
        let state = state();
        let Some(state) = state.window(window_id) else {
            return;
        };
        let active = state.strip.active().cloned();
        let views: Vec<(TabId, BrowserView)> = state
            .tabs
            .iter()
            .map(|tab| (tab.id, tab.view.clone()))
            .collect();
        let pair = state.visible_pair().filter(|_| !state.content_fullscreen);
        (state.window.clone(), active, views, pair)
    };
    let Some(active) = active else {
        return;
    };
    let mut shown = None;
    for (id, view) in views {
        let visible = id == active.id || pair.is_some_and(|ids| ids.contains(&id));
        if id == active.id {
            shown = Some(view.clone());
        }
        if (view.is_visible() != 0) != visible {
            view.set_visible(i32::from(visible));
        }
    }
    if let Some(window) = window {
        window.set_title(Some(&CefString::from(active.title.as_str())));
    }
    if !focus {
        return;
    }
    if is_new_tab_url(&active.url) {
        focus_address_bar(window_id);
    } else if let Some(view) = shown {
        view.request_focus();
    }
}

/// Фокус в адресную строку сейчас и ещё раз следующей задачей UI-потока: вкладка, которая
/// только что стала видимой, и `autofocus` на странице новой вкладки могут забрать фокус
/// после нас.
fn focus_address_bar(window: WindowId) {
    focus_address_bar_now(window, false);
    let mut task = FocusAddressBarTask::new(window.0);
    post_task(ThreadId::UI, Some(&mut task));
}

wrap_task! {
    struct FocusAddressBarTask {
        window: u64,
    }

    impl Task {
        fn execute(&self) {
            focus_address_bar_now(WindowId(self.window), false);
        }
    }
}

/// Фокус в адресную строку: сначала в служебную вьюшку, потом в само поле.
fn focus_address_bar_now(window: WindowId, select: bool) {
    let mut ui = state().window(window).and_then(|window| window.ui.clone());
    if let Some(view) = browser_view_get_for_browser(ui.as_mut()) {
        view.request_focus();
    }
    send_to_ui(window, &Event::FocusAddressBar { select });
}

/// Фокус в адресную строку активного окна с выделением (Cmd+L). Пока страница во весь
/// экран, полосы интерфейса нет.
pub fn focus_location() {
    let window = {
        let state = state();
        state
            .active_window()
            .filter(|window| !window.content_fullscreen)
            .map(|window| window.id)
    };
    if let Some(window) = window {
        focus_address_bar_now(window, true);
    }
}

/// Делает вкладку активной. `focus` — перевести на неё фокус.
fn activate_tab(id: TabId, focus: bool) {
    session::resumed();
    let (window, previous, fullscreen, old) = {
        let mut state = state();
        let Some(window) = state.window_of_mut(id) else {
            return;
        };
        let previous = window.strip.active_tab();
        let old = window.active_browser();
        window.strip.activate(id);
        let fullscreen = previous != Some(id) && std::mem::take(&mut window.content_fullscreen);
        (window.id, previous, fullscreen, old)
    };
    if previous == Some(id) {
        // Клик по активной вкладке увёл фокус в полосу: возвращаем его.
        if focus {
            show_active_tab(window, true);
        }
        return;
    }
    // Полноэкранная страница не переживает переключение вкладок (как в Chrome).
    if fullscreen && let Some(host) = old.and_then(|browser| browser.host()) {
        host.exit_fullscreen(1);
    }
    push_tabs(window);
    show_active_tab(window, focus);
}

/// Закрывает вкладку (с onbeforeunload). Последняя вкладка закрывает окно, как в Chrome.
fn close_tab(id: TabId) {
    session::resumed();
    let (window, last, browser) = {
        let mut state = state();
        let Some(window) = state.window_of_mut(id) else {
            return;
        };
        // Пользователь мог отменить закрытие окна в onbeforeunload: теперь закрываем
        // одну вкладку.
        window.closing = false;
        (
            window.window.clone(),
            window.strip.len() == 1,
            window.browser(id),
        )
    };
    if last {
        if let Some(window) = window {
            window.close();
        }
        return;
    }
    match browser.and_then(|browser| browser.host()) {
        // Дальше `SiteLifeSpanHandler::do_close` уберёт вьюшку.
        Some(host) => host.close_browser(0),
        // Браузера ещё нет (в том числе у незагруженной вкладки): убираем её сразу.
        None => remove_tab(id),
    }
}

/// Убирает вкладку из модели и окна, показывает следующую активную.
fn remove_tab(id: TabId) {
    let (view, window_id, window, panel, was_active, empty) = {
        let mut state = state();
        let Some(window) = state.window_of_mut(id) else {
            return;
        };
        let window_id = window.id;
        let was_active = window.strip.active_tab() == Some(id);
        let position = window.strip.index_of(id);
        let closed = window.strip.close(id);
        let index = window.tabs.iter().position(|tab| tab.id == id);
        let view = index.map(|index| window.tabs.remove(index).view);
        let cef_window = window.window.clone();
        let panel = window.content.clone();
        window.unpair_closed(id, was_active);
        let empty = window.strip.is_empty();
        let private = window.strip.private;
        if let (Some(tab), Some(position), false) = (closed, position, private) {
            state.closed.push_tab(window_id, position, &tab);
        }
        (view, window_id, cef_window, panel, was_active, empty)
    };
    if let (Some(view), Some(window)) = (view, &panel) {
        let mut child = View::from(&view);
        window.remove_child_view(Some(&mut child));
    }
    if empty {
        // Последняя вкладка закрыла себя сама (`window.close()` на странице).
        if let Some(window) = window {
            window.close();
        }
        return;
    }
    push_tabs(window_id);
    if was_active {
        show_active_tab(window_id, true);
    }
}

/// Вынимает вкладку из окна, не закрывая: браузер и страница живут дальше. Дальше вкладку
/// нужно поставить в другое окно (`put_tab`). У незагруженной вкладки вьюшки нет. `None` —
/// вкладки уже нет или её окно закрывается.
fn take_tab(id: TabId) -> Option<(Tab, Option<TabView>)> {
    let (tab, view, window_id, window, panel, was_active, empty) = {
        let mut state = state();
        let window = state.window_of_mut(id).filter(|window| !window.closing)?;
        let index = window.tabs.iter().position(|tab| tab.id == id);
        let was_active = window.strip.active_tab() == Some(id);
        let tab = window.strip.close(id)?;
        window.unpair_closed(id, was_active);
        let view = index.map(|index| window.tabs.remove(index));
        let empty = window.strip.is_empty();
        (
            tab,
            view,
            window.id,
            window.window.clone(),
            window.content.clone(),
            was_active,
            empty,
        )
    };
    if let Some(view) = &view {
        let mut child = View::from(&view.view);
        child.set_visible(0);
        if let Some(window) = &panel {
            window.remove_child_view(Some(&mut child));
        }
    }
    if !empty {
        push_tabs(window_id);
        if was_active {
            show_active_tab(window_id, false);
        }
    } else if let Some(window) = window {
        // Унесли единственную вкладку: пустое окно не нужно.
        window.close();
    }
    // Вкладка, из которой открыли эту, осталась в другом окне.
    let tab = Tab {
        opener: None,
        ..tab
    };
    Some((tab, view))
}

/// Ставит вынутую вкладку в конец окна и показывает её.
fn put_tab(window_id: WindowId, tab: Tab, view: Option<TabView>) {
    let id = tab.id;
    let mut child = view.as_ref().map(|view| View::from(&view.view));
    let window = {
        let mut state = state();
        let Some(state) = state.window_mut(window_id) else {
            return;
        };
        state.tabs.extend(view);
        state.strip.insert(tab, Insert::End, true);
        state.content.clone()
    };
    let Some(window) = window else {
        return;
    };
    if let Some(child) = &mut child {
        window.add_child_view(Some(&mut *child));
        if let Some(layout) = window
            .get_layout()
            .and_then(|layout| layout.as_box_layout())
        {
            layout.set_flex_for_view(Some(child), 1);
        }
    }
    push_tabs(window_id);
    show_active_tab(window_id, true);
    if debug_tabs() {
        eprintln!(
            "[encrypt] tabs: tab {} moved to window {}",
            id.0, window_id.0
        );
    }
}

/// Переносит вкладку в новое окно: у точки экрана `cursor`, а без неё — рядом с прежним.
/// Единственная вкладка и так в отдельном окне.
fn detach_tab(id: TabId, cursor: Option<(i32, i32)>) {
    let started = Instant::now();
    let (window, single, size) = {
        let state = state();
        let Some(window) = state.window_of(id) else {
            return;
        };
        (
            window.window.clone(),
            window.strip.len() == 1,
            state.window_size,
        )
    };
    let (Some(window), false) = (window, single) else {
        return;
    };
    let bounds = match cursor {
        None => bounds_next_to(&window),
        Some((x, y)) => {
            // Полноэкранный размер новому окну не подходит.
            let size = if is_fullscreen(&window) {
                size
            } else {
                let bounds = window.bounds();
                (bounds.width, bounds.height)
            };
            let area = display_get_nearest_point(Some(&Point { x, y }), 0)
                .map(|display| to_bounds(&display.work_area()));
            Some(bounds_at_cursor((x, y), size, area))
        }
    };
    let Some(moved) = take_tab(id) else {
        return;
    };
    create_window(WindowInit {
        tabs: Vec::new(),
        restored: false,
        extra: None,
        moved: Some(moved),
        active: 0,
        bounds,
        started,
    });
}

/// Вкладку отпустили за пределами полосы, в точке (`x`, `y`) служебной вьюшки: над полосой
/// другого окна она встаёт в него, иначе открывается в новом окне.
fn drop_tab(id: TabId, x: i32, y: i32) {
    let (window, others) = {
        let state = state();
        let Some(own) = state.window_of(id) else {
            return;
        };
        let others: Vec<(WindowId, Window)> = state
            .windows
            .iter()
            .filter(|window| window.id != own.id && !window.closing && !window.content_fullscreen)
            .filter_map(|window| Some((window.id, window.window.clone()?)))
            .collect();
        (own.window.clone(), others)
    };
    let Some(window) = window else {
        return;
    };
    // Служебная вьюшка стоит в левом верхнем углу окна.
    let origin = window.client_area_bounds_in_screen();
    let (x, y) = (origin.x.saturating_add(x), origin.y.saturating_add(y));
    let top = macos_window::number_at(x, y);
    let target = others.into_iter().find_map(|(id, window)| {
        // SAFETY: окно живо, `window_handle` на macOS — его NSView.
        let number = unsafe { macos_window::number_of(window.window_handle().cast()) };
        let area = window.client_area_bounds_in_screen();
        let over_bar =
            top.is_some() && number == top && (area.y..area.y + UI_BAR_HEIGHT).contains(&y);
        over_bar.then_some((id, x - area.x))
    });
    let Some((target, x)) = target else {
        detach_tab(id, Some((x, y)));
        return;
    };
    let Some((tab, view)) = take_tab(id) else {
        return;
    };
    put_tab(target, tab, view);
    send_to_ui(target, &Event::TabDropped { id, x });
    raise_window(target);
}

/// Меняет полосу окна, в котором стоит вкладка, и сообщает интерфейсу.
fn change_strip(id: TabId, change: impl FnOnce(&mut TabStrip) -> Option<usize>) {
    let changed = state()
        .window_of_mut(id)
        .and_then(|window| change(&mut window.strip).map(|_| window.id));
    if let Some(window) = changed {
        push_tabs(window);
    }
}

fn move_tab(id: TabId, index: usize) {
    change_strip(id, |strip| strip.move_tab(id, index));
}

fn set_tab_pinned(id: TabId, pinned: bool) {
    change_strip(id, |strip| strip.set_pinned(id, pinned));
}

fn set_tab_muted(id: TabId, muted: bool) {
    let host = state()
        .window_of(id)
        .and_then(|window| window.browser(id))
        .and_then(|browser| browser.host());
    // Незагруженная вкладка получит звук, когда загрузится (`load_tab`).
    if let Some(host) = host {
        host.set_audio_muted(i32::from(muted));
    }
    update_tab(id, |tab| tab.muted = muted);
}

/// Пункты меню вкладки. Номера — от `MENU_ID_USER_FIRST` (include/internal/cef_types.h).
const MENU_PIN: i32 = 26500;
const MENU_MUTE: i32 = 26501;
const MENU_CLOSE: i32 = 26502;
const MENU_NEW_WINDOW: i32 = 26503;

/// Показывает меню вкладки в точке (`x`, `y`) служебной вьюшки. Меню системное: вьюшка
/// интерфейса ниже меню, и нарисованное в ней обрезалось бы.
fn show_tab_menu(id: TabId, x: i32, y: i32) {
    let (tab, window, single) = {
        let state = state();
        let Some(window) = state.window_of(id) else {
            return;
        };
        (
            window.strip.tab(id).cloned(),
            window.window.clone(),
            window.strip.len() == 1,
        )
    };
    let (Some(tab), Some(window)) = (tab, window) else {
        return;
    };
    let Some(mut menu) = menu_model_create(Some(&mut TabMenuDelegate::new(id.0))) else {
        return;
    };
    let add = |command: i32, label: &str| {
        menu.add_item(command, Some(&CefString::from(label)));
    };
    add(
        MENU_PIN,
        if tab.pinned {
            "Открепить вкладку"
        } else {
            "Закрепить вкладку"
        },
    );
    add(
        MENU_MUTE,
        if tab.muted {
            "Включить звук"
        } else {
            "Выключить звук"
        },
    );
    menu.add_separator();
    add(MENU_NEW_WINDOW, "Перенести в новое окно");
    menu.set_enabled(MENU_NEW_WINDOW, i32::from(!single));
    add(MENU_CLOSE, "Закрыть вкладку");
    // Служебная вьюшка стоит в левом верхнем углу окна.
    let origin = window.client_area_bounds_in_screen();
    let point = Point {
        x: origin.x + x,
        y: origin.y + y,
    };
    window.show_menu(Some(&mut menu), Some(&point), MenuAnchorPosition::TOPLEFT);
}

wrap_menu_model_delegate! {
    struct TabMenuDelegate {
        tab: u64,
    }

    impl MenuModelDelegate {
        fn execute_command(
            &self,
            _menu_model: Option<&mut MenuModel>,
            command_id: i32,
            _event_flags: EventFlags,
        ) {
            let id = TabId(self.tab);
            // Состояние — на момент выбора: пока меню открыто, вкладка могла измениться.
            let tab = state()
                .window_of(id)
                .and_then(|window| window.strip.tab(id).cloned());
            let Some(tab) = tab else {
                return;
            };
            match command_id {
                MENU_PIN => set_tab_pinned(id, !tab.pinned),
                MENU_MUTE => set_tab_muted(id, !tab.muted),
                MENU_NEW_WINDOW => detach_tab(id, None),
                MENU_CLOSE => close_tab(id),
                _ => {}
            }
        }
    }
}

/// Новая вкладка в последнем активном окне (Cmd+T).
pub fn new_tab() {
    let (window, from_popup) = {
        let state = state();
        (
            state.recent_window().map(|window| window.id),
            state.active_popup.is_some(),
        )
    };
    let Some(window) = window else {
        // Остались только всплывающие окна.
        new_window();
        return;
    };
    add_tab(window, tab_to_open(None), Insert::End, true);
    if from_popup {
        raise_window(window);
    }
}

/// Закрыть активную вкладку или всплывающее окно (Cmd+W).
pub fn close_active_tab() {
    let (tab, popup) = {
        let state = state();
        let tab = state
            .active_window()
            .and_then(|window| window.strip.active_tab());
        let popup = state.active_popup.and_then(|_| state.active_cef_window());
        (tab, popup)
    };
    if let Some(popup) = popup {
        popup.close();
    } else if let Some(id) = tab {
        close_tab(id);
    }
}

/// Соседняя вкладка по кругу (Ctrl+Tab, Ctrl+Shift+Tab).
pub fn select_neighbor_tab(step: isize) {
    let id = state()
        .active_window()
        .and_then(|window| window.strip.neighbor_of_active(step));
    if let Some(id) = id {
        activate_tab(id, true);
    }
}

/// Вкладка окна по номеру (Cmd+1…8), Cmd+9 — последняя.
fn select_tab_number(window: WindowId, number: usize) {
    let id = state().window(window).and_then(|window| {
        if number >= 9 {
            window.strip.last_tab()
        } else {
            window.strip.tab_at(number.saturating_sub(1))
        }
    });
    if let Some(id) = id {
        activate_tab(id, true);
    }
}

/// Есть закрытые вкладки или окна.
pub fn can_reopen_closed() -> bool {
    !state().closed.is_empty()
}

/// Открывает последнюю закрытую вкладку на прежнем месте или закрытое окно целиком
/// (Cmd+Shift+T).
pub fn reopen_closed() {
    let Some(closed) = state().closed.pop() else {
        return;
    };
    match closed {
        Closed::Tab { window, index, tab } => {
            // Окна может уже не быть: тогда вкладка встаёт в конец последнего активного.
            let target = {
                let state = state();
                match state.window(window) {
                    Some(_) => Some((window, Insert::At(index))),
                    None => state.recent_window().map(|window| (window.id, Insert::End)),
                }
            };
            let tab = tab_to_restore(tab);
            match target {
                Some((window, at)) => {
                    add_tab(window, tab, at, true);
                    raise_window(window);
                }
                None => {
                    open_window(vec![tab], 0, None);
                }
            }
        }
        Closed::Window {
            id,
            tabs,
            active,
            bounds,
        } => {
            let window = SavedWindow {
                tabs,
                active,
                bounds,
            };
            let new = session::restore_window(window, None, false);
            state().closed.window_restored(id, new);
        }
    }
}

// ---------------------------------------------------------------------------
// Интерфейс

/// Отправляет событие служебной вьюшке интерфейса окна.
fn send_to_ui(window: WindowId, event: &Event) {
    let ui = state().window(window).and_then(|window| window.ui.clone());
    let Some(frame) = ui.and_then(|ui| ui.main_frame()) else {
        return;
    };
    // JSON — корректное выражение JS, строки в нём экранированы serde_json.
    let code = format!(
        "window.__encryptReceive && window.__encryptReceive({})",
        event.encode()
    );
    frame.execute_java_script(
        Some(&CefString::from(code.as_str())),
        Some(&CefString::from(UI_START_URL)),
        0,
    );
}

/// Вкладка, которой управляет команда; `None` у команд активной вкладке и окну.
fn command_tab(command: &Command) -> Option<TabId> {
    match command {
        Command::NavigatePane { id, .. }
        | Command::PairTabs { id: Some(id) }
        | Command::CloseTab { id }
        | Command::ActivateTab { id, .. }
        | Command::MoveTab { id, .. }
        | Command::DropTab { id, .. }
        | Command::SetTabMuted { id, .. }
        | Command::ShowTabMenu { id, .. } => Some(*id),
        Command::PermissionDecision { .. }
        | Command::ShowPermissions
        | Command::Back
        | Command::Forward
        | Command::Reload
        | Command::Stop
        | Command::Navigate { .. }
        | Command::NewTab { .. }
        | Command::NewWindow
        | Command::ReopenClosed
        | Command::EditAddress { .. }
        | Command::Suggest { .. }
        | Command::OpenSuggestion { .. }
        | Command::ShowPopup { .. }
        | Command::Star
        | Command::PairTabs { id: None }
        | Command::UnpairTabs
        | Command::CompareTabs { .. }
        | Command::SwapPanes
        | Command::EditBookmark { .. }
        | Command::FocusPopup
        | Command::EditBarBookmark { .. }
        | Command::Download { .. }
        | Command::HidePopup => None,
    }
}

/// Выполняет команду интерфейса окна `window`. Управлять можно только своим окном.
fn handle_command(window: WindowId, command: Command) {
    session::resumed();
    if let Some(tab) = command_tab(&command) {
        let own = state()
            .window(window)
            .is_some_and(|window| window.strip.tab(tab).is_some());
        if !own {
            eprintln!(
                "[encrypt] ipc: window {} has no tab {}, command ignored",
                window.0, tab.0
            );
            return;
        }
    }
    match command {
        Command::PermissionDecision { id, decision } => media::decide(window, &id, decision),
        Command::ShowPermissions => {
            settings::show_section(window, Some(encrypt_ipc::settings::SettingsSection::Sites))
        }
        Command::Back => {
            if let Some(browser) = active_browser(window) {
                browser.go_back();
            }
        }
        Command::Forward => {
            if let Some(browser) = active_browser(window) {
                browser.go_forward();
            }
        }
        Command::Reload => {
            if let Some(browser) = active_browser(window) {
                browser.reload();
            }
        }
        Command::Stop => {
            if let Some(browser) = active_browser(window) {
                browser.stop_load();
            }
        }
        // Получатель определён полем, в котором нажали Enter. Событие фокуса
        // может прийти позже, особенно после переключения окна.
        Command::NavigatePane { id, url } => {
            let paired = state().window(window).and_then(WindowState::visible_pair);
            if paired.is_some_and(|ids| ids.contains(&id)) {
                activate_tab(id, false);
                handle_command(window, Command::Navigate { url });
            }
        }
        Command::Navigate { url } | Command::NewTab { url: Some(url) }
            if let Some(page) = OwnPage::of(url.trim()) =>
        {
            pages::show(window, page, &pages::themed_url(page));
        }
        Command::Navigate { url } => {
            if let Some(url) = address_to_open(window, &url) {
                navigate(window, &url);
            }
        }
        Command::NewTab { url } => {
            let tab = match url {
                None => tab_to_open(None),
                Some(input) => match address_to_open(window, &input) {
                    Some(url) => tab_to_open(Some(&url)),
                    None => return,
                },
            };
            add_tab(window, tab, Insert::End, true);
        }
        Command::PairTabs { id } => duet::pair_tabs(window, id),
        Command::CompareTabs { request } => duet::compare(window, request),
        Command::UnpairTabs => duet::set_pair(window, None),
        Command::SwapPanes => {
            let pair = state().window(window).and_then(WindowState::visible_pair);
            if let Some([a, b]) = pair {
                duet::set_pair(window, Some([b, a]));
            }
        }
        Command::NewWindow => new_window(),
        Command::ReopenClosed => reopen_closed(),
        Command::CloseTab { id } => close_tab(id),
        Command::ActivateTab { id, keep_focus } => activate_tab(id, !keep_focus),
        Command::MoveTab { id, index } => move_tab(id, index),
        Command::DropTab { id, x, y } => drop_tab(id, x, y),
        Command::SetTabMuted { id, muted } => set_tab_muted(id, muted),
        Command::ShowTabMenu { id, x, y } => show_tab_menu(id, x, y),
        Command::EditAddress { editing: true } => suggest::start(window),
        Command::EditAddress { editing: false } => suggest::stop(window),
        Command::Suggest { request, text } => suggest::query(window, request, text),
        Command::OpenSuggestion {
            batch,
            index,
            new_tab,
        } => suggest::open(window, batch, index, new_tab),
        Command::ShowPopup {
            x,
            y,
            width,
            height,
        } => popup::show(
            window,
            Rect {
                x,
                y,
                width,
                height,
            },
        ),
        Command::Download { action, id } => downloads::act(window, action, &id),
        Command::Star => bookmarks::star(window),
        Command::EditBarBookmark { edit } => bookmarks::edit_bar(window, edit),
        Command::EditBookmark { edit } => bookmarks::edit_active(window, edit),
        Command::FocusPopup => popup::focus(window),
        Command::HidePopup => {
            popup::hide(window);
        }
    }
}

/// Открывает адрес в активной вкладке окна.
fn navigate(window: WindowId, url: &str) {
    if pages::replace_active(window, url) {
        return;
    }
    let Some(mut browser) = active_browser(window) else {
        return;
    };
    // Адрес показываем сразу, как Chrome: CEF сообщит о нём (`on_address_change`),
    // только когда сайт ответит, а до того вкладка считалась бы пустой.
    let tab = state()
        .window(window)
        .and_then(|window| window.strip.active_tab());
    if let Some(id) = tab {
        with_view(id, |view| view.restored = false);
        set_navigating(id, true);
        set_tab_url(id, url.to_owned());
    }
    if let Some(frame) = browser.main_frame() {
        frame.load_url(Some(&CefString::from(url)));
    }
    // Как в Chrome: после ввода адреса фокус уходит на страницу (прокрутка
    // клавишами, ввод на сайте).
    if let Some(view) = browser_view_get_for_browser(Some(&mut browser)) {
        view.request_focus();
    }
}

/// Адрес по вводу пользователя: сам адрес или страница поиска. Неподдерживаемый ввод не
/// открывается, не уходит поисковику и не пишется в лог (в нём может быть личное) — о нём
/// узнаёт только интерфейс.
fn address_to_open(window: WindowId, input: &str) -> Option<String> {
    let engine = state().prefs.search.selected();
    let destination = destination(input, &engine)?;
    match destination {
        Destination::Open(url) => Some(url),
        Destination::Unsupported => {
            send_to_ui(window, &Event::AddressUnsupported);
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Полноэкранный режим

fn is_fullscreen(window: &Window) -> bool {
    window.is_fullscreen() != 0
}

/// Активное окно в полноэкранном режиме (для текста пункта меню «Вид»).
pub fn is_active_window_fullscreen() -> bool {
    let window = state().active_cef_window();
    window.is_some_and(|window| is_fullscreen(&window))
}

/// Входит в полноэкранный режим активного окна или выходит из него (меню «Вид»,
/// Cmd+Ctrl+F).
pub fn toggle_active_window_fullscreen() {
    let window = state().active_cef_window();
    if let Some(window) = window {
        window.set_fullscreen(i32::from(!is_fullscreen(&window)));
    }
}

/// Страница `browser` в полноэкранном режиме Fullscreen API (видео, элемент).
fn is_content_fullscreen(browser: &Browser) -> bool {
    browser.host().is_some_and(|host| host.is_fullscreen() != 0)
}

/// Страница активной вкладки окна в полноэкранном режиме.
fn is_active_content_fullscreen(window: WindowId) -> bool {
    let (known, browser) = {
        let state = state();
        let Some(window) = state.window(window) else {
            return false;
        };
        (window.content_fullscreen, window.active_browser())
    };
    known || browser.is_some_and(|browser| is_content_fullscreen(&browser))
}

/// Окно в полноэкранном режиме, а его страница — нет: тогда Esc нужно держать. `browser` —
/// любая вьюшка окна.
fn is_window_only_fullscreen(window: &Window, browser: &Browser) -> bool {
    let id = state().window_of_browser(browser).map(|window| window.id);
    let content = match id {
        Some(id) => is_active_content_fullscreen(id),
        None => is_content_fullscreen(browser),
    };
    !content && is_fullscreen(window)
}

/// Сообщает интерфейсу режим окна.
fn push_fullscreen_state(window_id: WindowId) {
    let window = state()
        .window(window_id)
        .and_then(|window| window.window.clone());
    send_to_ui(
        window_id,
        &Event::FullscreenChanged {
            fullscreen: window.is_some_and(|window| is_fullscreen(&window)),
            content: is_active_content_fullscreen(window_id),
        },
    );
}

/// Ставит окну области перетаскивания. Пока страница во весь экран, полосы вкладок нет и
/// таскать окно не за что: иначе они накрыли бы верх страницы.
fn apply_drag_regions(window: WindowId) {
    let (window, regions) = {
        let state = state();
        let Some(window) = state.window(window) else {
            return;
        };
        let regions = if window.content_fullscreen {
            Vec::new()
        } else {
            window.drag_regions.clone()
        };
        (window.window.clone(), regions)
    };
    if let Some(window) = window {
        window.set_draggable_regions(Some(&regions));
    }
}

/// Начинает новую подсказку окна или отменяет прежнюю: возвращает её номер.
fn next_hint(window: WindowId) -> Option<u64> {
    let mut state = state();
    let window = state.window_mut(window)?;
    window.hint += 1;
    Some(window.hint)
}

/// Показывает подсказку, как выйти из полноэкранного режима (docs/fullscreen.md).
/// `content` — во весь экран страница, а не окно.
fn show_fullscreen_hint(window_id: WindowId, content: bool) {
    let window = state()
        .window(window_id)
        .and_then(|window| window.window.clone());
    let (Some(window), Some(hint)) = (window, next_hint(window_id)) else {
        return;
    };
    // В режиме окна сверху полоса интерфейса: подсказка под ней.
    let (text, top) = if content {
        ("Нажмите Esc, чтобы выйти", 40)
    } else {
        (
            "Удерживайте Esc, чтобы выйти из полноэкранного режима",
            UI_BAR_HEIGHT + 24,
        )
    };
    let view = window.window_handle().cast();
    // SAFETY: окно живо, `window_handle` на macOS — его NSView.
    unsafe { macos_hint::show(window_id.0, view, text, f64::from(top)) };
    let mut task = HintTask::new(window_id.0, hint, false);
    post_delayed_task(ThreadId::UI, Some(&mut task), HINT_MS);
}

/// Убирает подсказку сразу: режим уже закончился.
fn hide_fullscreen_hint(window: WindowId) {
    next_hint(window);
    macos_hint::remove(window.0);
}

wrap_task! {
    struct HintTask {
        window: u64,
        hint: u64,
        faded: bool,
    }

    impl Task {
        fn execute(&self) {
            let current = state().window(WindowId(self.window)).map(|window| window.hint);
            if current != Some(self.hint) {
                return;
            }
            if self.faded {
                macos_hint::remove(self.window);
            } else {
                macos_hint::fade_out(self.window);
                let mut task = HintTask::new(self.window, self.hint, true);
                post_delayed_task(ThreadId::UI, Some(&mut task), HINT_FADE_MS);
            }
        }
    }
}

thread_local! {
    /// Номер текущего удержания Esc (растёт с каждым новым нажатием) и зажата ли
    /// клавиша сейчас. Только UI-поток CEF.
    static ESC_HOLD: Cell<(u64, bool)> = const { Cell::new((0, false)) };
}

wrap_task! {
    struct EscHoldTask {
        press: u64,
        window: Window,
        browser: Browser,
    }

    impl Task {
        fn execute(&self) {
            let (press, held) = ESC_HOLD.get();
            if held && press == self.press && self.window.is_closed() == 0
                && is_window_only_fullscreen(&self.window, &self.browser)
            {
                self.window.set_fullscreen(0);
            }
        }
    }
}

// Клавиши браузера до страницы, для всех вьюшек:
// - Cmd+1…9 и Ctrl+Tab / Ctrl+Shift+Tab — переключение вкладок (как в Chrome, страница
//   их не получает; иначе Tab ещё и двигал бы фокус на странице);
// - Esc и полноэкранный режим (docs/fullscreen.md): страница во весь экран (видео,
//   Fullscreen API) → короткий Esc выводит из него страницу (во вкладках Alloy этого не
//   делает Chromium); окно во весь экран → выход после удержания Esc `ESC_HOLD_MS`,
//   короткий Esc уходит странице (закрыть диалог и т.п.).
wrap_input_handler! {
    struct KeyHandler;

    impl InputHandler {
        fn on_pre_keyboard_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyboardInputEvent>,
            _context: Option<&InputEventContext>,
            _is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let (Some(browser), Some(event)) = (browser, event) else {
                return 0;
            };
            // `None` у всплывающих окон: вкладок там нет.
            let own_window = state().window_of_browser(browser).map(|window| window.id);
            if event.type_ == KeyEventType::RAWKEYDOWN
                && event.modifiers & MODIFIER_FLAGS == COMMAND_FLAG
                && VK_DIGITS.contains(&event.windows_key_code)
                && let Some(window) = own_window
            {
                select_tab_number(window, (event.windows_key_code - 0x30) as usize);
                return 1;
            }
            if event.type_ == KeyEventType::RAWKEYDOWN
                && event.windows_key_code == VK_TAB
                && event.modifiers & (MODIFIER_FLAGS & !SHIFT_FLAG) == CONTROL_FLAG
                && own_window.is_some()
            {
                let step = if event.modifiers & SHIFT_FLAG != 0 { -1 } else { 1 };
                select_neighbor_tab(step);
                return 1;
            }
            if event.windows_key_code != VK_ESCAPE {
                return 0;
            }
            if event.type_ == KeyEventType::KEYUP {
                let (press, _) = ESC_HOLD.get();
                ESC_HOLD.set((press, false));
                return 0;
            }
            if event.type_ != KeyEventType::RAWKEYDOWN || event.modifiers & MODIFIER_FLAGS != 0 {
                return 0;
            }
            if is_content_fullscreen(browser) {
                if let Some(host) = browser.host() {
                    host.exit_fullscreen(1);
                }
                return 1;
            }
            let window = browser_view_get_for_browser(Some(&mut *browser))
                .and_then(|view| view.window());
            if event.modifiers & REPEAT_FLAG == 0
                && let Some(window) = window
                && is_window_only_fullscreen(&window, browser)
            {
                let press = ESC_HOLD.get().0.wrapping_add(1);
                ESC_HOLD.set((press, true));
                let mut task = EscHoldTask::new(press, window, browser.clone());
                post_delayed_task(ThreadId::UI, Some(&mut task), ESC_HOLD_MS);
            }
            0
        }
    }
}

// ---------------------------------------------------------------------------
// Запуск и окно

/// `cef::App` главного процесса.
pub fn new_app(config: Config) -> App {
    let dev_origin = config.ui_dev_url.as_deref().and_then(origin_of);
    {
        let mut state = state();
        state.started_at = Some(config.started_at);
        state.dev_origin = dev_origin.clone();
        state.window_size = config.window_size;
        state.app_name = config.app_name;
        state.ui_url = match (config.ui_dev_url, &dev_origin) {
            (Some(url), Some(_)) => url,
            _ => UI_START_URL.to_owned(),
        };
    }
    EncryptApp::new(config.start_url, config.profile_dir, dev_origin)
}

/// Открывает базу профиля и читает настройки.
fn open_storage(profile_dir: Option<&PathBuf>) {
    let storage = Storage::open(profile_dir.map(PathBuf::as_path));
    storage.history().remove_expired(SystemTime::now());
    let store = storage.settings();
    media::load(&store);
    let prefs = settings::load(store);
    let mut state = state();
    state.prefs = prefs;
    state.bookmarks = storage.bookmarks();
    state.storage = Some(storage);
}

/// Дописывает базу перед выходом.
pub fn close_storage() {
    media::shutdown();
    downloads::shutdown();
    let storage = state().storage.take();
    if let Some(storage) = storage {
        storage.sessions().closed();
        storage.close();
    }
}

wrap_app! {
    struct EncryptApp {
        start_url: String,
        profile_dir: Option<PathBuf>,
        dev_origin: Option<String>,
    }

    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            scheme::register(registrar);
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(EncryptBrowserProcessHandler::new(
                self.start_url.clone(),
                self.profile_dir.clone(),
                self.dev_origin.clone(),
            ))
        }
    }
}

wrap_browser_process_handler! {
    struct EncryptBrowserProcessHandler {
        start_url: String,
        profile_dir: Option<PathBuf>,
        dev_origin: Option<String>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);
            log_startup("CEF context initialized");
            if let Some(ui_dir) = scheme::bundled_ui_dir() {
                scheme::install_handlers(ui_dir);
            }
            open_storage(self.profile_dir.as_ref());
            settings::apply_mode();
            let url = Some(self.start_url.as_str()).filter(|url| *url != NEW_TAB_URL);
            session::restore(url);
        }

        // Повторный запуск с тем же профилем: CEF передаёт его аргументы сюда, а вторую
        // копию завершает. Без ответа 1 он открыл бы обычное окно Chrome.
        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> i32 {
            let url = command_line
                .map(|line| CefString::from(&line.switch_value(Some(&CefString::from("url")))))
                .map(|url| url.to_string());
            open_from_outside(url.as_deref().unwrap_or_default());
            1
        }

        fn on_before_child_process_launch(&self, command_line: Option<&mut CommandLine>) {
            // Renderer должен знать origin dev-сервера, чтобы дать ему мост (только debug).
            if let (Some(command_line), Some(origin)) = (command_line, &self.dev_origin) {
                command_line.append_switch_with_value(
                    Some(&CefString::from(DEV_ORIGIN_SWITCH)),
                    Some(&CefString::from(origin.as_str())),
                );
            }
        }
    }
}

/// С чем открывается окно браузера.
#[derive(Clone)]
struct WindowInit {
    tabs: Vec<Tab>,
    /// Вкладки `tabs` уже были открыты: сразу загружается только активная.
    restored: bool,
    /// Ещё одна вкладка в конце; она и становится активной.
    extra: Option<Tab>,
    /// Вкладка, перенесённая из другого окна, вместо `tabs`.
    moved: Option<(Tab, Option<TabView>)>,
    active: usize,
    bounds: Option<Bounds>,
    started: Instant,
}

/// Новое окно с пустой вкладкой (Cmd+N), со сдвигом от последнего активного.
pub fn new_window() {
    let window = state()
        .recent_window()
        .and_then(|window| window.window.clone());
    let bounds = window.as_ref().and_then(bounds_next_to);
    open_window(vec![tab_to_open(None)], 0, bounds);
}

/// Место нового окна рядом с `window`; от полноэкранного окна отступать нечего.
fn bounds_next_to(window: &Window) -> Option<Bounds> {
    if is_fullscreen(window) {
        return None;
    }
    let area = window.display().map(|display| display.work_area());
    Some(cascade(
        to_bounds(&window.bounds()),
        area.as_ref().map(to_bounds),
    ))
}

/// Создаёт окно браузера: полоса интерфейса сверху, вкладки `tabs` под ней. `bounds` —
/// место на экране, иначе по центру.
fn open_window(tabs: Vec<Tab>, active: usize, bounds: Option<Bounds>) -> WindowId {
    create_window(WindowInit {
        tabs,
        restored: false,
        extra: None,
        moved: None,
        active,
        bounds,
        started: Instant::now(),
    })
}

fn create_window(init: WindowInit) -> WindowId {
    let (id, size) = {
        let mut state = state();
        let id = state.ids.next_window();
        state.windows.push(WindowState::new(id));
        (id, state.window_size)
    };
    let ui_url = settings::ui_url();
    let ui_settings = BrowserSettings {
        background_color: settings::background(),
        ..Default::default()
    };
    let ui_view = browser_view_create(
        Some(&mut UiClient::new(id.0)),
        Some(&CefString::from(ui_url.as_str())),
        Some(&ui_settings),
        None,
        None,
        Some(&mut UiViewDelegate::new(id.0)),
    );
    let mut window_delegate = EncryptWindowDelegate::new(
        id.0,
        RefCell::new(ui_view),
        RefCell::new(None),
        RefCell::new(Some(init)),
        size,
    );
    window_create_top_level(Some(&mut window_delegate));
    id
}

/// Выводит окно вперёд и делает активным.
fn raise_window(window: WindowId) {
    let window = state()
        .window(window)
        .and_then(|window| window.window.clone());
    if let Some(window) = window {
        if window.is_minimized() != 0 {
            window.restore();
        }
        window.activate();
    }
}

/// Запоминает место окна. Полноэкранное не годится: окно восстанавливается обычным.
fn remember_bounds(id: WindowId, window: &Window) {
    if is_fullscreen(window) {
        return;
    }
    let bounds = to_bounds(&window.bounds());
    let changed = state()
        .window_mut(id)
        .filter(|window| !window.in_transition)
        .is_some_and(|window| window.last_bounds.replace(bounds) != Some(bounds));
    if changed {
        session::changed();
    }
}

fn to_bounds(rect: &Rect) -> Bounds {
    (rect.x, rect.y, rect.width, rect.height)
}

/// На сколько новое окно сдвинуто от предыдущего: виден край обоих.
const CASCADE: i32 = 24;

/// Место нового окна: со сдвигом от `from`, а если так оно не помещается на экране
/// `area` — в его левом верхнем углу.
fn cascade((x, y, width, height): Bounds, area: Option<Bounds>) -> Bounds {
    let (left, top) = (x + CASCADE, y + CASCADE);
    match area {
        Some((ax, ay, aw, ah)) if left + width > ax + aw || top + height > ay + ah => {
            (ax, ay, width, height)
        }
        _ => (left, top, width, height),
    }
}

/// Где в новом окне оказывается курсор: на первой вкладке, правее кнопок окна.
const TAB_GRIP: (i32, i32) = (140, TAB_STRIP_HEIGHT / 2);

/// Место окна размером `size` для вкладки, отпущенной в точке экрана `cursor`: вкладка под
/// курсором, но полоса окна не уходит за край экрана `area`.
fn bounds_at_cursor(cursor: (i32, i32), size: (i32, i32), area: Option<Bounds>) -> Bounds {
    let (mut x, mut y) = (cursor.0 - TAB_GRIP.0, cursor.1 - TAB_GRIP.1);
    if let Some((ax, ay, aw, ah)) = area {
        x = x.min(ax + aw - size.0).max(ax);
        y = y.min(ay + ah - size.1).max(ay);
    }
    (x, y, size.0, size.1)
}

/// Ставит в новое окно вкладки прошлого запуска. Загружается только активная: `extra`, если
/// она есть, иначе `active`.
fn fill_restored_window(window: WindowId, tabs: Vec<Tab>, active: usize, extra: Option<Tab>) {
    for (index, tab) in tabs.into_iter().enumerate() {
        insert_tab(window, tab, Insert::End, index == active);
    }
    if let Some(tab) = extra {
        add_tab(window, tab, Insert::End, true);
        return;
    }
    push_tabs(window);
    show_active_tab(window, true);
}

/// Открывает в новом окне его вкладки. Активную — первой: она видна сразу, остальные
/// встают вокруг неё на свои места.
fn fill_window(window: WindowId, tabs: Vec<Tab>, active: usize) {
    let mut tabs: Vec<Option<Tab>> = tabs.into_iter().map(Some).collect();
    if let Some(tab) = tabs.get_mut(active).and_then(Option::take) {
        add_tab(window, tab, Insert::End, true);
    }
    for (index, tab) in tabs.into_iter().enumerate() {
        if let Some(tab) = tab {
            add_tab(window, tab, Insert::At(index), false);
        }
    }
}

wrap_window_delegate! {
    struct EncryptWindowDelegate {
        window_id: u64,
        // Полоса интерфейса; `None` у всплывающих окон сайта.
        ui_view: RefCell<Option<BrowserView>>,
        // Сайт всплывающего окна; у окон браузера вкладки хранятся в `State`.
        popup_view: RefCell<Option<BrowserView>>,
        // Вкладки и место окна браузера: нужны один раз, при создании.
        init: RefCell<Option<WindowInit>>,
        size: (i32, i32),
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.size.0, height: self.size.1 }
        }

        // У всплывающих окон сайтов фон обычный.
        fn on_theme_changed(&self, view: Option<&mut View>) {
            if self.ui_view.borrow().is_some() {
                settings::paint(view);
            }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else {
                return;
            };
            let id = WindowId(self.window_id);
            // Раскладка: вертикальный BoxLayout, сверху полоса интерфейса фиксированной
            // высоты (UiViewDelegate), под ней вкладки на всё остальное место (flex 1).
            // Скрытые вкладки раскладка пропускает.
            let layout = window.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));
            let mut ui = self.ui_view.borrow().as_ref().map(View::from);
            let mut popup = self.popup_view.borrow().as_ref().map(View::from);
            if ui.is_some() {
                window.add_child_view(ui.as_mut());
                if let Some(layout) = &layout {
                    layout.set_flex_for_view(ui.as_mut(), 0);
                }
                let Some(content) = panel_create(None) else { return };
                content.set_to_box_layout(Some(&BoxLayoutSettings {
                    horizontal: 1,
                    cross_axis_alignment: AxisAlignment::STRETCH,
                    between_child_spacing: 2,
                    ..Default::default()
                }));
                let mut pane = View::from(&content);
                settings::paint(Some(&mut pane));
                window.add_child_view(Some(&mut pane));
                if let Some(layout) = &layout {
                    layout.set_flex_for_view(Some(&mut pane), 1);
                }
                let app_name = {
                    let mut state = state();
                    if let Some(state) = state.window_mut(id) {
                        state.window = Some(window.clone());
                        state.content = Some(content);
                    }
                    state.app_name.clone()
                };
                window.set_title(Some(&CefString::from(app_name.as_str())));
            } else if popup.is_some() {
                window.add_child_view(popup.as_mut());
                if let Some(layout) = &layout {
                    layout.set_flex_for_view(popup.as_mut(), 1);
                }
                state().popups.push((id, window.clone()));
            }
            let init = self.init.take();
            let (bounds, started) = match init {
                Some(init) => {
                    if init.restored {
                        fill_restored_window(id, init.tabs, init.active, init.extra);
                    } else {
                        fill_window(id, init.tabs, init.active);
                    }
                    if let Some((tab, view)) = init.moved {
                        put_tab(id, tab, view);
                    }
                    (init.bounds, Some(init.started))
                }
                None => (None, None),
            };
            match bounds {
                Some((x, y, width, height)) => {
                    window.set_bounds(Some(&Rect { x, y, width, height }));
                }
                None => {
                    window.center_window(Some(&Size {
                        width: self.size.0,
                        height: self.size.1,
                    }));
                }
            }
            remember_bounds(id, window);
            window.show();
            let Some(started) = started else {
                return;
            };
            let first = !std::mem::replace(&mut state().first_window_logged, true);
            if first {
                log_startup("window shown");
            } else if debug_tabs() {
                eprintln!(
                    "[encrypt] tabs: window {} created and shown in {:.1} ms",
                    id.0,
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
        }

        fn on_window_activation_changed(&self, _window: Option<&mut Window>, active: i32) {
            let id = WindowId(self.window_id);
            // На macOS активация дочернего окна снимает фокус с основного.
            // Форма и меню закрываются по blur самого окошка.
            let interactive = state().window(id).is_some_and(|w| w.popup_input);
            if active == 0 && !interactive {
                popup::dismiss(id);
            }
            let mut state = state();
            if self.ui_view.borrow().is_none() {
                if active != 0 {
                    state.active_popup = Some(id);
                } else if state.active_popup == Some(id) {
                    state.active_popup = None;
                }
            } else if active != 0 {
                state.active_popup = None;
                if let Some(index) = state.windows.iter().position(|window| window.id == id) {
                    let window = state.windows.remove(index);
                    state.windows.push(window);
                }
                drop(state);
                // Порядок окон тоже восстанавливается.
                session::changed();
            }
        }

        fn on_window_bounds_changed(&self, window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            if let Some(window) = window {
                let id = WindowId(self.window_id);
                popup::dismiss(id);
                remember_bounds(id, window);
            }
        }

        // Сменилась тема macOS или режим в настройках.
        fn on_theme_colors_changed(&self, _window: Option<&mut Window>, _chrome_theme: i32) {
            settings::appearance_changed();
        }

        fn on_window_closing(&self, _window: Option<&mut Window>) {
            if self.ui_view.borrow().is_some() {
                session::window_closing();
            }
        }

        fn on_window_fullscreen_transition(
            &self,
            window: Option<&mut Window>,
            is_completed: i32,
        ) {
            let Some(window) = window else {
                return;
            };
            if self.ui_view.borrow().is_none() {
                return;
            }
            // Любой переход убирает прежнюю подсказку; интерфейсу и новой подсказке нужен
            // законченный переход.
            let id = WindowId(self.window_id);
            hide_fullscreen_hint(id);
            popup::dismiss(id);
            if let Some(state) = state().window_mut(id) {
                state.in_transition = is_completed == 0;
            }
            if is_completed == 0 {
                return;
            }
            remember_bounds(id, window);
            // Окно вышло из полноэкранного режима (зелёная кнопка, Cmd+Ctrl+F), а
            // страница ещё во весь экран: выводим и её.
            if !is_fullscreen(window) && is_active_content_fullscreen(id) {
                if let Some(state) = state().window_mut(id) {
                    state.window_fullscreen_for_content = false;
                }
                if let Some(host) = active_browser(id).and_then(|browser| browser.host()) {
                    host.exit_fullscreen(1);
                }
            }
            push_fullscreen_state(id);
            if is_fullscreen(window) {
                show_fullscreen_hint(id, is_active_content_fullscreen(id));
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            let id = WindowId(self.window_id);
            macos_hint::remove(id.0);
            // Вьюшки вкладок освобождаем уже без блокировки.
            let closed = {
                let mut state = state();
                state.popups.retain(|(popup, _)| *popup != id);
                if state.active_popup == Some(id) {
                    state.active_popup = None;
                }
                let index = state.windows.iter().position(|window| window.id == id);
                let window = index.map(|index| state.windows.remove(index));
                if let Some(window) = &window {
                    state.closed.push_window(&window.strip, window.last_bounds);
                }
                window
            };
            drop(closed);
            session::changed();
            *self.ui_view.borrow_mut() = None;
            *self.popup_view.borrow_mut() = None;
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            // Окно закрывается, только когда все его сайты согласны (onbeforeunload).
            // Служебная вьюшка закрывается вместе с окном.
            let browsers: Vec<Browser> = if self.ui_view.borrow().is_some() {
                let mut state = state();
                match state.window_mut(WindowId(self.window_id)) {
                    Some(window) => {
                        window.closing = true;
                        window.tabs.iter().filter_map(|tab| tab.browser.clone()).collect()
                    }
                    None => Vec::new(),
                }
            } else {
                self.popup_view
                    .borrow()
                    .as_ref()
                    .and_then(|view| view.browser())
                    .into_iter()
                    .collect()
            };
            let mut all = true;
            for browser in browsers {
                if let Some(host) = browser.host() {
                    all &= host.try_close_browser() != 0;
                }
            }
            i32::from(all)
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            WINDOW_RUNTIME_STYLE
        }

        // Окно браузера без заголовка: кнопки окна стоят в полосе вкладок, окно таскают за
        // её пустые места (`apply_drag_regions`). У всплывающих окон обычный заголовок.
        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            i32::from(self.ui_view.borrow().is_some())
        }

        // Кнопки окна встают посередине этой высоты.
        fn titlebar_height(
            &self,
            _window: Option<&mut Window>,
            titlebar_height: Option<&mut f32>,
        ) -> i32 {
            let Some(height) = titlebar_height.filter(|_| self.ui_view.borrow().is_some()) else {
                return 0;
            };
            *height = TAB_STRIP_HEIGHT as f32;
            1
        }

        // Значения по умолчанию в cef-rs — нули (`Default::default()`), а в C++ CEF —
        // true (cef_window_delegate.h). Без этих методов окно получалось без кнопок
        // закрыть/свернуть/развернуть, его нельзя было свернуть, развернуть и
        // растянуть.
        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
    }
}

wrap_browser_view_delegate! {
    struct UiViewDelegate {
        window: u64,
    }

    impl ViewDelegate {
        // Высота полосы фиксирована, ширину задаёт раскладка (STRETCH). Ширина 1, а не 0:
        // размер с нулевой шириной CEF считает пустым и подставляет размер по умолчанию
        // (вьюшка растягивалась на всё окно).
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1, height: UI_BAR_HEIGHT }
        }

        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1, height: UI_BAR_HEIGHT }
        }

        fn maximum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1, height: UI_BAR_HEIGHT }
        }

        fn on_theme_changed(&self, view: Option<&mut View>) {
            settings::paint(view);
        }
    }

    impl BrowserViewDelegate {
        fn delegate_for_popup_browser_view(
            &self,
            _browser_view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            _is_devtools: i32,
        ) -> Option<BrowserViewDelegate> {
            Some(popup::PopupViewDelegate::new(self.window))
        }

        fn on_popup_browser_view_created(
            &self,
            _browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            _is_devtools: i32,
        ) -> i32 {
            popup::created(self.window, popup_browser_view);
            1
        }

        fn browser_runtime_style(&self) -> RuntimeStyle {
            UI_RUNTIME_STYLE
        }
    }
}

wrap_browser_view_delegate! {
    struct SiteViewDelegate {
        size: (i32, i32),
    }

    impl ViewDelegate {
        // BoxLayout делит остаток после preferred_size. Без общей базы CEF берёт
        // прошлую ширину вкладки, и скрытая половина при каждом показе сжимается.
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1, height: 1 }
        }

        // Виден, пока страница не нарисовалась: сайт рисует свой фон поверх.
        fn on_theme_changed(&self, view: Option<&mut View>) {
            settings::paint(view);
        }
    }

    impl BrowserViewDelegate {
        fn on_popup_browser_view_created(
            &self,
            _browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            _is_devtools: i32,
        ) -> i32 {
            // Всплывающее окно сайта (window.open с размерами) — отдельное окно без
            // полосы интерфейса. Ссылки в новой вкладке сюда не доходят: их открывает
            // `on_before_popup` как вкладки.
            let id = state().ids.next_window();
            let mut delegate = EncryptWindowDelegate::new(
                id.0,
                RefCell::new(None),
                RefCell::new(popup_browser_view.cloned()),
                RefCell::new(None),
                self.size,
            );
            window_create_top_level(Some(&mut delegate));
            1
        }

        fn browser_runtime_style(&self) -> RuntimeStyle {
            TAB_RUNTIME_STYLE
        }
    }
}

// ---------------------------------------------------------------------------
// Служебная вьюшка интерфейса

wrap_client! {
    // Client интерфейса окна `window`.
    struct UiClient {
        window: u64,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(UiLifeSpanHandler::new(self.window))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(UiLoadHandler::new(self.window))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(UiRequestHandler::new())
        }

        fn input_handler(&self) -> Option<InputHandler> {
            Some(KeyHandler::new())
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            Some(UiDragHandler::new(self.window))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(UiContextMenuHandler::new())
        }

        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let (Some(browser), Some(frame), Some(message)) = (browser, frame, message) else {
                return 0;
            };
            if source_process != ProcessId::RENDERER
                || CefString::from(&message.name()).to_string() != COMMAND_MESSAGE
            {
                return 0;
            }
            // Защита в глубину (SPEC §3): этот Client стоит только у служебной вьюшки
            // своего окна, но дополнительно проверяем, что это именно она, её главный
            // фрейм и страница интерфейса. Номер окна берём отсюда, а не из сообщения.
            let window = WindowId(self.window);
            let (expected_ui, dev_origin) = {
                let state = state();
                let ui = state.window(window).and_then(|window| window.ui.clone());
                (ui, state.dev_origin.clone())
            };
            let url = CefString::from(&frame.url()).to_string();
            if !same(browser, expected_ui.as_ref())
                || frame.is_main() == 0
                || !is_ui_url(&url, dev_origin.as_deref())
            {
                eprintln!("[encrypt] ipc: rejected message from {url:?}");
                return 1;
            }
            let json = message
                .argument_list()
                .map(|args| CefString::from(&args.string(0)).to_string())
                .unwrap_or_default();
            match Command::decode(&json) {
                Ok(command) => handle_command(window, command),
                Err(err) => eprintln!("[encrypt] ipc: {err}"),
            }
            1
        }
    }
}

wrap_drag_handler! {
    struct UiDragHandler {
        window: u64,
    }

    impl DragHandler {
        // Интерфейс размечает области в CSS (`-webkit-app-region` в TabStrip.svelte).
        // Служебная вьюшка стоит в углу окна, поэтому координаты совпадают с оконными.
        fn on_draggable_regions_changed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            let id = WindowId(self.window);
            if let Some(window) = state().window_mut(id) {
                window.drag_regions = regions.unwrap_or_default().to_vec();
            }
            apply_drag_regions(id);
        }
    }
}

wrap_context_menu_handler! {
    struct UiContextMenuHandler;

    impl ContextMenuHandler {
        // Меню страницы («Назад», «Печать», «Просмотр кода») у интерфейса не нужно; в
        // адресной строке остаётся меню правки.
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            if let Some(model) = model
                && !params.is_some_and(|params| params.is_editable() != 0)
            {
                model.clear();
            }
        }
    }
}

wrap_life_span_handler! {
    struct UiLifeSpanHandler {
        window: u64,
    }

    impl LifeSpanHandler {
        // Интерфейс открывает только своё окошко поверх страницы.
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let own = popup::client_for(self.window, &url);
            if own.is_some() && let Some(window) = state().window_mut(WindowId(self.window)) {
                window.popup_input = target_frame_name.is_some_and(|name| name.to_string() == "encryptBookmark");
            }
            match (client, own) {
                (Some(client), Some(own)) => {
                    *client = Some(own);
                    0
                }
                _ => 1,
            }
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser.cloned() {
                let mut state = state();
                if let Some(window) = state.window_mut(WindowId(self.window)) {
                    window.ui = Some(browser.clone());
                }
                state.browsers.push(browser);
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            browser_closed(browser);
        }
    }
}

wrap_load_handler! {
    struct UiLoadHandler {
        window: u64,
    }

    impl LoadHandler {
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            // Интерфейс мог загрузиться позже вкладки: отдаём ему текущее состояние.
            let Some(frame) = frame.filter(|frame| frame.is_main() != 0) else {
                return;
            };
            let id = WindowId(self.window);
            settings::ui_loaded(id, &CefString::from(&frame.url()).to_string());
            push_tabs(id);
            bookmarks::send_window(id);
            downloads::send_window(id);
            push_fullscreen_state(id);
            let new_tab = state()
                .window(id)
                .and_then(|window| window.strip.active())
                .is_some_and(|tab| is_new_tab_url(&tab.url));
            if new_tab {
                focus_address_bar(id);
            }
        }
    }
}

wrap_request_handler! {
    struct UiRequestHandler;

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            // Служебная вьюшка показывает только интерфейс: любой другой переход отменяем.
            let url = request
                .map(|request| CefString::from(&request.url()).to_string())
                .unwrap_or_default();
            let dev_origin = state().dev_origin.clone();
            i32::from(!is_ui_url(&url, dev_origin.as_deref()))
        }
    }
}

// ---------------------------------------------------------------------------
// Вкладки сайтов

/// Можно ли вкладке сайта перейти по адресу (docs/tabs.md, «Безопасность»):
/// - интерфейс `encrypt://ui` — никогда;
/// - страница новой вкладки — только в главном фрейме и не редиректом. Сайты
///   (http, https …) сами сослаться на `encrypt://` не могут: схема DISPLAY_ISOLATED;
/// - локальные и служебные схемы Chromium (`file:`, `chrome:` …) и прочие адреса
///   `encrypt:` — никогда, в том числе со страницы новой вкладки.
fn is_allowed_site_url(url: &str, main_frame: bool, is_redirect: bool) -> bool {
    if is_new_tab_url(url) {
        return main_frame && !is_redirect;
    }
    let scheme = url
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .unwrap_or_default();
    !matches!(
        scheme.as_str(),
        "encrypt"
            | "file"
            | "filesystem"
            | "chrome"
            | "chrome-untrusted"
            | "chrome-search"
            | "devtools"
            | "view-source"
    )
}

/// Адрес из `window.open` / ссылки с `target=_blank`, который можно открыть во вкладке.
fn is_web_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower == "about:blank"
}

wrap_client! {
    // Client вкладки. `tab` — идентификатор вкладки, 0 — всплывающее окно сайта.
    struct SiteClient {
        tab: u64,
    }

    impl Client {
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(downloads::Handler::new())
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(media::SitePermissions::new(self.tab))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(SiteDisplayHandler::new(self.tab))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(SiteLifeSpanHandler::new(self.tab))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(SiteLoadHandler::new(self.tab))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(SiteRequestHandler::new(self.tab))
        }

        fn input_handler(&self) -> Option<InputHandler> {
            Some(KeyHandler::new())
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(SiteFocusHandler::new(self.tab))
        }

        // on_process_message_received не переопределён: сообщения от страниц сайтов
        // не обрабатываются вообще.
    }
}

/// Вкладка по идентификатору из Client; `None` у всплывающих окон.
fn tab_id(tab: u64) -> Option<TabId> {
    (tab != 0).then_some(TabId(tab))
}

wrap_display_handler! {
    struct SiteDisplayHandler {
        tab: u64,
    }

    impl DisplayHandler {
        fn on_media_access_change(&self, _browser:Option<&mut Browser>, video:i32, audio:i32) {
            if let Some(tab) = tab_id(self.tab) { media::capture(tab, video!=0, audio!=0); }
        }
        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let Some(id) = tab_id(self.tab) else {
                return;
            };
            if !frame.is_some_and(|frame| frame.is_main() != 0) {
                return;
            }
            let url = url.map(CefString::to_string).unwrap_or_default();
            // Адрес ввели раньше, чем открылась страница новой вкладки: она не должна
            // стереть его.
            if set_navigating(id, false) && is_new_tab_url(&url) {
                set_navigating(id, true);
                return;
            }
            let new_tab = is_new_tab_url(&url).then(|| url.clone());
            media::navigated(id, &url);
            set_tab_url(id, url);
            history::address_changed(id, browser);
            if let Some(url) = new_tab {
                settings::new_tab_opened(id, &url);
            }
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = title.map(CefString::to_string).unwrap_or_default();
            let Some(id) = tab_id(self.tab) else {
                // Всплывающее окно: заголовок окна = заголовок страницы.
                let mut browser = browser.cloned();
                if let Some(window) =
                    browser_view_get_for_browser(browser.as_mut()).and_then(|view| view.window())
                {
                    window.set_title(Some(&CefString::from(title.as_str())));
                }
                return;
            };
            let window = state()
                .window_of(id)
                .filter(|window| window.strip.active_tab() == Some(id))
                .and_then(|window| window.window.clone());
            if let Some(window) = window {
                window.set_title(Some(&CefString::from(title.as_str())));
            }
            history::title_changed(id, &title);
            update_tab(id, |tab| tab.title = title);
        }

        fn on_favicon_urlchange(&self, _browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let Some(id) = tab_id(self.tab) else {
                return;
            };
            // Список принадлежит CEF: читаем его через заимствующую обёртку
            // (BorrowedMut не освобождает список при drop).
            let icon = icon_urls
                .and_then(|list| {
                    let raw: *mut sys::_cef_string_list_t = list.into();
                    CefStringList::from(raw).into_iter().next()
                })
                .map(|url| url.to_string())
                .filter(|url| is_web_url(url) || url.starts_with("data:image/"));
            update_tab(id, |tab| tab.favicon = icon);
            tint_from_icon(id);
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            let Some(id) = tab_id(self.tab) else {
                return;
            };
            let fullscreen = fullscreen != 0;
            if fullscreen { media::cancel(id); }
            let window = state().window_of(id).map(|window| window.id);
            if let Some(window) = window {
                popup::dismiss(window);
            }
            let (window_id, ui, window, restore) = {
                let mut state = state();
                let Some(state) = state.window_of_mut(id) else {
                    return;
                };
                // Входит в режим только активная вкладка; выход (в том числе вкладки,
                // которую только что сделали фоновой) всегда возвращает полосу и окно.
                if fullscreen && state.strip.active_tab() != Some(id) {
                    return;
                }
                state.content_fullscreen = fullscreen;
                let restore = !fullscreen && std::mem::take(&mut state.window_fullscreen_for_content);
                (state.id, state.ui.clone(), state.window.clone(), restore)
            };
            // Полноэкранная страница (видео, Fullscreen API) занимает всё окно: полосу
            // интерфейса прячем, раскладка отдаёт её место сайту.
            if let Some(view) = browser_view_get_for_browser(ui.clone().as_mut()) {
                view.set_visible(i32::from(!fullscreen));
            }
            show_active_tab(window_id, false);
            apply_drag_regions(window_id);
            hide_fullscreen_hint(window_id);
            // Вкладка Alloy сама окно во весь экран не разворачивает (Chrome style
            // разворачивал): делаем это сами и возвращаем окно обратно при выходе, если
            // до страницы оно было обычным.
            let Some(window) = window else {
                return;
            };
            if fullscreen && !is_fullscreen(&window) {
                // Подсказка появится, когда окно закончит переход.
                if let Some(state) = state().window_mut(window_id) {
                    state.window_fullscreen_for_content = true;
                }
                window.set_fullscreen(1);
            } else if fullscreen {
                show_fullscreen_hint(window_id, true);
            } else if restore && is_fullscreen(&window) {
                window.set_fullscreen(0);
            }
        }
    }
}

wrap_focus_handler! {
    struct SiteFocusHandler {
        tab: u64,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            let Some(id) = tab_id(self.tab) else { return };
            let switch = state().window_of(id).is_some_and(|w| {
                !w.content_fullscreen && w.strip.active_tab() != Some(id)
                    && w.visible_pair().is_some_and(|pair| pair.contains(&id))
            });
            if switch { activate_tab(id, false); }
        }

        // Загрузка страницы новой вкладки просит фокус (FOCUS_SOURCE_NAVIGATION) и
        // увела бы его из адресной строки. Как в Chrome, на новой вкладке фокус остаётся в
        // адресной строке; клик по странице (FOCUS_SOURCE_SYSTEM) работает как обычно.
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> i32 {
            if source != FocusSource::NAVIGATION {
                return 0;
            }
            let new_tab = tab_id(self.tab).is_some_and(|id| {
                state()
                    .window_of(id)
                    .is_some_and(|window| {
                        window.strip.active_tab() != Some(id)
                        || window.strip.tab(id).is_some_and(|tab| is_new_tab_url(&tab.url))
                    })
            });
            i32::from(new_tab)
        }
    }
}

wrap_life_span_handler! {
    struct SiteLifeSpanHandler {
        tab: u64,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            // Сайт не открывает служебные и локальные страницы и в новом окне.
            if !is_web_url(&url) {
                return 1;
            }
            let background = target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            let as_tab = background
                || target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB
                || target_disposition == WindowOpenDisposition::NEW_WINDOW;
            if as_tab {
                // Ссылка в новой вкладке (target=_blank, Cmd+клик, window.open без
                // размеров): открываем свою вкладку рядом с текущей, а всплывающее окно
                // CEF отменяем. Связь window.opener при этом теряется (docs/tabs.md).
                open_from_page(self.tab, &url, background);
                return 1;
            }
            // Всплывающее окно (window.open с размерами, вход через OAuth): отдельное
            // окно со своим Client, который не считается вкладкой.
            if let Some(client) = client {
                *client = Some(SiteClient::new(0));
            }
            0
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser.cloned() else {
                return;
            };
            let mut state = state();
            if let Some(id) = tab_id(self.tab)
                && let Some(window) = state.window_of_mut(id)
                && let Some(tab) = window.tabs.iter_mut().find(|tab| tab.id == id)
            {
                tab.browser = Some(browser.clone());
            }
            state.browsers.push(browser);
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            // Всплывающее окно и закрытие окна браузера целиком: стандартный путь, CEF
            // пошлёт окну запрос на закрытие (can_close).
            let Some(id) = tab_id(self.tab) else {
                return 0;
            };
            // Окно закрывается или уже закрыто.
            if state().window_of(id).is_none_or(|window| window.closing) {
                return 0;
            }
            // Закрывается одна вкладка: убираем её вьюшку из окна, дальше CEF уничтожит
            // браузер и вызовет on_before_close.
            remove_tab(id);
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(id) = tab_id(self.tab) {
                media::closed(id);
                settings::settings_closed(id);
            }
            browser_closed(browser);
        }
    }
}

wrap_load_handler! {
    struct SiteLoadHandler {
        tab: u64,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            let Some(id) = tab_id(self.tab) else {
                return;
            };
            update_tab(id, |tab| {
                tab.loading = is_loading != 0;
                tab.can_go_back = can_go_back != 0;
                tab.can_go_forward = can_go_forward != 0;
            });
            // Загрузка кончилась, а страница не сменилась (остановили, скачивание):
            // возвращаем адрес открытой страницы. На новой вкладке оставляем введённый.
            if is_loading == 0 && set_navigating(id, false) {
                let url = browser
                    .and_then(|browser| browser.main_frame())
                    .map(|frame| CefString::from(&frame.url()).to_string())
                    .filter(|url| !url.is_empty() && !is_new_tab_url(url));
                if let Some(url) = url {
                    set_tab_url(id, url);
                }
            }
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            http_status_code: i32,
        ) {
            let Some(frame) = frame.filter(|frame| frame.is_main() != 0) else {
                return;
            };
            // Цвет сайта — из HTML загруженной страницы: своего события в CEF нет, а
            // скрипты и сообщения со страницы запрещены (правило 5).
            let url = CefString::from(&frame.url()).to_string();
            if self.tab != 0 && is_web_url(&url) {
                frame.source(Some(&mut SiteColorVisitor::new(self.tab, url)));
            }
            let (first, timer) = {
                let mut state = state();
                let first = !std::mem::replace(&mut state.first_load_logged, true);
                let timer = match state.new_tab_timer {
                    Some((id, at)) if id.0 == self.tab => state.new_tab_timer.take().map(|_| at),
                    _ => None,
                };
                (first, timer)
            };
            if first {
                log_startup(&format!("first page loaded (HTTP {http_status_code})"));
            }
            if let Some(at) = timer {
                eprintln!(
                    "[encrypt] tabs: tab {} loaded in {:.1} ms",
                    self.tab,
                    at.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }
}

/// Заново читает цвета открытых сайтов: `theme-color` может зависеть от темы.
fn read_site_colors() {
    let pages: Vec<(TabId, Browser)> = state()
        .windows
        .iter()
        .flat_map(|window| window.tabs.iter())
        .filter_map(|tab| Some((tab.id, tab.browser.clone()?)))
        .collect();
    for (id, browser) in pages {
        let Some(frame) = browser.main_frame() else {
            continue;
        };
        let url = CefString::from(&frame.url()).to_string();
        if is_web_url(&url) {
            frame.source(Some(&mut SiteColorVisitor::new(id.0, url)));
        }
    }
}

wrap_string_visitor! {
    struct SiteColorVisitor {
        tab: u64,
        url: String,
    }

    impl CefStringVisitor {
        fn visit(&self, string: Option<&CefString>) {
            let started = Instant::now();
            let html = string.map(CefString::to_string).unwrap_or_default();
            let color = encrypt_core::site_color::from_html(&html, settings::is_dark());
            if debug_tabs() {
                eprintln!(
                    "[encrypt] tabs: tab {} site color {color:?} from {} KB in {:.1} ms",
                    self.tab,
                    html.len() / 1024,
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            // Пока читали HTML, вкладка могла уйти на другой сайт.
            let id = TabId(self.tab);
            let same_site = state()
                .window_of(id)
                .and_then(|window| window.strip.tab(id))
                .is_some_and(|tab| origin_of(&tab.url) == origin_of(&self.url));
            if !same_site {
                return;
            }
            let theme = if color.is_some() { ThemeColor::Set } else { ThemeColor::Missing };
            with_view(id, |view| view.theme = theme);
            if color.is_some() {
                update_tab(id, |tab| tab.site_color = color);
            } else {
                // Прежний цвет остаётся, пока не станет известен цвет значка: панель не
                // мигает при переходах внутри сайта.
                tint_from_icon(id);
            }
        }
    }
}

wrap_request_handler! {
    struct SiteRequestHandler {
        tab: u64,
    }

    impl RequestHandler {
        // Cmd+клик и средняя кнопка по ссылке. В Alloy они приходят сюда, а не в
        // `on_before_popup`; по умолчанию CEF открыл бы ссылку в той же вкладке.
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            let background = target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            let as_tab = background
                || target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB
                || target_disposition == WindowOpenDisposition::NEW_WINDOW;
            if !as_tab {
                return 0;
            }
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            if is_web_url(&url) {
                open_from_page(self.tab, &url, background);
            }
            1
        }

        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            user_gesture: i32,
            is_redirect: i32,
        ) -> i32 {
            let url = request
                .map(|request| CefString::from(&request.url()).to_string())
                .unwrap_or_default();
            let main_frame = frame.is_some_and(|frame| frame.is_main() != 0);
            if main_frame
                && user_gesture != 0
                && is_redirect == 0
                && settings::opened_from_new_tab(tab_id(self.tab), browser.as_deref(), &url)
            {
                return 1;
            }
            let allowed = is_allowed_site_url(&url, main_frame, is_redirect != 0);
            if !allowed {
                eprintln!("[encrypt] tabs: blocked navigation to {url:?}");
            }
            i32::from(!allowed)
        }
    }
}

/// Убирает закрытый браузер из списков; после последнего — выход из цикла событий.
fn browser_closed(browser: Option<&mut Browser>) {
    let Some(browser) = browser.cloned() else {
        return;
    };
    let all_closed = {
        let mut state = state();
        state
            .browsers
            .retain(|known| known.identifier() != browser.identifier());
        for window in &mut state.windows {
            if same(&browser, window.ui.as_ref()) {
                window.ui = None;
            }
            for tab in &mut window.tabs {
                if same(&browser, tab.browser.as_ref()) {
                    tab.browser = None;
                }
            }
        }
        state.browsers.is_empty()
    };
    if all_closed {
        // Последнее окно закрыто: выходим из цикла событий, дальше cef::shutdown.
        quit_message_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_tabs_cannot_open_internal_pages() {
        for url in [
            "encrypt://ui/index.html",
            "encrypt://ui",
            "encrypt://settings/",
            "encrypt://settings/?section=newtab",
            "encrypt://other/",
            "ENCRYPT://ui/",
            "file:///etc/passwd",
            "FILE:///etc/passwd",
            "filesystem:https://a.b/x",
            "chrome://settings",
            "chrome-untrusted://x",
            "devtools://devtools/bundled/inspector.html",
            "view-source:https://a.b/",
        ] {
            assert!(!is_allowed_site_url(url, true, false), "allowed {url}");
        }
    }

    #[test]
    fn new_tab_page_only_in_main_frame_without_redirect() {
        assert!(is_allowed_site_url("encrypt://newtab/", true, false));
        assert!(is_allowed_site_url(
            "encrypt://newtab/?mode=dark",
            true,
            false
        ));
        assert!(!is_allowed_site_url("encrypt://newtab/", false, false));
        assert!(!is_allowed_site_url("encrypt://newtab/", true, true));
    }

    #[test]
    fn web_pages_are_allowed() {
        for url in [
            "https://example.com/",
            "http://localhost:5173/",
            "about:blank",
            "data:text/html,x",
            "blob:https://a.b/1",
        ] {
            assert!(is_allowed_site_url(url, true, false), "blocked {url}");
        }
    }

    #[test]
    fn popups_open_only_web_urls() {
        assert!(is_web_url("https://a.b/"));
        assert!(is_web_url("HTTP://a.b/"));
        assert!(is_web_url("about:blank"));
        assert!(!is_web_url("encrypt://newtab/"));
        assert!(!is_web_url("file:///x"));
        assert!(!is_web_url("javascript:alert(1)"));
    }

    #[test]
    fn commands_with_tab_are_checked_against_the_window() {
        let id = TabId(3);
        for command in [
            Command::CloseTab { id },
            Command::ActivateTab {
                id,
                keep_focus: false,
            },
            Command::MoveTab { id, index: 0 },
            Command::SetTabMuted { id, muted: true },
            Command::ShowTabMenu { id, x: 0, y: 0 },
        ] {
            assert_eq!(command_tab(&command), Some(id), "{command:?}");
        }
        assert_eq!(command_tab(&Command::Back), None);
        assert_eq!(command_tab(&Command::NewTab { url: None }), None);
    }

    #[test]
    fn new_windows_cascade_inside_the_screen() {
        let screen = Some((0, 25, 1440, 875));
        assert_eq!(cascade((80, 50, 1280, 800), screen), (104, 74, 1280, 800));
        assert_eq!(cascade((150, 50, 1280, 800), screen), (0, 25, 1280, 800));
        assert_eq!(cascade((10, 10, 100, 100), None), (34, 34, 100, 100));
    }

    #[test]
    fn torn_off_window_appears_under_the_cursor() {
        let screen = Some((0, 25, 1440, 875));
        let size = (800, 600);
        assert_eq!(
            bounds_at_cursor((500, 200), size, screen),
            (360, 180, 800, 600)
        );
        // У края экрана окно остаётся на нём целиком.
        assert_eq!(bounds_at_cursor((10, 30), size, screen), (0, 25, 800, 600));
        assert_eq!(
            bounds_at_cursor((1430, 890), size, screen),
            (640, 300, 800, 600)
        );
        // Окно больше экрана: виден левый верхний угол с кнопками.
        assert_eq!(
            bounds_at_cursor((700, 400), (2000, 1000), screen),
            (0, 25, 2000, 1000)
        );
        assert_eq!(
            bounds_at_cursor((500, 200), size, None),
            (360, 180, 800, 600)
        );
    }

    #[test]
    fn new_tab_page_has_empty_address() {
        assert_eq!(shown_url("encrypt://newtab/"), "");
        assert_eq!(shown_url("https://a.b/"), "https://a.b/");
        assert_eq!(
            shown_url("encrypt://settings/?mode=dark"),
            "encrypt://settings"
        );
    }
}
