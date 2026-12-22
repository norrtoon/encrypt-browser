//! Окно браузера на CEF Views: сверху служебная вьюшка с интерфейсом, под ней вкладки.
//! Каждая вкладка — своя Alloy BrowserView, видна только активная (docs/tabs.md).
//! Основано на примере cefsimple из cef-rs 158.1.1.
//!
//! У вьюшек разные `Client`: [`UiClient`] принимает команды интерфейса, [`SiteClient`]
//! (по одному на вкладку) сообщает о навигации сайта и не принимает process messages.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::time::Instant;

use cef::*;
use encrypt_core::tabs::{IdGen, Insert, Tab, TabId, Window as TabStrip, WindowId};
use encrypt_core::{NEW_TAB_URL, is_new_tab_url};
use encrypt_ipc::{COMMAND_MESSAGE, Command, Event, UI_START_URL};
use encrypt_platform::{macos, macos_hint};

use super::scheme;
use crate::Config;
use crate::ui_url::{DEV_ORIGIN_SWITCH, is_ui_url, origin_of};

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
/// ui/src/chrome/NavBar.svelte) и линия под ней (1).
const UI_BAR_HEIGHT: i32 = TAB_STRIP_HEIGHT + 40 + 1;

/// Подсказка о выходе из полноэкранного режима: сколько видна и сколько ждать, пока она
/// погаснет (длительность `FADE` в platform/src/macos_hint.rs с запасом).
const HINT_MS: i64 = 2500;
const HINT_FADE_MS: i64 = 300;

/// Фон служебной вьюшки до загрузки интерфейса (ARGB): как `--bg` тёмной темы в
/// ui/src/theme/theme.css, чтобы при старте не мигало белым.
const UI_BACKGROUND: u32 = 0xFF18_181C;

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
struct TabView {
    id: TabId,
    view: BrowserView,
    browser: Option<Browser>,
}

/// Открытые браузеры, вкладки и замеры старта. Все обращения идут из UI-потока CEF;
/// блокировку нельзя держать во время вызовов CEF: они могут сразу вызвать колбэки.
struct State {
    browsers: Vec<Browser>,
    /// Служебная вьюшка интерфейса.
    ui: Option<Browser>,
    /// Главное окно (с полосой интерфейса).
    window: Option<Window>,
    /// Модель вкладок главного окна.
    strip: TabStrip,
    ids: IdGen,
    tabs: Vec<TabView>,
    /// Главное окно закрывается: вкладки закрываются вместе с ним, а не по одной.
    closing_window: bool,
    dev_origin: Option<String>,
    started_at: Option<Instant>,
    first_load_logged: bool,
    window_size: (i32, i32),
    /// Активная вкладка в полноэкранном режиме Fullscreen API (видео, элемент).
    /// `on_fullscreen_mode_change` приходит раньше, чем `host.is_fullscreen()` начинает
    /// возвращать `true`, поэтому учитываем оба признака.
    content_fullscreen: bool,
    /// Окно перешло в полноэкранный режим из-за страницы: при выходе страницы окно
    /// возвращается в обычный режим.
    window_fullscreen_for_content: bool,
    /// Области полосы вкладок, за которые перетаскивается окно.
    drag_regions: Vec<DraggableRegion>,
    /// Замер новой вкладки (`ENCRYPT_DEBUG_TABS`): вкладка и момент команды.
    new_tab_timer: Option<(TabId, Instant)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    browsers: Vec::new(),
    ui: None,
    window: None,
    strip: TabStrip::new(WindowId(0)),
    ids: IdGen::new(),
    tabs: Vec::new(),
    closing_window: false,
    dev_origin: None,
    started_at: None,
    first_load_logged: false,
    window_size: (1280, 800),
    content_fullscreen: false,
    window_fullscreen_for_content: false,
    drag_regions: Vec::new(),
    new_tab_timer: None,
});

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
    let (browsers, window) = {
        let mut state = state();
        state.closing_window = true;
        (state.browsers.clone(), state.window.clone())
    };
    if browsers.is_empty() {
        quit_message_loop();
        return;
    }
    // Главное окно закрываем целиком: can_close спросит вкладки (onbeforeunload).
    if let Some(window) = window {
        window.close();
    }
    for browser in browsers {
        if let Some(host) = browser.host() {
            host.close_browser(0);
        }
    }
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

