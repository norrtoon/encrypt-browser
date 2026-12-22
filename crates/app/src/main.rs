//! Точка входа Encrypt: главный процесс браузера.

use std::time::Instant;

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_adblock as _;
use encrypt_ai_providers as _;
use encrypt_ai_tools as _;
use encrypt_import as _;
use encrypt_ipc as _;
use encrypt_mcp as _;
use encrypt_passwords as _;
use encrypt_search as _;

fn main() -> std::process::ExitCode {
    let started_at = Instant::now();

    // Стартовая страница — новая вкладка; `--url=<адрес>` её переопределяет (удобно для
    // проверок).
    let start_url = std::env::args()
        .find_map(|arg| arg.strip_prefix("--url=").map(str::to_owned))
        .unwrap_or_else(|| encrypt_core::NEW_TAB_URL.to_owned());

    // `--ui-dev-url=http://localhost:5173` — интерфейс с dev-сервера Vite (HMR).
    // Работает только в debug-сборке (`scripts/build-app.sh --debug`).
    let ui_dev_url = std::env::args()
        .find_map(|arg| arg.strip_prefix("--ui-dev-url=").map(str::to_owned))
        .filter(|_| cfg!(debug_assertions));

    // `--profile-dir=<папка>` — отдельный профиль (проверки, несколько копий рядом).
    let profile_dir = std::env::args()
        .find_map(|arg| {
            arg.strip_prefix("--profile-dir=")
                .map(std::path::PathBuf::from)
        })
        .or_else(encrypt_platform::profile_dir);

    let config = encrypt_engine::Config {
        app_name: "Encrypt".to_owned(),
        start_url,
        window_size: (1280, 800),
        settings: encrypt_storage::settings::Settings::open(profile_dir.as_deref()),
        cache_dir: profile_dir,
        ui_dev_url,
        started_at,
    };

    match encrypt_engine::run(config) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("encrypt: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}
