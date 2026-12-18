//! Окно браузера на CEF Views: сверху служебная вьюшка с интерфейсом, под ней вьюшка
//! сайта. Основано на примере cefsimple из cef-rs 158.1.1.
//!
//! У вьюшек разные `Client`: [`UiClient`] принимает команды интерфейса, [`SiteClient`]
//! сообщает о навигации сайта и не принимает process messages вообще.

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Instant;

use cef::*;
use encrypt_ipc::{COMMAND_MESSAGE, Command, Event, UI_START_URL};

use super::scheme;
use crate::Config;
use crate::ui_url::{DEV_ORIGIN_SWITCH, is_ui_url, origin_of};

/// Стиль окна и вьюшки сайта. Chrome style: CEF по умолчанию, с ним работают расширения
/// (проверка в 0.4).
const RUNTIME_STYLE: RuntimeStyle = RuntimeStyle::DEFAULT;

/// Стиль служебной вьюшки интерфейса. В окне Chrome style может быть только одна
/// Chrome-style вьюшка (она у сайта), остальные должны быть Alloy (cef_types_runtime.h).
const UI_RUNTIME_STYLE: RuntimeStyle = RuntimeStyle::ALLOY;

/// Высота полосы интерфейса в точках.
const UI_BAR_HEIGHT: i32 = 44;

/// Фон служебной вьюшки до загрузки интерфейса (ARGB): как `--bg` тёмной темы в
/// ui/src/theme/theme.css, чтобы при старте не мигало белым.
const UI_BACKGROUND: u32 = 0xFF18_181C;

/// Windows virtual key code клавиши Escape (`VKEY_ESCAPE`).
const VK_ESCAPE: i32 = 0x1B;

/// Shift, Control, Alt (Option) и Command в `cef_event_flags_t`
/// (include/internal/cef_types_input.h). Esc с ними — другое сочетание.
const MODIFIER_FLAGS: u32 = (1 << 1) | (1 << 2) | (1 << 3) | (1 << 7);

/// Состояние навигации вкладки сайта для события `NavigationState`.
#[derive(Default, Clone)]
struct Navigation {
    url: String,
    title: String,
    can_go_back: bool,
    can_go_forward: bool,
    loading: bool,
}

/// Открытые браузеры, состояние навигации и замеры старта. Все обращения идут из
/// UI-потока CEF; блокировку нельзя держать во время вызовов CEF: они могут сразу
/// вызвать колбэки.
struct State {
    browsers: Vec<Browser>,
    /// Служебная вьюшка интерфейса.
    ui: Option<Browser>,
    /// Основная вьюшка сайта (не всплывающие окна).
    site: Option<Browser>,
    navigation: Navigation,
    dev_origin: Option<String>,
    started_at: Option<Instant>,
    first_load_logged: bool,
    /// Страница основной вьюшки сайта запросила полноэкранный режим (Fullscreen API).
    /// `on_fullscreen_mode_change` приходит раньше, чем `host.is_fullscreen()` начинает
    /// возвращать `true`, поэтому учитываем оба признака.
    content_fullscreen: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    browsers: Vec::new(),
    ui: None,
    site: None,
    navigation: Navigation {
        url: String::new(),
        title: String::new(),
        can_go_back: false,
        can_go_forward: false,
        loading: false,
    },
    dev_origin: None,
    started_at: None,
    first_load_logged: false,
    content_fullscreen: false,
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
    let browsers = state().browsers.clone();
    if browsers.is_empty() {
        quit_message_loop();
        return;
    }
    for browser in browsers {
        if let Some(host) = browser.host() {
            host.close_browser(0);
        }
    }
}

