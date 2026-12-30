//! Renderer-процесс: мост `window.encryptIpc.send(json)` для страницы интерфейса,
//! `window.encryptSettings.send(json)` для настроек и `window.encryptHistory.send(json)` для
//! истории.
//!
//! Мост появляется только в главном фрейме страницы `encrypt://ui/…`, `encrypt://settings/…`
//! или `encrypt://history/…`, у каждой свой. Страницы сайтов и новой вкладки его не получают.
//! Даже если сайт как-то пошлёт такое же process message, главный процесс его отбросит: см.
//! `on_process_message_received` у `UiClient` и `PageClient`.

use cef::*;
use encrypt_core::OwnPage;
use encrypt_ipc::history::{HISTORY_BRIDGE, HISTORY_MESSAGE};
use encrypt_ipc::settings::{SETTINGS_BRIDGE, SETTINGS_MESSAGE};
use encrypt_ipc::{COMMAND_MESSAGE, JS_BRIDGE};

use super::scheme;
use crate::ui_url::{DEV_ORIGIN_SWITCH, is_ui_url};

/// `cef::App` helper-процессов.
pub fn new_helper_app() -> App {
    HelperApp::new()
}

fn dev_origin_from_command_line() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let command_line = command_line_get_global()?;
    let value =
        CefString::from(&command_line.switch_value(Some(&CefString::from(DEV_ORIGIN_SWITCH))))
            .to_string();
    (!value.is_empty()).then_some(value)
}

wrap_app! {
    struct HelperApp;

    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            scheme::register(registrar);
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(UiBridgeInstaller::new(dev_origin_from_command_line()))
        }
    }
}

/// `READONLY | DONTENUM | DONTDELETE`: страница не может подменить мост.
fn locked() -> V8Propertyattribute {
    V8Propertyattribute::from(sys::cef_v8_propertyattribute_t(1 | 2 | 4))
}

wrap_render_process_handler! {
    struct UiBridgeInstaller {
        dev_origin: Option<String>,
    }

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let (Some(frame), Some(context)) = (frame, context) else {
                return;
            };
            if frame.is_main() == 0 {
                return;
            }
            let url = CefString::from(&frame.url()).to_string();
            let (name, message) = if is_ui_url(&url, self.dev_origin.as_deref()) {
                (JS_BRIDGE, COMMAND_MESSAGE)
            } else {
                match OwnPage::of(&url) {
                    Some(OwnPage::Settings) => (SETTINGS_BRIDGE, SETTINGS_MESSAGE),
                    Some(OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads) => (HISTORY_BRIDGE, HISTORY_MESSAGE),
                    None => return,
                }
            };
            let Some(global) = context.global() else {
                return;
            };
            let mut handler = SendHandler::new(message);
            let (Some(mut send), Some(mut bridge)) = (
                v8_value_create_function(Some(&CefString::from("send")), Some(&mut handler)),
                v8_value_create_object(None, None),
            ) else {
                return;
            };
            bridge.set_value_bykey(Some(&CefString::from("send")), Some(&mut send), locked());
            global.set_value_bykey(Some(&CefString::from(name)), Some(&mut bridge), locked());
        }
    }
}

wrap_v8_handler! {
    struct SendHandler {
        message: &'static str,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            exception: Option<&mut CefString>,
        ) -> i32 {
            let json = arguments
                .and_then(|args| args.first())
                .and_then(Option::as_ref)
                .filter(|value| value.is_string() != 0)
                .map(|value| CefString::from(&value.string_value()).to_string());
            let Some(json) = json else {
                if let Some(exception) = exception {
                    *exception = CefString::from("send(json: string)");
                }
                return 1;
            };
            let frame = v8_context_get_current_context().and_then(|context| context.frame());
            let message = process_message_create(Some(&CefString::from(self.message)));
            if let (Some(frame), Some(mut message)) = (frame, message) {
                if let Some(args) = message.argument_list() {
                    args.set_string(0, Some(&CefString::from(json.as_str())));
                }
                frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            }
            1
        }
    }
}
