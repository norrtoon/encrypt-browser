//! macOS: системное меню приложения.

use std::cell::RefCell;

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSMenu, NSMenuDelegate,
    NSMenuItem, NSMenuItemValidation,
};
use objc2_foundation::{NSLocale, NSString};

/// Действия меню над активным окном и его вкладками. Окно и вкладки принадлежат движку
/// (crate engine), поэтому меню только вызывает эти функции. Все вызываются в главном
/// потоке.
pub struct MenuActions {
    /// Окно сейчас в полноэкранном режиме.
    pub is_fullscreen: Box<dyn Fn() -> bool>,
    /// Войти в полноэкранный режим или выйти из него.
    pub toggle_fullscreen: Box<dyn Fn()>,
    /// Новая вкладка (Cmd+T).
    pub new_tab: Box<dyn Fn()>,
    /// Новое окно (Cmd+N).
    pub new_window: Box<dyn Fn()>,
    /// Открыть последнюю закрытую вкладку или окно (Cmd+Shift+T).
    pub reopen_closed: Box<dyn Fn()>,
    /// Есть что открывать заново.
    pub can_reopen_closed: Box<dyn Fn() -> bool>,
    /// Фокус в адресную строку (Cmd+L).
    pub focus_address_bar: Box<dyn Fn()>,
    /// Открыть настройки (Cmd+,).
    pub open_settings: Box<dyn Fn()>,
    /// Открыть историю (Cmd+Y).
    pub open_history: Box<dyn Fn()>,
    pub open_downloads: Box<dyn Fn()>,
    pub open_bookmarks: Box<dyn Fn()>,
    pub star: Box<dyn Fn()>,
    /// Названия поисковиков для подменю «Поисковик». Читаются при каждом открытии меню.
    pub search_engines: Box<dyn Fn() -> Vec<String>>,
    /// Номер выбранного поисковика в `search_engines`.
    pub selected_search_engine: Box<dyn Fn() -> Option<usize>>,
    /// Выбрать поисковик по номеру.
    pub select_search_engine: Box<dyn Fn(usize)>,
    /// Закрыть активную вкладку (Cmd+W).
    pub close_tab: Box<dyn Fn()>,
    /// Соседняя вкладка по кругу: 1 — следующая (Ctrl+Tab), −1 — предыдущая.
    pub select_neighbor_tab: Box<dyn Fn(isize)>,
}

impl std::fmt::Debug for MenuActions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuActions").finish_non_exhaustive()
    }
}

const ENTER_FULLSCREEN: &str = "Войти в полноэкранный режим";
const EXIT_FULLSCREEN: &str = "Выйти из полноэкранного режима";

/// `NSLocale.preferredLanguages`: языки из «Системные настройки → Основные → Язык и
/// регион» по порядку.
pub fn preferred_languages() -> Vec<String> {
    NSLocale::preferredLanguages()
        .iter()
        .map(|tag| tag.to_string())
        .collect()
}

/// Система в тёмном режиме (его же видят сайты в `prefers-color-scheme`). Вызывать в
/// главном потоке.
pub fn is_dark_mode() -> bool {
    MainThreadMarker::new().is_some_and(|mtm| {
        NSApplication::sharedApplication(mtm)
            .effectiveAppearance()
            .name()
            .to_string()
            .contains("Dark")
    })
}

/// Задаёт вид приложения: тёмный, светлый или как в системе (`None`). Его берут меню и
/// диалоги, а Chromium передаёт сайтам. Вызывать в главном потоке.
pub fn set_dark_mode(dark: Option<bool>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // SAFETY: константы AppKit живут всё время работы приложения.
    let appearance = dark.and_then(|dark| unsafe {
        NSAppearance::appearanceNamed(if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        })
    });
    NSApplication::sharedApplication(mtm).setAppearance(appearance.as_deref());
}

