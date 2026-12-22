//! Обёртка над cef-rs: запуск CEF, окно, браузер, завершение.
//!
//! Единственный crate, который знает про CEF (SPEC §4, правило 1). Остальной код
//! работает с [`Config`], [`run`] и [`run_subprocess`].

use std::fmt;
use std::path::PathBuf;
use std::time::Instant;

use encrypt_search::SearchEngine;
use encrypt_storage::settings::Settings;

// На других ОС движок пока заглушка и эти crates не нужны.
#[cfg(not(target_os = "macos"))]
use encrypt_core as _;
#[cfg(not(target_os = "macos"))]
use encrypt_ipc as _;

#[cfg(target_os = "macos")]
mod mac;
pub mod ui_url;

/// Параметры запуска браузера.
#[derive(Debug)]
pub struct Config {
    /// Имя приложения: заголовок меню, имя по умолчанию для окна.
    pub app_name: String,
    /// Адрес, который открывается в первом окне.
    pub start_url: String,
    /// Размер окна в точках.
    pub window_size: (i32, i32),
    /// Папка для кэша и данных CEF. `None` — CEF выберет сам (не рекомендуется).
    pub cache_dir: Option<PathBuf>,
    /// Адрес dev-сервера Vite для интерфейса (`npm run dev`), только для разработки.
    /// Учитывается лишь в debug-сборках; `None` — интерфейс из ресурсов `.app`.
    pub ui_dev_url: Option<String>,
    /// Настройки профиля: выбранный поисковик.
    pub settings: Settings,
    /// Момент запуска процесса: от него считается время до окна и до загрузки страницы.
    pub started_at: Instant,
}

/// Ошибка запуска движка.
#[derive(Debug)]
pub enum Error {
    /// Не удалось загрузить `Chromium Embedded Framework.framework`.
    LoadFramework,
    /// Не удалось разобрать аргументы командной строки.
    CommandLine,
    /// `cef_initialize` вернул ошибку.
    Initialize,
    /// На этой ОС движок пока не реализован.
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::LoadFramework => "cannot load Chromium Embedded Framework",
            Error::CommandLine => "cannot parse command line arguments",
            Error::Initialize => "CEF initialization failed",
            Error::Unsupported => "engine is not implemented for this OS yet",
        })
    }
}

impl std::error::Error for Error {}

/// Запускает главный процесс браузера: инициализирует CEF, открывает окно с
/// `config.start_url` и крутит цикл событий, пока не закроются все окна.
///
/// Вызывать из `main` главного процесса, в главном потоке, до любых обращений к AppKit.
pub fn run(config: Config) -> Result<(), Error> {
    #[cfg(target_os = "macos")]
    {
        mac::run(config)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = config;
        Err(Error::Unsupported)
    }
}

/// Выбирает поисковик для адресной строки и новых вкладок и сохраняет выбор. Встроенные
/// выбираются и в системном меню; для своего поисковика экран настроек появится позже.
/// Вызывать в главном потоке при запущенном движке.
pub fn set_search_engine(engine: SearchEngine) {
    #[cfg(target_os = "macos")]
    mac::set_search_engine(engine);
    #[cfg(not(target_os = "macos"))]
    let _ = engine;
}

/// Точка входа helper-процессов CEF (Renderer, GPU, Plugin, Alerts).
///
/// Возвращает код выхода процесса.
pub fn run_subprocess() -> i32 {
    #[cfg(target_os = "macos")]
    {
        mac::run_subprocess()
    }
    #[cfg(not(target_os = "macos"))]
    {
        1
    }
}
