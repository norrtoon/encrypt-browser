//! Окошко интерфейса поверх страницы (docs/suggestions.md): список подсказок и форма закладки.
//!
//! Служебная вьюшка кончается под полосой, поэтому интерфейс открывает второе окно
//! (`window.open`), а ядро ставит его вьюшку поверх вкладок. Содержимое рисует сам
//! интерфейс: у окон общий процесс и доступ друг к другу. Фокус нужен только форме закладки.

use super::*;

/// Радиус углов: `--radius-lg` в ui/src/theme/theme.css.
const RADIUS: f64 = 12.0;

/// Окошко окна браузера.
pub(super) struct Popup {
    overlay: OverlayController,
    view: BrowserView,
    rounded: bool,
}

/// Ставит вьюшку поверх вкладок окна, пока скрытой.
fn attach(id: WindowId, view: &BrowserView) {
    let Some((window, input)) = state()
        .window(id)
        .and_then(|w| Some((w.window.clone()?, w.popup_input)))
    else {
        return;
    };
    let overlay = window.add_overlay_view(
        Some(&mut View::from(view)),
        DockingMode::CUSTOM,
        i32::from(input),
    );
    let Some(overlay) = overlay else {
        return;
    };
    let popup = Popup {
        overlay,
        view: view.clone(),
        rounded: false,
    };
    // Интерфейс перезагрузился: прежнее окошко больше не нужно.
    let old = state()
        .window_mut(id)
        .and_then(|window| window.popup.replace(popup));
    if let Some(old) = old {
        old.overlay.destroy();
    }
}

/// Показывает окошко на месте `rect` (точки окна).
pub(super) fn show(id: WindowId, rect: Rect) {
    let shown = {
        let mut state = state();
        let Some(window) = state.window_mut(id) else {
            return;
        };
        // Полосы, под которой стоит окошко, сейчас нет.
        if window.content_fullscreen || window.in_transition {
            return;
        }
        let Some(popup) = &mut window.popup else {
            return;
        };
        let first = !std::mem::replace(&mut popup.rounded, true);
        (
            popup.overlay.clone(),
            popup.view.clone(),
            window.window.clone(),
            first,
        )
    };
    let (overlay, view, Some(window), first) = shown else {
        return;
    };
    let area = window.bounds();
    let Some(rect) = fit(&rect, area.width, area.height) else {
        return;
    };
    overlay.set_bounds(Some(&rect));
    if first && let Some(host) = view.browser().and_then(|browser| browser.host()) {
        // SAFETY: вьюшка браузера жива, пока жив он сам.
        unsafe { macos_window::round_corners(host.window_handle().cast(), RADIUS) };
    }
    if overlay.is_visible() == 0 {
        overlay.set_visible(1);
    }
}

/// Место окошка внутри окна `width`×`height`. `None` — места нет.
fn fit(rect: &Rect, width: i32, height: i32) -> Option<Rect> {
    let x = rect.x.clamp(0, width.max(0));
    let y = rect.y.clamp(0, height.max(0));
    let fitted = Rect {
        x,
        y,
        width: rect.width.min(width - x),
        height: rect.height.min(height - y),
    };
    (fitted.width > 0 && fitted.height > 0).then_some(fitted)
}

/// Фокус нужен только форме закладки.
pub(super) fn focus(id: WindowId) {
    let view = state()
        .window(id)
        .and_then(|w| w.popup.as_ref())
        .map(|p| p.view.clone());
    if let Some(view) = view {
        view.request_focus();
    }
}

/// Прячет окошко. `true` — оно было видно.
pub(super) fn hide(id: WindowId) -> bool {
    let overlay = state()
        .window(id)
        .and_then(|window| window.popup.as_ref())
        .map(|popup| popup.overlay.clone());
    let visible = overlay.filter(|overlay| overlay.is_visible() != 0);
    if let Some(overlay) = &visible {
        overlay.set_visible(0);
    }
    visible.is_some()
}

/// Окно изменилось (место, размер, режим, вкладка): окошко прячется, интерфейс об этом
/// узнаёт.
pub(super) fn dismiss(id: WindowId) {
    if hide(id) {
        send_to_ui(id, &Event::PopupHidden);
    }
}

/// Client для окна, которое открывает интерфейс. `None` — открыть нельзя: у окошка нет
/// своего адреса, его наполняет интерфейс.
pub(super) fn client_for(window: u64, url: &str) -> Option<Client> {
    matches!(url, "" | "about:blank").then(|| PopupClient::new(window))
}

wrap_client! {
    // Client окошка: команд от него ядро не принимает, их шлёт интерфейс.
    struct PopupClient {
        window: u64,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PopupLifeSpanHandler::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(PopupRequestHandler::new())
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(UiContextMenuHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct PopupLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser.cloned() {
                state().browsers.push(browser);
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            browser_closed(browser);
        }
    }
}

wrap_request_handler! {
    struct PopupRequestHandler;

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            // Окошко никуда не переходит.
            1
        }
    }
}

wrap_browser_view_delegate! {
    pub(super) struct PopupViewDelegate {
        window: u64,
    }

    impl ViewDelegate {
        fn on_theme_changed(&self, view: Option<&mut View>) {
            settings::paint(view);
        }
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            UI_RUNTIME_STYLE
        }
    }
}

/// Интерфейс окна открыл окошко.
pub(super) fn created(window: u64, view: Option<&mut BrowserView>) {
    if let Some(view) = view {
        attach(WindowId(window), view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_stays_inside_the_window() {
        let fitted = |x, y, width, height| {
            let rect = Rect {
                x,
                y,
                width,
                height,
            };
            fit(&rect, 800, 600).map(|rect| to_bounds(&rect))
        };
        assert_eq!(fitted(100, 80, 500, 298), Some((100, 80, 500, 298)));
        assert_eq!(fitted(-5, 400, 900, 298), Some((0, 400, 800, 200)));
        assert_eq!(fitted(100, 700, 500, 298), None);
        assert_eq!(fitted(100, 80, 0, 298), None);
        assert_eq!(
            fitted(i32::MIN, 0, i32::MAX, i32::MAX),
            Some((0, 0, 800, 600))
        );
    }

    #[test]
    fn interface_opens_only_an_empty_window() {
        for url in ["https://a.example/", "encrypt://ui/", "data:text/html,x"] {
            assert!(client_for(1, url).is_none(), "{url}");
        }
    }
}
