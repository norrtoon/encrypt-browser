//! Helper-процесс CEF (Renderer, GPU, Plugin, Alerts). На macOS CEF требует отдельные
//! bundle `Encrypt Helper (…).app` внутри `Encrypt.app` (SPEC §2).

fn main() {
    std::process::exit(encrypt_engine::run_subprocess());
}