/// Ставит главное меню: «Encrypt» (настройки, история, поисковик, скрыть, выйти), «Файл» (вкладки и окна),
/// «Правка» (копировать, вставить …), «Вид» (полноэкранный режим) и «Окно» (свернуть,
/// переключение вкладок).
///
/// Без меню на macOS не работают Cmd+Q, Cmd+W и стандартные Cmd+C / Cmd+V в полях
/// ввода. Сочетания вкладок (Cmd+T, Cmd+W, Ctrl+Tab) тоже живут здесь: так они работают,
/// где бы ни был фокус (адресная строка или страница). Cmd+1…9 обрабатывает движок. Вызывать в главном
/// потоке после создания `NSApplication`.
pub fn install_main_menu(app_name: &str, actions: MenuActions) {
    let mtm = MainThreadMarker::new().expect("install_main_menu must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);

    let main_menu = NSMenu::new(mtm);

    // Пункты вкладок, поисковика и «Вид» вызывают движок через свою цель (MenuTarget).
    let target = MenuTarget::new(mtm, actions);
    let targeted = |item: &NSMenuItem| {
        // SAFETY: цель живёт до конца процесса (MENU_TARGET), меню держит её слабо.
        unsafe { item.setTarget(Some(&target)) };
    };

    let app_menu = submenu(mtm, &main_menu, app_name);
    targeted(&add(
        mtm,
        &app_menu,
        "Настройки…",
        Some(sel!(openEncryptSettings:)),
        ",",
    ));
    targeted(&add(
        mtm,
        &app_menu,
        "История",
        Some(sel!(openEncryptHistory:)),
        "y",
    ));
    let downloads = add(
        mtm,
        &app_menu,
        "Загрузки",
        Some(sel!(openEncryptDownloads:)),
        "j",
    );
    downloads
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    targeted(&downloads);
    let bookmarks = add(
        mtm,
        &app_menu,
        "Закладки",
        Some(sel!(openEncryptBookmarks:)),
        "o",
    );
    bookmarks
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    targeted(&bookmarks);
    targeted(&add(
        mtm,
        &app_menu,
        "Добавить или изменить закладку…",
        Some(sel!(starEncryptPage:)),
        "d",
    ));
    // Список поисковиков меняется в настройках: подменю собирает `menuNeedsUpdate:`.
    let engines = submenu(mtm, &app_menu, "Поисковик");
    engines.setDelegate(Some(ProtocolObject::from_ref(&*target)));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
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

    let file = submenu(mtm, &main_menu, "Файл");
    targeted(&add(
        mtm,
        &file,
        "Новая вкладка",
        Some(sel!(newEncryptTab:)),
        "t",
    ));
    targeted(&add(
        mtm,
        &file,
        "Новое окно",
        Some(sel!(newEncryptWindow:)),
        "n",
    ));
    let reopen = add(
        mtm,
        &file,
        "Открыть закрытую вкладку",
        Some(sel!(reopenEncryptClosed:)),
        "t",
    );
    reopen
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    targeted(&reopen);
    targeted(&add(
        mtm,
        &file,
        "Перейти к адресной строке",
        Some(sel!(focusEncryptAddressBar:)),
        "l",
    ));
    file.addItem(&NSMenuItem::separatorItem(mtm));
    targeted(&add(
        mtm,
        &file,
        "Закрыть вкладку",
        Some(sel!(closeEncryptTab:)),
        "w",
    ));
    let close_window = add(mtm, &file, "Закрыть окно", Some(sel!(performClose:)), "w");
    close_window
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);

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
    targeted(&item);

    let window = submenu(mtm, &main_menu, "Окно");
    add(
        mtm,
        &window,
        "Свернуть",
        Some(sel!(performMiniaturize:)),
        "m",
    );
    window.addItem(&NSMenuItem::separatorItem(mtm));
    let next = add(
        mtm,
        &window,
        "Следующая вкладка",
        Some(sel!(selectNextEncryptTab:)),
        "\t",
    );
    next.setKeyEquivalentModifierMask(NSEventModifierFlags::Control);
    targeted(&next);
    let previous = add(
        mtm,
        &window,
        "Предыдущая вкладка",
        Some(sel!(selectPreviousEncryptTab:)),
        "\t",
    );
    previous
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Shift);
    targeted(&previous);
    window.addItem(&NSMenuItem::separatorItem(mtm));
    MENU_TARGET.with(|cell| *cell.borrow_mut() = Some(target));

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
    #[ivars = MenuActions]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(toggleEncryptFullScreen:))]
        fn toggle_fullscreen(&self, _sender: Option<&AnyObject>) {
            (self.ivars().toggle_fullscreen)();
        }

        #[unsafe(method(newEncryptTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            (self.ivars().new_tab)();
        }

        #[unsafe(method(newEncryptWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            (self.ivars().new_window)();
        }

        #[unsafe(method(reopenEncryptClosed:))]
        fn reopen_closed(&self, _sender: Option<&AnyObject>) {
            (self.ivars().reopen_closed)();
        }

        #[unsafe(method(focusEncryptAddressBar:))]
        fn focus_address_bar(&self, _sender: Option<&AnyObject>) {
            (self.ivars().focus_address_bar)();
        }

        #[unsafe(method(openEncryptSettings:))]
        fn open_settings(&self, _sender: Option<&AnyObject>) {
            (self.ivars().open_settings)();
        }

        #[unsafe(method(openEncryptDownloads:))]
        fn open_downloads(&self, _sender: Option<&AnyObject>) {
            (self.ivars().open_downloads)();
        }

        #[unsafe(method(openEncryptBookmarks:))]
        fn open_bookmarks(&self, _sender: Option<&AnyObject>) { (self.ivars().open_bookmarks)(); }

        #[unsafe(method(starEncryptPage:))]
        fn star(&self, _sender: Option<&AnyObject>) { (self.ivars().star)(); }

        #[unsafe(method(openEncryptHistory:))]
        fn open_history(&self, _sender: Option<&AnyObject>) {
            (self.ivars().open_history)();
        }

        #[unsafe(method(selectEncryptSearchEngine:))]
        fn select_search_engine(&self, sender: Option<&NSMenuItem>) {
            if let Some(index) = sender.and_then(|item| usize::try_from(item.tag()).ok()) {
                (self.ivars().select_search_engine)(index);
            }
        }

        #[unsafe(method(closeEncryptTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            (self.ivars().close_tab)();
        }

        #[unsafe(method(selectNextEncryptTab:))]
        fn select_next_tab(&self, _sender: Option<&AnyObject>) {
            (self.ivars().select_neighbor_tab)(1);
        }

        #[unsafe(method(selectPreviousEncryptTab:))]
        fn select_previous_tab(&self, _sender: Option<&AnyObject>) {
            (self.ivars().select_neighbor_tab)(-1);
        }
    }

    unsafe impl NSObjectProtocol for MenuTarget {}

    unsafe impl NSMenuDelegate for MenuTarget {
        // Подменю «Поисковик» перед показом.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            let selected = (self.ivars().selected_search_engine)();
            menu.removeAllItems();
            for (index, name) in (self.ivars().search_engines)().iter().enumerate() {
                let action = Some(sel!(selectEncryptSearchEngine:));
                let item = add(self.mtm(), menu, name, action, "");
                item.setTag(index as isize);
                item.setState(if selected == Some(index) {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                // SAFETY: цель живёт до конца процесса (MENU_TARGET).
                unsafe { item.setTarget(Some(self)) };
            }
        }
    }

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
            } else if item.action() == Some(sel!(reopenEncryptClosed:)) {
                return (self.ivars().can_reopen_closed)().into();
            }
            true
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker, actions: MenuActions) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(actions);
        // SAFETY: `init` у NSObject без аргументов.
        unsafe { msg_send![super(this), init] }
    }
}

fn submenu(mtm: MainThreadMarker, parent: &NSMenu, title: &str) -> Retained<NSMenu> {
    let title = NSString::from_str(title);
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
    let item = NSMenuItem::new(mtm);
    item.setTitle(&title);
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

/// Адрес каталога задаёт приложение. Страница библиотеки не передаёт путь.
pub fn open_downloads_folder(on_error: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let opened = std::env::home_dir()
            .map(|home| home.join("Downloads"))
            .filter(|folder| folder.is_dir())
            .and_then(|folder| {
                std::process::Command::new("/usr/bin/open")
                    .arg(folder)
                    .status()
                    .ok()
            })
            .is_some_and(|status| status.success());
        if !opened {
            on_error();
        }
    });
}
