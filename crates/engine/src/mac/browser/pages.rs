//! Страницы браузера со своим мостом (`encrypt://settings`, `encrypt://history`): вкладки,
//! отправка событий и проверка команд (docs/ipc.md). Что умеет каждая — в `settings.rs` и
//! `history.rs`.

use encrypt_ipc::history::HISTORY_MESSAGE;
use encrypt_ipc::settings::SETTINGS_MESSAGE;

use super::*;

/// Адрес страницы с темой: первый кадр сразу в нужных цветах.
pub(super) fn themed_url(page: OwnPage) -> String {
    format!("{}/?{}", page.origin(), state().prefs.theme_query())
}

/// Открывает страницу в последнем активном окне (пункт меню).
pub fn open_page(page: OwnPage) {
    let window = state().recent_window().map(|window| window.id);
    let url = themed_url(page);
    match window {
        Some(window) => {
            show(window, page, &url);
            raise_window(window);
        }
        // Остались только всплывающие окна сайтов.
        None => {
            open_window(vec![tab_to_open(Some(&url))], 0, None);
        }
    }
}

/// Вкладка окна, в которой открыта страница.
pub(super) fn open_tab(window: WindowId, page: OwnPage) -> Option<TabId> {
    let state = state();
    let mut tabs = state.window(window)?.strip.tabs().iter();
    tabs.find(|tab| OwnPage::of(&tab.url) == Some(page))
        .map(|tab| tab.id)
}

/// Показывает страницу в окне: переходит на открытую вкладку или открывает новую по `url`.
pub(super) fn show(window: WindowId, page: OwnPage, url: &str) {
    match open_tab(window, page) {
        Some(tab) => activate_tab(tab, true),
        None => add_tab(window, tab_to_open(Some(url)), Insert::End, true),
    }
}

/// Адрес ввели на вкладке страницы браузера: сайт занимает её место. `false` — активна
/// другая вкладка.
pub(super) fn replace_active(window: WindowId, url: &str) -> bool {
    let active = state()
        .window(window)
        .and_then(|window| window.strip.active())
        .filter(|tab| OwnPage::of(&tab.url).is_some())
        .map(|tab| tab.id);
    active.is_some_and(|tab| replace(tab, url))
}

/// Открывает адрес на месте страницы браузера. Сама она на сайт не уходит (у её браузера
/// есть мост): появляется новая вкладка, а эта закрывается.
pub(super) fn replace(tab: TabId, url: &str) -> bool {
    let place = state()
        .window_of(tab)
        .and_then(|window| Some((window.id, window.strip.index_of(tab)?)));
    let Some((window, index)) = place else {
        return false;
    };
    add_tab(window, tab_to_open(Some(url)), Insert::At(index), true);
    close_tab(tab);
    true
}

/// Вкладки всех окон, в которых открыта страница.
pub(super) fn tabs(page: OwnPage) -> Vec<TabId> {
    let state = state();
    let tabs = state.windows.iter().flat_map(|window| window.strip.tabs());
    tabs.filter(|tab| OwnPage::of(&tab.url) == Some(page))
        .map(|tab| tab.id)
        .collect()
}

/// Передаёт событие (JSON) функции `receiver` страницы, если вкладка всё ещё её показывает.
pub(super) fn send(tab: TabId, page: OwnPage, receiver: &str, event: &str) {
    let browser = state()
        .window_of(tab)
        .and_then(|window| window.browser(tab));
    let Some(frame) = browser.and_then(|browser| browser.main_frame()) else {
        return;
    };
    if OwnPage::of(&CefString::from(&frame.url()).to_string()) != Some(page) {
        return;
    }
    // JSON — корректное выражение JS, строки в нём экранированы serde_json.
    let code = format!("window.{receiver} && window.{receiver}({event})");
    frame.execute_java_script(
        Some(&CefString::from(code.as_str())),
        Some(&CefString::from(page.origin())),
        0,
    );
}

/// Имя process message с командами страницы.
fn message_name(page: OwnPage) -> &'static str {
    match page {
        OwnPage::Settings => SETTINGS_MESSAGE,
        OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads => HISTORY_MESSAGE,
    }
}

