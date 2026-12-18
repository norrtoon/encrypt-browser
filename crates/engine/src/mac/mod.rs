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
use objc2::MainThreadMarker;

use crate::{Config, Error};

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
        .cache_dir
        .as_ref()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cache_path = if cache.is_empty() {
        String::new()
    } else {
        format!("{cache}/Default")
    };
    let settings = Settings {
        // Sandbox helper-процессов включён (фича `sandbox` cef-rs).
        no_sandbox: 0,
        root_cache_path: CefString::from(cache.as_str()),
        cache_path: CefString::from(cache_path.as_str()),
        ..Default::default()
    };

    let mut app = browser::new_app(&config);
    if initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    ) != 1
    {
        return Err(Error::Initialize);
    }

    encrypt_platform::macos::install_main_menu(
        &config.app_name,
        encrypt_platform::macos::FullscreenActions {
            is_fullscreen: Box::new(browser::is_main_window_fullscreen),
            toggle: Box::new(browser::toggle_main_window_fullscreen),
        },
    );

    run_message_loop();
    shutdown();
    drop(loader);
    Ok(())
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
