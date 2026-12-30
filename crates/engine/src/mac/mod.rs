//! Реализация движка для macOS на cef-rs 158.1.1 (CEF 158.0.7).
//!
//! Порядок запуска повторяет пример cefsimple из cef-rs:
//! загрузить фреймворк → api_hash → NSApplication с протоколами CEF →
//! execute_process → initialize → цикл событий → shutdown.

mod application;
mod browser;
mod renderer;
mod scheme;

use cef::{args::Args, library_loader::LibraryLoader, *};
use encrypt_core::OwnPage;
use objc2::MainThreadMarker;

use crate::{Config, Error};

/// Код `cef_get_exit_code`, когда запуск передан уже работающей копии.
const PROCESS_NOTIFIED: i32 =
    sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED as i32;

pub fn run(config: Config) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().expect("engine::run must be called on the main thread");

    let exe = std::env::current_exe().map_err(|_| Error::LoadFramework)?;
    let loader = LibraryLoader::new(&exe, false);
    if !loader.load() {
        return Err(Error::LoadFramework);
    }
    // Сообщаем CEF версию API, с которой собраны привязки.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    application::install(mtm);

    let args = Args::new();
    if args.as_cmd_line().is_none() {
        return Err(Error::CommandLine);
    }

    // Главный процесс: execute_process должен вернуть -1. Helper-процессы запускаются
    // отдельными бинарниками (run_subprocess), но на всякий случай обрабатываем и здесь.
    let code = execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());
    if code >= 0 {
        std::process::exit(code);
    }

    let cache = config
        .profile_dir
        .as_ref()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cache_path = if cache.is_empty() {
        String::new()
    } else {
        format!("{cache}/Default")
    };
    // Язык интерфейса Chromium и Accept-Language — из предпочитаемых языков системы
    // (SPEC §3, «Язык»).
    let languages = encrypt_platform::preferred_languages();
    let locale = encrypt_core::locale::ui_locale(&languages, &available_locales(&exe));
    let accept_languages = encrypt_core::locale::accept_languages(&languages);
    if std::env::var_os("ENCRYPT_DEBUG_LOCALE").is_some() {
        eprintln!(
            "[encrypt] locale: system {languages:?} → ui {locale}, accept-language {accept_languages}"
        );
    }
    let settings = Settings {
        // Sandbox helper-процессов включён (фича `sandbox` cef-rs).
        no_sandbox: 0,
        root_cache_path: CefString::from(cache.as_str()),
        cache_path: CefString::from(cache_path.as_str()),
        locale: CefString::from(locale.as_str()),
        accept_language_list: CefString::from(accept_languages.as_str()),
        ..Default::default()
    };

    let app_name = config.app_name.clone();
    let mut app = browser::new_app(config);
    if initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    ) != 1
    {
        // Encrypt с этим профилем уже работает: CEF передал ему аргументы запуска
        // (`on_already_running_app_relaunch`), эта копия больше не нужна.
        if get_exit_code() == PROCESS_NOTIFIED {
            return Ok(());
        }
        return Err(Error::Initialize);
    }

    encrypt_platform::macos::install_main_menu(
        &app_name,
        encrypt_platform::macos::MenuActions {
            is_fullscreen: Box::new(browser::is_active_window_fullscreen),
            toggle_fullscreen: Box::new(browser::toggle_active_window_fullscreen),
            new_tab: Box::new(browser::new_tab),
            new_window: Box::new(browser::new_window),
            reopen_closed: Box::new(browser::reopen_closed),
            can_reopen_closed: Box::new(browser::can_reopen_closed),
            focus_address_bar: Box::new(browser::focus_location),
            open_settings: Box::new(|| browser::open_page(OwnPage::Settings)),
            open_downloads: Box::new(|| browser::open_page(OwnPage::Downloads)),
            open_bookmarks: Box::new(|| browser::open_page(OwnPage::Bookmarks)),
            star: Box::new(browser::star_active),
            open_history: Box::new(|| browser::open_page(OwnPage::History)),
            search_engines: Box::new(browser::search_engine_names),
            selected_search_engine: Box::new(browser::selected_search_engine),
            select_search_engine: Box::new(browser::select_search_engine),
            close_tab: Box::new(browser::close_active_tab),
            select_neighbor_tab: Box::new(browser::select_neighbor_tab),
        },
    );

    run_message_loop();
    // До `shutdown`: он освобождает профиль, и его может сразу занять новый запуск.
    browser::close_storage();
    shutdown();
    drop(loader);
    Ok(())
}

/// Переводы, которые есть в CEF: папки `<locale>.lproj` с `locale.pak` в ресурсах
/// фреймворка. Имена приводятся к виду Chromium: `en` → `en-US`, `en_GB` → `en-GB`.
fn available_locales(exe: &std::path::Path) -> Vec<String> {
    let Some(resources) = exe
        .parent()
        .and_then(|macos| macos.parent())
        .map(|contents| {
            contents.join("Frameworks/Chromium Embedded Framework.framework/Resources")
        })
    else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(resources) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("locale.pak").is_file())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            lproj_locale(&name)
        })
        .collect()
}

/// `ru.lproj` → `ru`, `en.lproj` → `en-US`, `pt_BR.lproj` → `pt-BR`; грамматические
/// варианты (`ru_FEMININE.lproj`) пропускаются.
fn lproj_locale(name: &str) -> Option<String> {
    let base = name.strip_suffix(".lproj")?;
    if base.contains("FEMININE") || base.contains("MASCULINE") || base.contains("NEUTER") {
        return None;
    }
    Some(if base == "en" {
        "en-US".to_owned()
    } else {
        base.replace('_', "-")
    })
}

pub fn run_subprocess() -> i32 {
    let args = Args::new();

    // Sandbox нужно включить до загрузки фреймворка.
    let mut sandbox = sandbox::Sandbox::new();
    sandbox.initialize(args.as_main_args());

    let Ok(exe) = std::env::current_exe() else {
        return 1;
    };
    let loader = LibraryLoader::new(&exe, true);
    if !loader.load() {
        return 1;
    }
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    // App helper-процесса: регистрирует схему encrypt:// и ставит мост IPC в renderer.
    let mut app = renderer::new_helper_app();
    let code = execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    drop(loader);
    drop(sandbox);
    code
}

#[cfg(test)]
mod tests {
    use super::lproj_locale;

    #[test]
    fn maps_lproj_names_to_chromium_locales() {
        assert_eq!(lproj_locale("ru.lproj").as_deref(), Some("ru"));
        assert_eq!(lproj_locale("en.lproj").as_deref(), Some("en-US"));
        assert_eq!(lproj_locale("en_GB.lproj").as_deref(), Some("en-GB"));
        assert_eq!(lproj_locale("es_419.lproj").as_deref(), Some("es-419"));
        assert_eq!(lproj_locale("ru_FEMININE.lproj"), None);
        assert_eq!(lproj_locale("Info.plist"), None);
    }
}