/// Браузер активной вкладки.
fn active_browser() -> Option<Browser> {
    let state = state();
    let active = state.strip.active_tab()?;
    state
        .tabs
        .iter()
        .find(|tab| tab.id == active)
        .and_then(|tab| tab.browser.clone())
}

/// Адрес для адресной строки: на странице новой вкладки строка пустая.
fn shown_url(url: &str) -> String {
    if is_new_tab_url(url) {
        String::new()
    } else {
        url.to_owned()
    }
}

/// Отправляет интерфейсу полный список вкладок.
fn push_tabs() {
    let event = {
        let state = state();
        Event::TabsChanged {
            tabs: state.strip.tabs().iter().map(tab_for_ui).collect(),
            active: state.strip.active_tab(),
        }
    };
    send_to_ui(&event);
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
    let tab = {
        let mut state = state();
        let Some(tab) = state.strip.tab_mut(id) else {
            return;
        };
        let before = tab.clone();
        change(tab);
        if *tab == before {
            return;
        }
        tab_for_ui(tab)
    };
    send_to_ui(&Event::TabUpdated { tab });
}

/// Открывает вкладку. `url` — `None` для страницы новой вкладки.
pub fn open_tab(url: Option<&str>, opener: Option<TabId>, at: Insert, activate: bool) {
    let url = url.unwrap_or(NEW_TAB_URL).to_owned();
    let started = Instant::now();
    let (id, window, size) = {
        let mut state = state();
        let Some(window) = state.window.clone() else {
            return;
        };
        let id = state.ids.next_tab();
        (id, window, state.window_size)
    };
    let Some(view) = browser_view_create(
        Some(&mut SiteClient::new(id.0)),
        Some(&CefString::from(url.as_str())),
        Some(&BrowserSettings::default()),
        None,
        None,
        Some(&mut SiteViewDelegate::new(size)),
    ) else {
        return;
    };
    // Вкладку записываем до добавления в окно: браузер создаётся прямо в
    // `add_child_view`, и `on_after_created` должен её найти.
    {
        let mut state = state();
        state.tabs.push(TabView {
            id,
            view: view.clone(),
            browser: None,
        });
        let tab = Tab {
            opener,
            title: if is_new_tab_url(&url) {
                "Новая вкладка".to_owned()
            } else {
                String::new()
            },
            ..Tab::new(id, url.as_str())
        };
        state.strip.insert(tab, at, activate);
        if debug_tabs() {
            state.new_tab_timer = Some((id, started));
        }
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
    push_tabs();
    if state().strip.active_tab() == Some(id) {
        show_active_tab(true);
    }
    if debug_tabs() {
        eprintln!(
            "[encrypt] tabs: tab {} created and shown in {:.1} ms",
            id.0,
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// Показывает активную вкладку и прячет остальные. `focus` — перевести на неё фокус (на
/// новой вкладке — в адресную строку).
fn show_active_tab(focus: bool) {
    let (active, views, new_tab, title) = {
        let state = state();
        let active = state.strip.active().cloned();
        let views: Vec<(TabId, BrowserView)> = state
            .tabs
            .iter()
            .map(|tab| (tab.id, tab.view.clone()))
            .collect();
        let new_tab = active.as_ref().is_some_and(|tab| is_new_tab_url(&tab.url));
        let title = active.as_ref().map(|tab| tab.title.clone());
        (active.map(|tab| tab.id), views, new_tab, title)
    };
    let mut shown = None;
    for (id, view) in views {
        let visible = Some(id) == active;
        if visible {
            shown = Some(view.clone());
        }
        if (view.is_visible() != 0) != visible {
            view.set_visible(i32::from(visible));
        }
    }
    if let (Some(window), Some(title)) = (state().window.clone(), title) {
        window.set_title(Some(&CefString::from(title.as_str())));
    }
    if !focus {
        return;
    }
    if new_tab {
        focus_address_bar();
    } else if let Some(view) = shown {
        view.request_focus();
    }
}

/// Фокус в адресную строку сейчас и ещё раз следующей задачей UI-потока: вкладка, которая
/// только что стала видимой, и `autofocus` на странице новой вкладки могут забрать фокус
/// после нас.
fn focus_address_bar() {
    focus_address_bar_now();
    let mut task = FocusAddressBarTask::new();
    post_task(ThreadId::UI, Some(&mut task));
}

wrap_task! {
    struct FocusAddressBarTask;

    impl Task {
        fn execute(&self) {
            focus_address_bar_now();
        }
    }
}

/// Фокус в адресную строку: сначала в служебную вьюшку, потом в само поле.
fn focus_address_bar_now() {
    let ui = state().ui.clone();
    if let Some(view) = browser_view_get_for_browser(ui.clone().as_mut()) {
        view.request_focus();
    }
    send_to_ui(&Event::FocusAddressBar);
}

/// Делает вкладку активной. `focus` — перевести на неё фокус.
fn activate_tab(id: TabId, focus: bool) {
    let (changed, previous) = {
        let mut state = state();
        let previous = state.strip.active_tab();
        (state.strip.activate(id), previous)
    };
    if !changed {
        return;
    }
    if previous == Some(id) {
        // Клик по активной вкладке увёл фокус в полосу: возвращаем его.
        if focus {
            show_active_tab(true);
        }
        return;
    }
    // Полноэкранная страница не переживает переключение вкладок (как в Chrome).
    let fullscreen = std::mem::take(&mut state().content_fullscreen);
    if fullscreen {
        let old = previous.and_then(|previous| {
            state()
                .tabs
                .iter()
                .find(|tab| tab.id == previous)
                .and_then(|tab| tab.browser.clone())
        });
        if let Some(host) = old.and_then(|browser| browser.host()) {
            host.exit_fullscreen(1);
        }
    }
    push_tabs();
    show_active_tab(focus);
}

/// Закрывает вкладку (с onbeforeunload). Последняя вкладка закрывает окно, как в Chrome.
fn close_tab(id: TabId) {
    let (window, last, browser) = {
        let mut state = state();
        if state.strip.tab(id).is_none() {
            return;
        }
        // Пользователь мог отменить закрытие окна в onbeforeunload: теперь закрываем
        // одну вкладку.
        state.closing_window = false;
        let browser = state
            .tabs
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.browser.clone());
        (state.window.clone(), state.strip.len() == 1, browser)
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
        // Браузер ещё не создан: убираем вьюшку сразу.
        None => remove_tab(id),
    }
}

/// Убирает вкладку из модели и окна, показывает следующую активную.
fn remove_tab(id: TabId) {
    let (view, window, was_active) = {
        let mut state = state();
        let was_active = state.strip.active_tab() == Some(id);
        state.strip.close(id);
        let index = state.tabs.iter().position(|tab| tab.id == id);
        let view = index.map(|index| state.tabs.remove(index).view);
        (view, state.window.clone(), was_active)
    };
    if let (Some(view), Some(window)) = (view, window) {
        let mut child = View::from(&view);
        window.remove_child_view(Some(&mut child));
    }
    push_tabs();
    if was_active {
        show_active_tab(true);
    }
}

fn move_tab(id: TabId, index: usize) {
    if state().strip.move_tab(id, index).is_some() {
        push_tabs();
    }
}

fn set_tab_pinned(id: TabId, pinned: bool) {
    if state().strip.set_pinned(id, pinned).is_some() {
        push_tabs();
    }
}

fn set_tab_muted(id: TabId, muted: bool) {
    let host = {
        let state = state();
        let tab = state.tabs.iter().find(|tab| tab.id == id);
        tab.and_then(|tab| tab.browser.clone())
    }
    .and_then(|browser| browser.host());
    if let Some(host) = host {
        host.set_audio_muted(i32::from(muted));
        update_tab(id, |tab| tab.muted = muted);
    }
}

/// Пункты меню вкладки. Номера — от `MENU_ID_USER_FIRST` (include/internal/cef_types.h).
const MENU_PIN: i32 = 26500;
const MENU_MUTE: i32 = 26501;
const MENU_CLOSE: i32 = 26502;

/// Показывает меню вкладки в точке (`x`, `y`) служебной вьюшки. Меню системное: вьюшка
/// интерфейса ниже меню, и нарисованное в ней обрезалось бы.
fn show_tab_menu(id: TabId, x: i32, y: i32) {
    let (tab, window) = {
        let state = state();
        (state.strip.tab(id).cloned(), state.window.clone())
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
            let Some(tab) = state().strip.tab(id).cloned() else {
                return;
            };
            match command_id {
                MENU_PIN => set_tab_pinned(id, !tab.pinned),
                MENU_MUTE => set_tab_muted(id, !tab.muted),
                MENU_CLOSE => close_tab(id),
                _ => {}
            }
        }
    }
}

/// Новая вкладка (Cmd+T, «+»).
pub fn new_tab() {
    open_tab(None, None, Insert::End, true);
}

/// Закрыть активную вкладку (Cmd+W).
pub fn close_active_tab() {
    let active = state().strip.active_tab();
    if let Some(id) = active {
        close_tab(id);
    }
}

/// Соседняя вкладка по кругу (Ctrl+Tab, Ctrl+Shift+Tab).
pub fn select_neighbor_tab(step: isize) {
    let id = state().strip.neighbor_of_active(step);
    if let Some(id) = id {
        activate_tab(id, true);
    }
}

/// Вкладка по номеру (Cmd+1…8), Cmd+9 — последняя.
fn select_tab_number(number: usize) {
    let id = {
        let state = state();
        if number >= 9 {
            state.strip.last_tab()
        } else {
            state.strip.tab_at(number.saturating_sub(1))
        }
    };
    if let Some(id) = id {
        activate_tab(id, true);
    }
}

// ---------------------------------------------------------------------------
// Интерфейс

/// Отправляет событие служебной вьюшке интерфейса.
fn send_to_ui(event: &Event) {
    let ui = state().ui.clone();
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

/// Выполняет команду интерфейса.
fn handle_command(command: Command) {
    match command {
        Command::Back => {
            if let Some(browser) = active_browser() {
                browser.go_back();
            }
        }
        Command::Forward => {
            if let Some(browser) = active_browser() {
                browser.go_forward();
            }
        }
        Command::Reload => {
            if let Some(browser) = active_browser() {
                browser.reload();
            }
        }
        Command::Stop => {
            if let Some(browser) = active_browser() {
                browser.stop_load();
            }
        }
        Command::Navigate { url } => {
            let Some(url) = encrypt_core::normalize_user_url(&url) else {
                eprintln!("[encrypt] ipc: rejected address {url:?}");
                return;
            };
            let Some(mut browser) = active_browser() else {
                return;
            };
            if let Some(frame) = browser.main_frame() {
                frame.load_url(Some(&CefString::from(url.as_str())));
            }
            // Как в Chrome: после ввода адреса фокус уходит на страницу (прокрутка
            // клавишами, ввод на сайте).
            if let Some(view) = browser_view_get_for_browser(Some(&mut browser)) {
                view.request_focus();
            }
        }
        Command::NewTab { url } => match url {
            None => new_tab(),
            Some(url) => match encrypt_core::normalize_user_url(&url) {
                Some(url) => open_tab(Some(&url), None, Insert::End, true),
                None => eprintln!("[encrypt] ipc: rejected address {url:?}"),
            },
        },
        Command::CloseTab { id } => close_tab(id),
        Command::ActivateTab { id, keep_focus } => activate_tab(id, !keep_focus),
        Command::MoveTab { id, index } => move_tab(id, index),
        Command::SetTabMuted { id, muted } => set_tab_muted(id, muted),
        Command::ShowTabMenu { id, x, y } => show_tab_menu(id, x, y),
    }
}

// ---------------------------------------------------------------------------
// Полноэкранный режим

/// Главное окно.
fn main_window() -> Option<Window> {
    state().window.clone()
}

/// Главное окно в полноэкранном режиме (для текста пункта меню «Вид»).
pub fn is_main_window_fullscreen() -> bool {
    main_window().is_some_and(|window| window.is_fullscreen() != 0)
}

/// Входит в полноэкранный режим главного окна или выходит из него (меню «Вид»,
/// Cmd+Ctrl+F).
pub fn toggle_main_window_fullscreen() {
    if let Some(window) = main_window() {
        window.set_fullscreen(i32::from(window.is_fullscreen() == 0));
    }
}

/// Страница `browser` в полноэкранном режиме Fullscreen API (видео, элемент).
fn is_content_fullscreen(browser: &Browser) -> bool {
    browser.host().is_some_and(|host| host.is_fullscreen() != 0)
}

/// Страница активной вкладки в полноэкранном режиме.
fn is_active_content_fullscreen() -> bool {
    state().content_fullscreen || active_browser().is_some_and(|b| is_content_fullscreen(&b))
}

/// Окно в полноэкранном режиме, а страница — нет: тогда Esc нужно держать.
fn is_window_only_fullscreen() -> bool {
    !is_active_content_fullscreen() && is_main_window_fullscreen()
}

/// Сообщает интерфейсу режим окна.
fn push_fullscreen_state() {
    send_to_ui(&Event::FullscreenChanged {
        fullscreen: is_main_window_fullscreen(),
        content: is_active_content_fullscreen(),
    });
}

/// Ставит окну области перетаскивания. Пока страница во весь экран, полосы вкладок нет и
/// таскать окно не за что: иначе они накрыли бы верх страницы.
fn apply_drag_regions() {
    let (window, regions) = {
        let state = state();
        let regions = if state.content_fullscreen {
            Vec::new()
        } else {
            state.drag_regions.clone()
        };
        (state.window.clone(), regions)
    };
    if let Some(window) = window {
        window.set_draggable_regions(Some(&regions));
    }
}

thread_local! {
    /// Номер показанной подсказки: устаревшие задачи новую подсказку не трогают.
    static HINT: Cell<u64> = const { Cell::new(0) };
}

/// Показывает подсказку, как выйти из полноэкранного режима (docs/fullscreen.md).
/// `content` — во весь экран страница, а не окно.
fn show_fullscreen_hint(content: bool) {
    let Some(window) = main_window() else {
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
    // SAFETY: окно живо, `window_handle` на macOS — его NSView.
    unsafe { macos_hint::show(window.window_handle().cast(), text, f64::from(top)) };
    let hint = HINT.get().wrapping_add(1);
    HINT.set(hint);
    let mut task = HintTask::new(hint, false);
    post_delayed_task(ThreadId::UI, Some(&mut task), HINT_MS);
}

/// Убирает подсказку сразу: режим уже закончился.
fn hide_fullscreen_hint() {
    HINT.set(HINT.get().wrapping_add(1));
    macos_hint::remove();
}

wrap_task! {
    struct HintTask {
        hint: u64,
        faded: bool,
    }

    impl Task {
        fn execute(&self) {
            if HINT.get() != self.hint {
                return;
            }
            if self.faded {
                macos_hint::remove();
            } else {
                macos_hint::fade_out();
                let mut task = HintTask::new(self.hint, true);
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
    }

    impl Task {
        fn execute(&self) {
            let (press, held) = ESC_HOLD.get();
            if held && press == self.press && is_window_only_fullscreen()
                && let Some(window) = main_window()
            {
                window.set_fullscreen(0);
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
            let Some(event) = event else {
                return 0;
            };
            if event.type_ == KeyEventType::RAWKEYDOWN
                && event.modifiers & MODIFIER_FLAGS == COMMAND_FLAG
                && VK_DIGITS.contains(&event.windows_key_code)
            {
                select_tab_number((event.windows_key_code - 0x30) as usize);
                return 1;
            }
            if event.type_ == KeyEventType::RAWKEYDOWN
                && event.windows_key_code == VK_TAB
                && event.modifiers & (MODIFIER_FLAGS & !SHIFT_FLAG) == CONTROL_FLAG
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
            if let Some(browser) = browser.filter(|browser| is_content_fullscreen(browser)) {
                if let Some(host) = browser.host() {
                    host.exit_fullscreen(1);
                }
                return 1;
            }
            if event.modifiers & REPEAT_FLAG == 0 && is_window_only_fullscreen() {
                let press = ESC_HOLD.get().0.wrapping_add(1);
                ESC_HOLD.set((press, true));
                let mut task = EscHoldTask::new(press);
                post_delayed_task(ThreadId::UI, Some(&mut task), ESC_HOLD_MS);
            }
            0
        }
    }
}

// ---------------------------------------------------------------------------
// Запуск и окно

/// `cef::App` главного процесса.
pub fn new_app(config: &Config) -> App {
    let dev_origin = config.ui_dev_url.as_deref().and_then(origin_of);
    {
        let mut state = state();
        state.started_at = Some(config.started_at);
        state.dev_origin = dev_origin.clone();
        state.window_size = config.window_size;
    }
    let ui_url = match (&config.ui_dev_url, &dev_origin) {
        (Some(url), Some(_)) => url.clone(),
        _ => UI_START_URL.to_owned(),
    };
    EncryptApp::new(
        config.start_url.clone(),
        ui_url,
        dev_origin,
        config.app_name.clone(),
    )
}

wrap_app! {
    struct EncryptApp {
        start_url: String,
        ui_url: String,
        dev_origin: Option<String>,
        app_name: String,
    }

    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            scheme::register(registrar);
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(EncryptBrowserProcessHandler::new(
                self.start_url.clone(),
                self.ui_url.clone(),
                self.dev_origin.clone(),
                self.app_name.clone(),
            ))
        }
    }
}

wrap_browser_process_handler! {
    struct EncryptBrowserProcessHandler {
        start_url: String,
        ui_url: String,
        dev_origin: Option<String>,
        app_name: String,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);
            log_startup("CEF context initialized");
            if let Some(ui_dir) = scheme::bundled_ui_dir() {
                scheme::install_handlers(ui_dir);
            }
            open_window(&self.start_url, &self.ui_url, &self.app_name);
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

/// Создаёт главное окно: полоса интерфейса `ui_url` сверху, первая вкладка `url` под ней.
fn open_window(url: &str, ui_url: &str, title: &str) {
    let ui_settings = BrowserSettings {
        background_color: UI_BACKGROUND,
        ..Default::default()
    };
    let ui_view = browser_view_create(
        Some(&mut UiClient::new()),
        Some(&CefString::from(ui_url)),
        Some(&ui_settings),
        None,
        None,
        Some(&mut UiViewDelegate::new()),
    );
    let size = state().window_size;
    let mut window_delegate = EncryptWindowDelegate::new(
        RefCell::new(ui_view),
        RefCell::new(None),
        url.to_owned(),
        title.to_owned(),
        size,
    );
    window_create_top_level(Some(&mut window_delegate));
}

wrap_window_delegate! {
    struct EncryptWindowDelegate {
        // Полоса интерфейса; `None` у всплывающих окон сайта.
        ui_view: RefCell<Option<BrowserView>>,
        // Сайт всплывающего окна; у главного окна вкладки хранятся в `State`.
        popup_view: RefCell<Option<BrowserView>>,
        // Адрес первой вкладки главного окна.
        start_url: String,
        title: String,
        size: (i32, i32),
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.size.0, height: self.size.1 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else {
                return;
            };
            if !self.title.is_empty() {
                window.set_title(Some(&CefString::from(self.title.as_str())));
            }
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
                state().window = Some(window.clone());
                open_tab(Some(&self.start_url), None, Insert::End, true);
            } else if popup.is_some() {
                window.add_child_view(popup.as_mut());
                if let Some(layout) = &layout {
                    layout.set_flex_for_view(popup.as_mut(), 1);
                }
            }
            window.center_window(Some(&Size { width: self.size.0, height: self.size.1 }));
            window.show();
            if ui.is_some() {
                log_startup("window shown");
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
            hide_fullscreen_hint();
            if is_completed == 0 {
                return;
            }
            // Окно вышло из полноэкранного режима (зелёная кнопка, Cmd+Ctrl+F), а
            // страница ещё во весь экран: выводим и её.
            if window.is_fullscreen() == 0 && is_active_content_fullscreen() {
                state().window_fullscreen_for_content = false;
                if let Some(host) = active_browser().and_then(|browser| browser.host()) {
                    host.exit_fullscreen(1);
                }
            }
            push_fullscreen_state();
            if window.is_fullscreen() != 0 {
                show_fullscreen_hint(is_active_content_fullscreen());
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            if self.ui_view.borrow().is_some() {
                let mut state = state();
                state.window = None;
                state.tabs.clear();
            }
            *self.ui_view.borrow_mut() = None;
            *self.popup_view.borrow_mut() = None;
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            // Окно закрывается, только когда все его сайты согласны (onbeforeunload).
            // Служебная вьюшка закрывается вместе с окном.
            let browsers: Vec<Browser> = if self.ui_view.borrow().is_some() {
                let mut state = state();
                state.closing_window = true;
                state.tabs.iter().filter_map(|tab| tab.browser.clone()).collect()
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

        // Главное окно без заголовка: кнопки окна стоят в полосе вкладок, окно таскают за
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
    struct UiViewDelegate {}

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
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            UI_RUNTIME_STYLE
        }
    }
}

wrap_browser_view_delegate! {
    struct SiteViewDelegate {
        size: (i32, i32),
    }

    impl ViewDelegate {}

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
            let mut delegate = EncryptWindowDelegate::new(
                RefCell::new(None),
                RefCell::new(popup_browser_view.cloned()),
                String::new(),
                String::new(),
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
    struct UiClient;

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(UiLifeSpanHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(UiLoadHandler::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(UiRequestHandler::new())
        }

        fn input_handler(&self) -> Option<InputHandler> {
            Some(KeyHandler::new())
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            Some(UiDragHandler::new())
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
            // Защита в глубину (SPEC §3): этот Client стоит только у служебной вьюшки,
            // но дополнительно проверяем, что это именно она, её главный фрейм и
            // страница интерфейса.
            let (expected_ui, dev_origin) = {
                let state = state();
                (state.ui.clone(), state.dev_origin.clone())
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
                Ok(command) => handle_command(command),
                Err(err) => eprintln!("[encrypt] ipc: {err}"),
            }
            1
        }
    }
}

wrap_drag_handler! {
    struct UiDragHandler;

    impl DragHandler {
        // Интерфейс размечает области в CSS (`-webkit-app-region` в TabStrip.svelte).
        // Служебная вьюшка стоит в углу окна, поэтому координаты совпадают с оконными.
        fn on_draggable_regions_changed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            state().drag_regions = regions.unwrap_or_default().to_vec();
            apply_drag_regions();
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
    struct UiLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser.cloned() {
                let mut state = state();
                state.ui = Some(browser.clone());
                state.browsers.push(browser);
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            browser_closed(browser);
        }
    }
}

wrap_load_handler! {
    struct UiLoadHandler;

    impl LoadHandler {
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            // Интерфейс мог загрузиться позже вкладки: отдаём ему текущее состояние.
            if !frame.is_some_and(|frame| frame.is_main() != 0) {
                return;
            }
            push_tabs();
            push_fullscreen_state();
            let new_tab = state().strip.active().is_some_and(|tab| is_new_tab_url(&tab.url));
            if new_tab {
                focus_address_bar();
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
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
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
            update_tab(id, |tab| {
                // Иконка и цвет относятся к прежнему сайту. Внутри сайта оставляем их до
                // новых: иначе панель мигала бы при каждом переходе.
                if origin_of(&tab.url) != origin_of(&url) {
                    tab.favicon = None;
                    tab.site_color = None;
                }
                tab.url = url;
            });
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
            if state().strip.active_tab() == Some(id)
                && let Some(window) = main_window()
            {
                window.set_title(Some(&CefString::from(title.as_str())));
            }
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
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            let Some(id) = tab_id(self.tab) else {
                return;
            };
            let fullscreen = fullscreen != 0;
            let (ui, window, restore) = {
                let mut state = state();
                // Входит в режим только активная вкладка; выход (в том числе вкладки,
                // которую только что сделали фоновой) всегда возвращает полосу и окно.
                if fullscreen && state.strip.active_tab() != Some(id) {
                    return;
                }
                state.content_fullscreen = fullscreen;
                let restore = !fullscreen && std::mem::take(&mut state.window_fullscreen_for_content);
                (state.ui.clone(), state.window.clone(), restore)
            };
            // Полноэкранная страница (видео, Fullscreen API) занимает всё окно: полосу
            // интерфейса прячем, раскладка отдаёт её место сайту.
            if let Some(view) = browser_view_get_for_browser(ui.clone().as_mut()) {
                view.set_visible(i32::from(!fullscreen));
            }
            apply_drag_regions();
            hide_fullscreen_hint();
            // Вкладка Alloy сама окно во весь экран не разворачивает (Chrome style
            // разворачивал): делаем это сами и возвращаем окно обратно при выходе, если
            // до страницы оно было обычным.
            let Some(window) = window else {
                return;
            };
            if fullscreen && window.is_fullscreen() == 0 {
                // Подсказка появится, когда окно закончит переход.
                state().window_fullscreen_for_content = true;
                window.set_fullscreen(1);
            } else if fullscreen {
                show_fullscreen_hint(true);
            } else if restore && window.is_fullscreen() != 0 {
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
        // Загрузка страницы новой вкладки просит фокус (FOCUS_SOURCE_NAVIGATION) и
        // увела бы его из адресной строки. Как в Chrome, на новой вкладке фокус остаётся в
        // адресной строке; клик по странице (FOCUS_SOURCE_SYSTEM) работает как обычно.
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> i32 {
            if source != FocusSource::NAVIGATION {
                return 0;
            }
            let new_tab = tab_id(self.tab).is_some_and(|id| {
                state().strip.tab(id).is_some_and(|tab| is_new_tab_url(&tab.url))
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
                open_tab(Some(&url), tab_id(self.tab), Insert::AfterOpener, !background);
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
                && let Some(tab) = state.tabs.iter_mut().find(|tab| tab.id == id)
            {
                tab.browser = Some(browser.clone());
            }
            state.browsers.push(browser);
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            // Всплывающее окно и закрытие главного окна целиком: стандартный путь, CEF
            // пошлёт окну запрос на закрытие (can_close).
            let Some(id) = tab_id(self.tab) else {
                return 0;
            };
            if state().closing_window {
                return 0;
            }
            // Закрывается одна вкладка: убираем её вьюшку из окна, дальше CEF уничтожит
            // браузер и вызовет on_before_close.
            remove_tab(id);
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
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
            _browser: Option<&mut Browser>,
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

wrap_string_visitor! {
    struct SiteColorVisitor {
        tab: u64,
        url: String,
    }

    impl CefStringVisitor {
        fn visit(&self, string: Option<&CefString>) {
            let started = Instant::now();
            let html = string.map(CefString::to_string).unwrap_or_default();
            let color = encrypt_core::site_color::from_html(&html, macos::is_dark_mode());
            if debug_tabs() {
                eprintln!(
                    "[encrypt] tabs: tab {} site color {color:?} from {} KB in {:.1} ms",
                    self.tab,
                    html.len() / 1024,
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            update_tab(TabId(self.tab), |tab| {
                // Пока читали HTML, вкладка могла уйти на другой сайт.
                if origin_of(&tab.url) == origin_of(&self.url) {
                    tab.site_color = color;
                }
            });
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
                open_tab(Some(&url), tab_id(self.tab), Insert::AfterOpener, !background);
            }
            1
        }

        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            is_redirect: i32,
        ) -> i32 {
            let url = request
                .map(|request| CefString::from(&request.url()).to_string())
                .unwrap_or_default();
            let main_frame = frame.is_some_and(|frame| frame.is_main() != 0);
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
        if same(&browser, state.ui.as_ref()) {
            state.ui = None;
        }
        for tab in &mut state.tabs {
            if same(&browser, tab.browser.as_ref()) {
                tab.browser = None;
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
    fn new_tab_page_has_empty_address() {
        assert_eq!(shown_url("encrypt://newtab/"), "");
        assert_eq!(shown_url("https://a.b/"), "https://a.b/");
    }
}
