//! Схема `encrypt://ui/…`: отдаёт собранный интерфейс (`ui/dist`) из
//! `Encrypt.app/Contents/Resources/ui`. Почему своя схема, а не `file://`, — в `docs/ipc.md`.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use cef::*;
use encrypt_ipc::{UI_HOST, UI_ORIGIN, UI_SCHEME};

/// Политика безопасности страниц интерфейса: только свои ресурсы, без сети и фреймов.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data:; font-src 'self'; connect-src 'none'; object-src 'none'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Регистрирует схему. Вызывается из `App::on_register_custom_schemes` во всех процессах.
///
/// - STANDARD + SECURE: обычный origin `encrypt://ui`, правила как у https;
/// - CORS_ENABLED: модульные скрипты Vite (`<script type="module" crossorigin>`);
/// - DISPLAY_ISOLATED: страницы других схем (сайты) не могут встроить `encrypt://`
///   во фрейм и не могут сослаться на него.
pub fn register(registrar: Option<&mut SchemeRegistrar>) {
    use sys::cef_scheme_options_t as O;
    let Some(registrar) = registrar else {
        return;
    };
    let options = O::CEF_SCHEME_OPTION_STANDARD as i32
        | O::CEF_SCHEME_OPTION_SECURE as i32
        | O::CEF_SCHEME_OPTION_CORS_ENABLED as i32
        | O::CEF_SCHEME_OPTION_DISPLAY_ISOLATED as i32;
    registrar.add_custom_scheme(Some(&CefString::from(UI_SCHEME)), options);
}

/// Подключает обработчик схемы. Вызывать в главном процессе после `cef::initialize`.
pub fn install_handler(ui_dir: PathBuf) {
    let mut factory = UiSchemeFactory::new(Arc::new(ui_dir));
    register_scheme_handler_factory(
        Some(&CefString::from(UI_SCHEME)),
        Some(&CefString::from(UI_HOST)),
        Some(&mut factory),
    );
}

/// Папка с интерфейсом внутри bundle: `Contents/MacOS/Encrypt` → `Contents/Resources/ui`.
pub fn bundled_ui_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("Resources").join("ui"))
}

/// Путь файла для `encrypt://ui/<path>`; `None` — адрес не наш или выходит за папку UI.
fn resolve(ui_dir: &Path, url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(UI_ORIGIN)?;
    if !(rest.is_empty() || rest.starts_with(['/', '?', '#'])) {
        return None; // encrypt://uiother/… — чужой хост
    }
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let path = path.strip_prefix('/').unwrap_or(path);
    let path = if path.is_empty() { "index.html" } else { path };
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }
    Some(ui_dir.join(relative))
}

fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

wrap_scheme_handler_factory! {
    struct UiSchemeFactory {
        ui_dir: Arc<PathBuf>,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let url = CefString::from(&request?.url()).to_string();
            let file = resolve(&self.ui_dir, &url);
            let (status, mime, body) = match file.as_deref().map(|p| (p, std::fs::read(p))) {
                Some((path, Ok(body))) => (200, mime_type(path), body),
                _ => (404, "text/plain", b"Not found".to_vec()),
            };
            Some(UiResourceHandler::new(
                status,
                mime,
                Arc::from(body),
                Arc::new(Mutex::new(0)),
            ))
        }
    }
}

wrap_resource_handler! {
    struct UiResourceHandler {
        status: i32,
        mime: &'static str,
        body: Arc<[u8]>,
        offset: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            // Данные уже в памяти: отвечаем сразу.
            if let Some(handle_request) = handle_request {
                *handle_request = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if let Some(response) = response {
                response.set_status(self.status);
                response.set_mime_type(Some(&CefString::from(self.mime)));
                for (name, value) in [
                    ("Content-Security-Policy", CSP),
                    ("X-Content-Type-Options", "nosniff"),
                    ("Cache-Control", "no-cache"),
                ] {
                    response.set_header_by_name(
                        Some(&CefString::from(name)),
                        Some(&CefString::from(value)),
                        1,
                    );
                }
            }
            if let Some(length) = response_length {
                *length = self.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: i32,
            bytes_read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let mut offset = self.offset.lock().unwrap_or_else(|e| e.into_inner());
            let remaining = &self.body[(*offset).min(self.body.len())..];
            let count = remaining.len().min(bytes_to_read.max(0) as usize);
            if count > 0 && !data_out.is_null() {
                // SAFETY: CEF передаёт буфер не меньше `bytes_to_read` байт.
                unsafe { std::ptr::copy_nonoverlapping(remaining.as_ptr(), data_out, count) };
            }
            *offset += count;
            if let Some(bytes_read) = bytes_read {
                *bytes_read = count as i32;
            }
            // 0 = ответ закончен.
            i32::from(count > 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_ui_paths() {
        let dir = Path::new("/ui");
        assert_eq!(resolve(dir, "encrypt://ui/"), Some(dir.join("index.html")));
        assert_eq!(resolve(dir, "encrypt://ui"), Some(dir.join("index.html")));
        assert_eq!(
            resolve(dir, "encrypt://ui/assets/a.js?v=1#x"),
            Some(dir.join("assets/a.js"))
        );
    }

    #[test]
    fn rejects_escapes_and_foreign_urls() {
        let dir = Path::new("/ui");
        assert_eq!(resolve(dir, "encrypt://ui/../secret"), None);
        assert_eq!(resolve(dir, "encrypt://ui/a/../../b"), None);
        assert_eq!(resolve(dir, "encrypt://ui//etc/passwd"), None);
        assert_eq!(resolve(dir, "https://example.com/index.html"), None);
        assert_eq!(resolve(dir, "encrypt://other/index.html"), None);
        assert_eq!(resolve(dir, "encrypt://uiother/index.html"), None);
    }
}