wrap_client! {
    // Client вкладки `tab` со страницей браузера: в отличие от `SiteClient`, принимает
    // команды, но только этой страницы и только с её адреса.
    pub(super) struct PageClient {
        tab: u64,
        page: OwnPage,
    }

    impl Client {
        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(SiteFocusHandler::new(self.tab))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(downloads::Handler::new())
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(SiteDisplayHandler::new(self.tab))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(SiteLifeSpanHandler::new(self.tab))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(PageLoadHandler::new(self.tab, self.page, SiteLoadHandler::new(self.tab)))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(PageRequestHandler::new(self.page))
        }

        fn input_handler(&self) -> Option<InputHandler> {
            Some(KeyHandler::new())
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
                || CefString::from(&message.name()).to_string() != message_name(self.page)
            {
                return 0;
            }
            // Как у `UiClient`: отправитель — именно эта вкладка, её главный фрейм и эта
            // страница.
            let tab = TabId(self.tab);
            let expected = state().window_of(tab).and_then(|window| window.browser(tab));
            let url = CefString::from(&frame.url()).to_string();
            if !same(browser, expected.as_ref())
                || frame.is_main() == 0
                || OwnPage::of(&url) != Some(self.page)
            {
                eprintln!("[encrypt] ipc: rejected {} message", self.page.host());
                return 1;
            }
            let json = message
                .argument_list()
                .map(|args| CefString::from(&args.string(0)).to_string())
                .unwrap_or_default();
            match self.page {
                OwnPage::Settings => settings::message_received(tab, &json),
                OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads => history::message_received(tab, &json),
            }
            1
        }
    }
}

wrap_load_handler! {
    struct PageLoadHandler {
        tab: u64,
        page: OwnPage,
        // Состояние загрузки — как у вкладки сайта.
        site: LoadHandler,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            self.site.on_loading_state_change(browser, is_loading, can_go_back, can_go_forward);
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            if frame.is_some_and(|frame| frame.is_main() != 0) {
                let tab = TabId(self.tab);
                match self.page {
                    OwnPage::Settings => settings::push_values_to(tab),
                    OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads => history::page_loaded(tab),
                }
            }
        }
    }
}

/// Куда может перейти вкладка страницы браузера: только на саму эту страницу. Сайт в ней
/// получил бы браузер, чьи команды ядро принимает.
fn is_allowed(page: OwnPage, url: &str, main_frame: bool, is_redirect: bool) -> bool {
    OwnPage::of(url) == Some(page) && main_frame && !is_redirect
}

wrap_request_handler! {
    struct PageRequestHandler {
        page: OwnPage,
    }

    impl RequestHandler {
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            // Ссылки страница открывает командой.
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
            let allowed = is_allowed(self.page, &url, main_frame, is_redirect != 0);
            if !allowed {
                // Без адреса: он мог прийти из истории.
                eprintln!("[encrypt] {}: blocked navigation", self.page.host());
            }
            i32::from(!allowed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_pages_never_leave_their_address() {
        for (page, other) in [
            (OwnPage::Settings, OwnPage::History),
            (OwnPage::History, OwnPage::Settings),
            (OwnPage::Bookmarks, OwnPage::History),
            (OwnPage::Downloads, OwnPage::Bookmarks),
        ] {
            let own = format!("{}/?x", page.origin());
            assert!(is_allowed(page, &own, true, false));
            assert!(!is_allowed(page, &own, false, false));
            assert!(!is_allowed(page, &own, true, true));
            for url in [
                other.origin(),
                "https://example.com/",
                "about:blank",
                "data:text/html,x",
                "javascript:alert(1)",
                &format!("{}.evil/", page.origin()),
                &format!("{}x/", page.origin()),
                "encrypt://newtab/",
                "encrypt://ui/",
            ] {
                assert!(
                    !is_allowed(page, url, true, false),
                    "{page:?} allowed {url}"
                );
            }
        }
    }
}
