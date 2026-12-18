//! macOS: системное меню приложения.

use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::Sel, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

/// Ставит главное меню: «Encrypt» (скрыть, выйти), «Правка» (копировать, вставить …)
/// и «Окно» (свернуть, закрыть).
///
/// Без меню на macOS не работают Cmd+Q, Cmd+W и стандартные Cmd+C / Cmd+V в полях
/// ввода. Вызывать в главном потоке после создания `NSApplication`.
pub fn install_main_menu(app_name: &str) {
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
