//! macOS: системное меню приложения.

use std::cell::RefCell;

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSMenuItemValidation,
};
use objc2_foundation::NSString;

/// Полноэкранный режим главного окна. Окно принадлежит движку (crate engine), поэтому
/// меню только вызывает эти функции. Обе вызываются в главном потоке.
pub struct FullscreenActions {
    /// Окно сейчас в полноэкранном режиме.
    pub is_fullscreen: Box<dyn Fn() -> bool>,
    /// Войти в полноэкранный режим или выйти из него.
    pub toggle: Box<dyn Fn()>,
}

impl std::fmt::Debug for FullscreenActions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FullscreenActions").finish_non_exhaustive()
    }
}

const ENTER_FULLSCREEN: &str = "Войти в полноэкранный режим";
const EXIT_FULLSCREEN: &str = "Выйти из полноэкранного режима";

/// Ставит главное меню: «Encrypt» (скрыть, выйти), «Правка» (копировать, вставить …),
/// «Вид» (полноэкранный режим) и «Окно» (свернуть, закрыть).
///
/// Без меню на macOS не работают Cmd+Q, Cmd+W и стандартные Cmd+C / Cmd+V в полях
/// ввода. Вызывать в главном потоке после создания `NSApplication`.
pub fn install_main_menu(app_name: &str, fullscreen: FullscreenActions) {
    let mtm = MainThreadMarker::new().expect("install_main_menu must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);

    let main_menu = NSMenu::new(mtm);

    let app_menu = submenu(mtm, &main_menu, app_name);
    add(
        mtm,
        &app_menu,
        &format!("Скрыть {app_name}"),
        Some(sel!(hide:)),
        "h",
    );
    let others = add(
        mtm,
        &app_menu,
        "Скрыть остальные",
        Some(sel!(hideOtherApplications:)),
        "h",
    );
    others
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    add(
        mtm,
        &app_menu,
        "Показать все",
        Some(sel!(unhideAllApplications:)),
        "",
    );
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    // terminate: в CEF-приложении перехватывает NSApplication из crate engine
    // и закрывает браузеры по порядку.
    add(
        mtm,
        &app_menu,
        &format!("Выйти из {app_name}"),
        Some(sel!(terminate:)),
        "q",
    );

    let edit = submenu(mtm, &main_menu, "Правка");
    add(mtm, &edit, "Отменить", Some(sel!(undo:)), "z");
    let redo = add(mtm, &edit, "Повторить", Some(sel!(redo:)), "z");
    redo.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    edit.addItem(&NSMenuItem::separatorItem(mtm));
    add(mtm, &edit, "Вырезать", Some(sel!(cut:)), "x");
    add(mtm, &edit, "Скопировать", Some(sel!(copy:)), "c");
    add(mtm, &edit, "Вставить", Some(sel!(paste:)), "v");
    add(mtm, &edit, "Выбрать все", Some(sel!(selectAll:)), "a");

    // «Вид». Пункт полноэкранного режима вызывает движок через свою цель, а не
    // стандартный `toggleFullScreen:`: тот ушёл бы в key window, а это может быть
    // дочернее окно полосы интерфейса. Текст пункта меняется в `validateMenuItem:`.
    let view = submenu(mtm, &main_menu, "Вид");
    let target = MenuTarget::new(mtm, fullscreen);
    let item = add(
        mtm,
        &view,
        ENTER_FULLSCREEN,
        Some(sel!(toggleEncryptFullScreen:)),
        "f",
    );
    item.setKeyEquivalentModifierMask(
        NSEventModifierFlags::Command | NSEventModifierFlags::Control,
    );
    // SAFETY: цель живёт до конца процесса (MENU_TARGET), меню держит её слабо.
    unsafe { item.setTarget(Some(&target)) };
    MENU_TARGET.with(|cell| *cell.borrow_mut() = Some(target));

    let window = submenu(mtm, &main_menu, "Окно");
    add(
        mtm,
        &window,
        "Свернуть",
        Some(sel!(performMiniaturize:)),
        "m",
    );
    add(mtm, &window, "Закрыть", Some(sel!(performClose:)), "w");

    app.setMainMenu(Some(&main_menu));
    app.setWindowsMenu(Some(&window));
}

thread_local! {
    /// Цель пунктов меню: `NSMenuItem` держит её слабой ссылкой.
    static MENU_TARGET: RefCell<Option<Retained<MenuTarget>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = FullscreenActions]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(toggleEncryptFullScreen:))]
        fn toggle_fullscreen(&self, _sender: Option<&AnyObject>) {
            (self.ivars().toggle)();
        }
    }

    unsafe impl NSObjectProtocol for MenuTarget {}

    unsafe impl NSMenuItemValidation for MenuTarget {
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            if item.action() == Some(sel!(toggleEncryptFullScreen:)) {
                let title = if (self.ivars().is_fullscreen)() {
                    EXIT_FULLSCREEN
                } else {
                    ENTER_FULLSCREEN
                };
                item.setTitle(&NSString::from_str(title));
            }
            true
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker, actions: FullscreenActions) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(actions);
        // SAFETY: `init` у NSObject без аргументов.
        unsafe { msg_send![super(this), init] }
    }
}

fn submenu(mtm: MainThreadMarker, parent: &NSMenu, title: &str) -> Retained<NSMenu> {
    let title = NSString::from_str(title);
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&menu));
    parent.addItem(&item);
    menu
}

fn add(
    mtm: MainThreadMarker,
    menu: &NSMenu,
    title: &str,
    action: Option<Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    // SAFETY: действия — стандартные селекторы AppKit, цель ищется по responder chain.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    menu.addItem(&item);
    item
}