wrap_task! {
    struct DebugBoundsTask {
        ui: Option<BrowserView>,
        site: Option<BrowserView>,
    }

    impl Task {
        fn execute(&self) {
            let b = |v: &Option<BrowserView>| {
                v.as_ref().map(|v| {
                    let r = v.bounds();
                    let p = v.preferred_size();
                    (r.x, r.y, r.width, r.height, "pref", p.width, p.height)
                })
            };
            eprintln!("[encrypt] views: bounds ui={:?} site={:?}", b(&self.ui), b(&self.site));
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

/// Отправляет интерфейсу текущее состояние навигации сайта.
fn push_navigation_state() {
    let navigation = state().navigation.clone();
    send_to_ui(&Event::NavigationState {
        url: navigation.url,
        title: navigation.title,
        can_go_back: navigation.can_go_back,
        can_go_forward: navigation.can_go_forward,
        loading: navigation.loading,
    });
}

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

/// Выполняет команду интерфейса на основной вьюшке сайта.
fn handle_command(command: Command) {
    let Some(site) = state().site.clone() else {
        return;
    };
    match command {
        Command::Back => site.go_back(),
        Command::Forward => site.go_forward(),
        Command::Reload => site.reload(),
        Command::Navigate { url } => {
            let Some(url) = encrypt_core::normalize_user_url(&url) else {
                eprintln!("[encrypt] ipc: rejected address {url:?}");
                return;
            };
            if let Some(frame) = site.main_frame() {
                frame.load_url(Some(&CefString::from(url.as_str())));
            }
        }
    }
}

/// Главное окно: окно основной вьюшки сайта.
fn main_window() -> Option<Window> {
    let mut site = state().site.clone()?;
    browser_view_get_for_browser(Some(&mut site))?.window()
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

/// Esc без модификаторов: только нажатие, не отпускание.
fn is_plain_escape(event: &KeyboardInputEvent) -> bool {
    event.type_ == KeyEventType::RAWKEYDOWN
        && event.windows_key_code == VK_ESCAPE
        && event.modifiers & MODIFIER_FLAGS == 0
}

// Esc и полноэкранный режим (docs/fullscreen.md), для обеих вьюшек:
// 1. страница в полноэкранном режиме Fullscreen API → Esc выводит из него только
//    страницу, окно остаётся как было (`on_pre_keyboard_event`, до renderer: как в
//    Chromium, страница этот Esc не перехватывает);
// 2. страница или адресная строка отменили keydown → `on_keyboard_event` не
//    вызывается, ничего не делаем;
// 3. иначе, если окно в системном полноэкранном режиме → выход из него.
wrap_input_handler! {
    struct EscapeHandler;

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
            if !is_plain_escape(event) || !is_content_fullscreen(browser) {
                return 0;
            }
            if let Some(host) = browser.host() {
                host.exit_fullscreen(1);
            }
            1
        }

        fn on_keyboard_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyboardInputEvent>,
            _context: Option<&InputEventContext>,
        ) -> i32 {
            if !event.is_some_and(is_plain_escape) {
                return 0;
            }
            let window = browser_view_get_for_browser(browser)
                .and_then(|view| view.window())
                .or_else(main_window);
            match window {
                Some(window) if window.is_fullscreen() != 0 => {
                    window.set_fullscreen(0);
                    1
                }
                _ => 0,
            }
        }
    }
}

/// Функции Chromium, которые выключаем.
///
/// `PressAndHoldEscToExitBrowserFullscreen`: Chrome при входе окна в полноэкранный
/// режим показывает свою английскую подсказку «press and hold Esc» и выходит по
/// удержанию Esc. В Encrypt выход по Esc и подсказка свои (docs/fullscreen.md).
const DISABLED_FEATURES: &[&str] = &["PressAndHoldEscToExitBrowserFullscreen"];

/// Добавляет `features` к `--disable-features`, сохраняя уже заданные там значения.
fn disable_features(command_line: &mut CommandLine, features: &[&str]) {
    let name = CefString::from("disable-features");
    let current = CefString::from(&command_line.switch_value(Some(&name))).to_string();
    let mut list: Vec<&str> = current.split(',').filter(|item| !item.is_empty()).collect();
    for feature in features {
        if !list.contains(feature) {
            list.push(feature);
        }
    }
    command_line
        .append_switch_with_value(Some(&name), Some(&CefString::from(list.join(",").as_str())));
}

/// `cef::App` главного процесса.
pub fn new_app(config: &Config) -> App {
    let dev_origin = config.ui_dev_url.as_deref().and_then(origin_of);
    {
        let mut state = state();
        state.started_at = Some(config.started_at);
        state.dev_origin = dev_origin.clone();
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
        config.window_size,
    )
}

wrap_app! {
    struct EncryptApp {
        start_url: String,
        ui_url: String,
        dev_origin: Option<String>,
        app_name: String,
        window_size: (i32, i32),
    }

    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            scheme::register(registrar);
        }

        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            // Только главный процесс (process_type пустой).
            let is_browser = process_type.is_none_or(|kind| kind.to_string().is_empty());
            if let (true, Some(command_line)) = (is_browser, command_line) {
                disable_features(command_line, DISABLED_FEATURES);
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(EncryptBrowserProcessHandler::new(
                self.start_url.clone(),
                self.ui_url.clone(),
                self.dev_origin.clone(),
                self.app_name.clone(),
                self.window_size,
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
        window_size: (i32, i32),
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);
            log_startup("CEF context initialized");
            if let Some(ui_dir) = scheme::bundled_ui_dir() {
                scheme::install_handler(ui_dir);
            }
            open_window(&self.start_url, &self.ui_url, &self.app_name, self.window_size);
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

/// Создаёт окно: полоса интерфейса `ui_url` сверху, сайт `url` под ней.
fn open_window(url: &str, ui_url: &str, title: &str, size: (i32, i32)) {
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
    let site_view = browser_view_create(
        Some(&mut SiteClient::new()),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        None,
        None,
        Some(&mut SiteViewDelegate::new(size)),
    );
    if std::env::var_os("ENCRYPT_DEBUG_VIEWS").is_some() {
        let style = |v: &Option<BrowserView>| v.as_ref().map(|v| v.runtime_style());
        eprintln!(
            "[encrypt] views: ui={:?} site={:?}",
            style(&ui_view),
            style(&site_view)
        );
    }
    let mut window_delegate = EncryptWindowDelegate::new(
        RefCell::new(ui_view),
        RefCell::new(site_view),
        title.to_owned(),
        size,
    );
    window_create_top_level(Some(&mut window_delegate));
}

wrap_window_delegate! {
    struct EncryptWindowDelegate {
        // `None` у всплывающих окон сайта: в них нет полосы интерфейса.
        ui_view: RefCell<Option<BrowserView>>,
        site_view: RefCell<Option<BrowserView>>,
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
            // высоты (UiViewDelegate), под ней сайт на всё остальное место (flex 1).
            // Вьюшку сайта (Chrome style) нужно добавить в окно первой, поэтому полоса
            // добавляется после неё и переставляется наверх.
            let layout = window.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));
            let mut site = self.site_view.borrow().as_ref().map(View::from);
            let mut ui = self.ui_view.borrow().as_ref().map(View::from);
            if site.is_some() {
                window.add_child_view(site.as_mut());
            }
            if ui.is_some() {
                window.add_child_view(ui.as_mut());
                window.reorder_child_view(ui.as_mut(), 0);
            }
            if let Some(layout) = layout {
                layout.set_flex_for_view(site.as_mut(), 1);
                if ui.is_some() {
                    layout.set_flex_for_view(ui.as_mut(), 0);
                }
            }
            if std::env::var_os("ENCRYPT_DEBUG_VIEWS").is_some() {
                let mut task = DebugBoundsTask::new(
                    self.ui_view.borrow().clone(),
                    self.site_view.borrow().clone(),
                );
                post_delayed_task(ThreadId::UI, Some(&mut task), 1000);
            }
            window.center_window(Some(&Size { width: self.size.0, height: self.size.1 }));
            window.show();
            log_startup("window shown");
        }

        fn on_window_fullscreen_transition(
            &self,
            window: Option<&mut Window>,
            is_completed: i32,
        ) {
            // Сообщаем интерфейсу о главном окне, когда переход закончился.
            let Some(window) = window else {
                return;
            };
            if is_completed == 0 || self.ui_view.borrow().is_none() {
                return;
            }
            let (site, flag) = {
                let state = state();
                (state.site.clone(), state.content_fullscreen)
            };
            let content = flag || site.is_some_and(|site| is_content_fullscreen(&site));
            send_to_ui(&Event::FullscreenChanged {
                fullscreen: window.is_fullscreen() != 0,
                content,
            });
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.ui_view.borrow_mut() = None;
            *self.site_view.borrow_mut() = None;
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            // Окно закрывается, только когда сайт согласен (onbeforeunload и т.п.).
            // Служебная вьюшка закрывается вместе с окном.
            let browser = self.site_view.borrow().as_ref().and_then(|view| view.browser());
            match browser.and_then(|browser| browser.host()) {
                Some(host) => host.try_close_browser(),
                None => 1,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RUNTIME_STYLE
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
            // Всплывающее окно сайта — отдельное окно без полосы интерфейса.
            let mut delegate = EncryptWindowDelegate::new(
                RefCell::new(None),
                RefCell::new(popup_browser_view.cloned()),
                String::new(),
                self.size,
            );
            window_create_top_level(Some(&mut delegate));
            1
        }

        fn browser_runtime_style(&self) -> RuntimeStyle {
            RUNTIME_STYLE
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
            Some(EscapeHandler::new())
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
            // Интерфейс мог загрузиться позже сайта: отдаём ему текущее состояние.
            if frame.is_some_and(|frame| frame.is_main() != 0) {
                push_navigation_state();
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
// Вьюшка сайта

wrap_client! {
    struct SiteClient;

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(SiteDisplayHandler::new())
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(SiteLifeSpanHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(SiteLoadHandler::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(SiteRequestHandler::new())
        }

        fn input_handler(&self) -> Option<InputHandler> {
            Some(EscapeHandler::new())
        }

        // on_process_message_received не переопределён: сообщения от страниц сайтов
        // не обрабатываются вообще.
    }
}

/// `true`, если `browser` — основная вьюшка сайта (не всплывающее окно).
fn is_main_site(browser: Option<&mut Browser>) -> bool {
    browser.is_some_and(|browser| same(browser, state().site.as_ref()))
}

wrap_display_handler! {
    struct SiteDisplayHandler;

    impl DisplayHandler {
        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if !frame.is_some_and(|frame| frame.is_main() != 0) || !is_main_site(browser) {
                return;
            }
            state().navigation.url = url.map(CefString::to_string).unwrap_or_default();
            push_navigation_state();
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let mut browser = browser.cloned();
            if let Some(window) =
                browser_view_get_for_browser(browser.as_mut()).and_then(|view| view.window())
            {
                window.set_title(title);
            }
            if !is_main_site(browser.as_mut()) {
                return;
            }
            state().navigation.title = title.map(CefString::to_string).unwrap_or_default();
            push_navigation_state();
        }

        fn on_fullscreen_mode_change(&self, browser: Option<&mut Browser>, fullscreen: i32) {
            if is_main_site(browser) {
                state().content_fullscreen = fullscreen != 0;
            }
        }
    }
}

wrap_life_span_handler! {
    struct SiteLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser.cloned() {
                let mut state = state();
                // Первый браузер сайта — основная вьюшка; всплывающие окна идут позже
                // через тот же Client.
                if state.site.is_none() {
                    state.site = Some(browser.clone());
                }
                state.browsers.push(browser);
            }
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            // Разрешаем закрытие: для оконного браузера придёт обычное событие закрытия окна.
            0
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            browser_closed(browser);
        }
    }
}

wrap_load_handler! {
    struct SiteLoadHandler;

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            if !is_main_site(browser) {
                return;
            }
            {
                let navigation = &mut state().navigation;
                navigation.loading = is_loading != 0;
                navigation.can_go_back = can_go_back != 0;
                navigation.can_go_forward = can_go_forward != 0;
            }
            push_navigation_state();
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            http_status_code: i32,
        ) {
            if !frame.is_some_and(|frame| frame.is_main() != 0) {
                return;
            }
            let first = {
                let mut state = state();
                !std::mem::replace(&mut state.first_load_logged, true)
            };
            if first {
                log_startup(&format!("first page loaded (HTTP {http_status_code})"));
            }
        }
    }
}

wrap_request_handler! {
    struct SiteRequestHandler;

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            // Вкладка сайта не открывает страницы интерфейса (в т.ч. через редирект).
            let url = request
                .map(|request| CefString::from(&request.url()).to_string())
                .unwrap_or_default();
            i32::from(is_ui_url(&url, None))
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
        if same(&browser, state.site.as_ref()) {
            state.site = None;
        }
        state.browsers.is_empty()
    };
    if all_closed {
        // Последнее окно закрыто: выходим из цикла событий, дальше cef::shutdown.
        quit_message_loop();
    }
}
