//! Окно и браузер на CEF Views. Основано на примере cefsimple из cef-rs 158.1.1.

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Instant;

use cef::*;

use crate::Config;

/// Стиль окна. Chrome style: CEF по умолчанию, с ним работают расширения (проверка в 0.4).
const RUNTIME_STYLE: RuntimeStyle = RuntimeStyle::DEFAULT;

/// Открытые браузеры и замеры старта. Все обращения идут из UI-потока CEF;
/// блокировку нельзя держать во время вызовов CEF, они могут сразу вызвать колбэки.
struct State {
    browsers: Vec<Browser>,
    started_at: Option<Instant>,
    first_load_logged: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    browsers: Vec::new(),
    started_at: None,
    first_load_logged: false,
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
    struct CloseAllBrowsersTask;

    impl Task {
        fn execute(&self) {
            close_all_browsers();
        }
    }
}

/// `cef::App` главного процесса.
pub fn new_app(config: &Config) -> App {
    state().started_at = Some(config.started_at);
    EncryptApp::new(
        config.start_url.clone(),
        config.app_name.clone(),
        config.window_size,
    )
}

wrap_app! {
    struct EncryptApp {
        start_url: String,
        app_name: String,
        window_size: (i32, i32),
    }

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(EncryptBrowserProcessHandler::new(
                self.start_url.clone(),
                self.app_name.clone(),
                self.window_size,
            ))
        }
    }
}

wrap_browser_process_handler! {
    struct EncryptBrowserProcessHandler {
        start_url: String,
        app_name: String,
        window_size: (i32, i32),
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);
            log_startup("CEF context initialized");
            open_window(&self.start_url, &self.app_name, self.window_size);
        }
    }
}

/// Создаёт окно верхнего уровня с браузером, который открывает `url`.
fn open_window(url: &str, title: &str, size: (i32, i32)) {
    let mut client = EncryptClient::new();
    let mut view_delegate = EncryptBrowserViewDelegate::new(size);
    let browser_view = browser_view_create(
        Some(&mut client),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        None,
        None,
        Some(&mut view_delegate),
    );
    let mut window_delegate =
        EncryptWindowDelegate::new(RefCell::new(browser_view), title.to_owned(), size);
    window_create_top_level(Some(&mut window_delegate));
}

wrap_window_delegate! {
    struct EncryptWindowDelegate {
        browser_view: RefCell<Option<BrowserView>>,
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
            let browser_view = self.browser_view.borrow();
            let (Some(window), Some(browser_view)) = (window, browser_view.as_ref()) else {
                return;
            };
            window.set_title(Some(&CefString::from(self.title.as_str())));
            let mut view = View::from(browser_view);
            window.add_child_view(Some(&mut view));
            window.center_window(Some(&Size { width: self.size.0, height: self.size.1 }));
            window.show();
            log_startup("window shown");
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.browser_view.borrow_mut() = None;
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            // Окно закрывается, только когда браузер согласен (onbeforeunload и т.п.).
            let browser = self.browser_view.borrow().as_ref().and_then(|view| view.browser());
            match browser.and_then(|browser| browser.host()) {
                Some(host) => host.try_close_browser(),
                None => 1,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RUNTIME_STYLE
        }
    }
}

wrap_browser_view_delegate! {
    struct EncryptBrowserViewDelegate {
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
            // Всплывающее окно сайта — отдельное окно верхнего уровня.
            let mut delegate = EncryptWindowDelegate::new(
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

wrap_client! {
    struct EncryptClient;

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(EncryptDisplayHandler::new())
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(EncryptLifeSpanHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(EncryptLoadHandler::new())
        }
    }
}

wrap_display_handler! {
    struct EncryptDisplayHandler;

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let mut browser = browser.cloned();
            if let Some(window) =
                browser_view_get_for_browser(browser.as_mut()).and_then(|view| view.window())
            {
                window.set_title(title);
            }
        }
    }
}

wrap_life_span_handler! {
    struct EncryptLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser.cloned() {
                state().browsers.push(browser);
            }
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            // Разрешаем закрытие: для оконного браузера придёт обычное событие закрытия окна.
            0
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let Some(mut browser) = browser.cloned() else {
                return;
            };
            let all_closed = {
                let mut state = state();
                state
                    .browsers
                    .retain(|known| known.is_same(Some(&mut browser)) == 0);
                state.browsers.is_empty()
            };
            if all_closed {
                // Последнее окно закрыто: выходим из цикла событий, дальше cef::shutdown.
                quit_message_loop();
            }
        }
    }
}

wrap_load_handler! {
    struct EncryptLoadHandler;

    impl LoadHandler {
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
