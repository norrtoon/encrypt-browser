//! Точка входа Encrypt.
//!
//! Заглушка: запуск CEF появится в задании 0.2.

// Связи между crates заданы заранее по SPEC §4; уберутся, когда появится реальный код.
use encrypt_adblock as _;
use encrypt_ai_providers as _;
use encrypt_ai_tools as _;
use encrypt_core as _;
use encrypt_engine as _;
use encrypt_import as _;
use encrypt_ipc as _;
use encrypt_mcp as _;
use encrypt_passwords as _;
use encrypt_platform as _;
use encrypt_search as _;
use encrypt_storage as _;

fn main() {
    println!("Encrypt {}", env!("CARGO_PKG_VERSION"));
}
