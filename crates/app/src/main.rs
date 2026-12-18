//! Точка входа Encrypt: главный процесс браузера.

use std::time::Instant;

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_adblock as _;
use encrypt_ai_providers as _;
use encrypt_ai_tools as _;
use encrypt_core as _;
use encrypt_import as _;
use encrypt_ipc as _;
use encrypt_mcp as _;
use encrypt_passwords as _;
use encrypt_search as _;
use encrypt_storage as _;

const DEFAULT_URL: &str = "https://example.com";

fn main() -> std::process::ExitCode {
    let started_at = Instant::now();

    // `--url=<адрес>` переопределяет стартовую страницу (удобно для проверок).
    let start_url = std::env::args()
        .find_map(|arg| arg.strip_prefix("--url=").map(str::to_owned))
        .unwrap_or_else(|| DEFAULT_URL.to_owned());

    let config = encrypt_engine::Config {
        app_name: "Encrypt".to_owned(),
        start_url,
        window_size: (1280, 800),
        cache_dir: encrypt_platform::profile_dir(),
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
