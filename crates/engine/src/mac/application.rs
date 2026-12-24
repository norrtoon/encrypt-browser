//! `NSApplication` с протоколами, которых CEF требует на macOS.
//!
//! Живёт в engine, а не в platform: реализует протоколы из cef-rs (SPEC §4, правило 1).
//! Порт `SimpleApplication` из примера cefsimple в cef-rs.

use std::cell::Cell;

use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, define_class, extern_methods, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObjectProtocol},
};
use objc2_app_kit::{NSApp, NSApplication, NSEvent};

use super::browser;

#[derive(Debug, Default)]
pub struct EncryptApplicationIvars {
    handling_send_event: Cell<Bool>,
}

define_class!(
    #[unsafe(super(NSApplication))]
    #[ivars = EncryptApplicationIvars]
    pub struct EncryptApplication;

    impl EncryptApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            let was_sending_event = self.is_handling_send_event();
            if !was_sending_event {
                self.set_handling_send_event(true);
            }
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            if !was_sending_event {
                self.set_handling_send_event(false);
            }
        }

        /// Стандартный `terminate:` вызывает `exit()` и не выходит из цикла событий,
        /// а Chromium должен завершиться по порядку. Поэтому Cmd+Q, «Выйти» в Dock и
        /// выход системы сначала закрывают все браузеры; после закрытия последнего
        /// цикл событий останавливается и `run` вызывает `cef::shutdown`.
        #[unsafe(method(terminate:))]
        unsafe fn terminate(&self, _sender: Option<&AnyObject>) {
            browser::close_all_browsers();
        }

        /// Chromium зовёт этот метод у приложения, когда сайт спросил «Покинуть
        /// страницу?», а пользователь остался. Без него приложение падало.
        #[unsafe(method(cancelTerminate:))]
        unsafe fn cancel_terminate(&self, _sender: Option<&AnyObject>) {
            browser::closing_cancelled();
        }
    }

    unsafe impl CrAppControlProtocol for EncryptApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        unsafe fn _set_handling_send_event(&self, handling_send_event: Bool) {
            self.ivars().handling_send_event.set(handling_send_event);
        }
    }

    unsafe impl CrAppProtocol for EncryptApplication {
        #[unsafe(method(isHandlingSendEvent))]
        unsafe fn _is_handling_send_event(&self) -> Bool {
            self.ivars().handling_send_event.get()
        }
    }

    unsafe impl CefAppProtocol for EncryptApplication {}
);

impl EncryptApplication {
    extern_methods! {
        #[unsafe(method(sharedApplication))]
        fn shared_application() -> Retained<Self>;

        #[unsafe(method(setHandlingSendEvent:))]
        fn set_handling_send_event(&self, handling_send_event: bool);

        #[unsafe(method(isHandlingSendEvent))]
        fn is_handling_send_event(&self) -> bool;
    }
}

/// Делает `EncryptApplication` общим `NSApplication`. Вызывать до любого обращения к
/// `NSApp`, иначе AppKit создаст обычный `NSApplication`.
pub fn install(mtm: MainThreadMarker) {
    let _ = EncryptApplication::shared_application();
    assert!(
        NSApp(mtm).isKindOfClass(EncryptApplication::class()),
        "NSApp was created before EncryptApplication"
    );
}
