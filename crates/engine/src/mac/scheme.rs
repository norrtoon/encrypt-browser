//! Схема `encrypt://`: отдаёт собранный интерфейс (`ui/dist`) из
//! `Encrypt.app/Contents/Resources/ui`. Почему своя схема, а не `file://`, — в `docs/ipc.md`.
//!
//! - `encrypt://ui/…` — интерфейс браузера (служебная вьюшка, с мостом IPC);
//! - `encrypt://newtab/` — страница новой вкладки (`dist/newtab.html`, вкладка сайта, без
//!   моста), её ресурсы — `encrypt://newtab/assets/…` из общей `dist/assets/`;
//! - `encrypt://settings/` и `encrypt://history/` — страницы браузера (`dist/settings.html`,
//!   `dist/library.html`, вкладки со своими мостами), ресурсы — так же из `assets/`.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use cef::*;
use encrypt_core::OwnPage;
use encrypt_ipc::{UI_HOST, UI_ORIGIN, UI_SCHEME};

/// Политика безопасности страниц интерфейса: только свои ресурсы, без сети и фреймов.
/// Исключение — картинки по https: иконки сайтов во вкладках.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: https:; font-src 'self'; connect-src 'none'; object-src 'none'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Политика страницы новой вкладки: свои скрипты, картинки сайтов и обоев (`https:`,
/// `blob:` для своей картинки из IndexedDB), поиск формой на https-поисковик.
const NEW_TAB_CSP: &str = "default-src 'self'; script-src 'self'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self'; \
     connect-src 'none'; object-src 'none'; base-uri 'none'; form-action https:; \
     frame-ancestors 'none'";

/// Политика страниц со своим мостом: только свои ресурсы, никакой сети.
const OWN_PAGE_CSP: &str = "default-src 'self'; script-src 'self'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; \
     connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; \
     frame-src 'none'; frame-ancestors 'none'";

/// Хост страницы новой вкладки: `encrypt://newtab/`.
const NEW_TAB_HOST: &str = "newtab";
const NEW_TAB_ORIGIN: &str = "encrypt://newtab";

/// Заглушка новой вкладки, если в bundle нет `newtab.html` (интерфейс не собран).
/// Цвета — системные (`Canvas`, `CanvasText`): своей темы у неё нет.
const NEW_TAB_FALLBACK: &str = "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
<title>Новая вкладка</title><meta name=\"color-scheme\" content=\"light dark\">\
<style>html,body{height:100%;margin:0}body{display:grid;place-items:center;\
background:Canvas;color:GrayText;font:15px -apple-system,system-ui,sans-serif}</style>\
</head><body><p>Введите адрес в адресной строке</p></body></html>";

/// Какую страницу отдаёт фабрика.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Site {
    Ui,
    NewTab,
    Own(OwnPage),
}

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

/// Подключает обработчики схемы. Вызывать в главном процессе после `cef::initialize`.
pub fn install_handlers(ui_dir: PathBuf) {
    let ui_dir = Arc::new(ui_dir);
    let own = OwnPage::ALL.map(|page| (page.host(), Site::Own(page)));
    let sites = [(UI_HOST, Site::Ui), (NEW_TAB_HOST, Site::NewTab)];
    for (host, site) in sites.into_iter().chain(own) {
        let mut factory = UiSchemeFactory::new(ui_dir.clone(), site);
        register_scheme_handler_factory(
            Some(&CefString::from(UI_SCHEME)),
            Some(&CefString::from(host)),
            Some(&mut factory),
        );
    }
}

/// Папка с интерфейсом внутри bundle: `Contents/MacOS/Encrypt` → `Contents/Resources/ui`.
pub fn bundled_ui_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("Resources").join("ui"))
}

/// Путь файла для `encrypt://ui/<path>`; `None` — адрес не наш или выходит за папку UI.
fn resolve(ui_dir: &Path, url: &str) -> Option<PathBuf> {
    resolve_in(ui_dir, url, UI_ORIGIN, "index.html")
}

fn resolve_new_tab(ui_dir: &Path, url: &str) -> Option<PathBuf> {
    resolve_page(ui_dir, url, NEW_TAB_ORIGIN, "newtab.html")
}

fn resolve_own(ui_dir: &Path, url: &str, page: OwnPage) -> Option<PathBuf> {
    let file = match page {
        OwnPage::Settings => "settings.html",
        OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads => "library.html",
    };
    resolve_page(ui_dir, url, page.origin(), file)
}

/// Путь файла для `<origin>/<path>`: корень и `index.html` — страница `page`, остальное —
/// только общие ресурсы `assets/`.
fn resolve_page(ui_dir: &Path, url: &str, origin: &str, page: &str) -> Option<PathBuf> {
    let path = resolve_in(ui_dir, url, origin, page)?;
    let relative = path.strip_prefix(ui_dir).ok()?;
    if relative == Path::new("index.html") {
        return Some(ui_dir.join(page));
    }
    (relative == Path::new(page) || relative.starts_with("assets")).then_some(path)
}

fn resolve_in(ui_dir: &Path, url: &str, origin: &str, index: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(origin)?;
    if !(rest.is_empty() || rest.starts_with(['/', '?', '#'])) {
        return None; // encrypt://uiother/… — чужой хост
    }
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let path = path.strip_prefix('/').unwrap_or(path);
    let path = if path.is_empty() { index } else { path };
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
        site: Site,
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
            let (file, csp) = match self.site {
                Site::Ui => (resolve(&self.ui_dir, &url), CSP),
                Site::NewTab => (resolve_new_tab(&self.ui_dir, &url), NEW_TAB_CSP),
                Site::Own(page) => (resolve_own(&self.ui_dir, &url, page), OWN_PAGE_CSP),
            };
            let (status, mime, body) = match file.as_deref().map(|p| (p, std::fs::read(p))) {
                Some((path, Ok(body))) => (200, mime_type(path), body),
                Some((path, Err(_)))
                    if self.site == Site::NewTab && path.ends_with("newtab.html") =>
                {
                    (200, "text/html", NEW_TAB_FALLBACK.as_bytes().to_vec())
                }
                _ => (404, "text/plain", b"Not found".to_vec()),
            };
            Some(UiResourceHandler::new(
                status,
                mime,
                csp,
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
        csp: &'static str,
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
                    ("Content-Security-Policy", self.csp),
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
    fn resolves_new_tab_paths() {
        let dir = Path::new("/ui");
        for url in [
            "encrypt://newtab/",
            "encrypt://newtab",
            "encrypt://newtab/index.html",
            "encrypt://newtab/?mode=dark",
        ] {
            assert_eq!(
                resolve_new_tab(dir, url),
                Some(dir.join("newtab.html")),
                "{url}"
            );
        }
        assert_eq!(
            resolve_new_tab(dir, "encrypt://newtab/assets/a.js"),
            Some(dir.join("assets/a.js"))
        );
        // Интерфейс браузера и прочие файлы с origin новой вкладки не отдаются.
        for url in [
            "encrypt://newtab/src/main.ts",
            "encrypt://newtab/favicon.svg",
            "encrypt://newtab/../index.html",
            "encrypt://newtab/assets/../index.html",
            "encrypt://ui/newtab.html",
            "encrypt://newtabx/",
        ] {
            assert_eq!(resolve_new_tab(dir, url), None, "{url}");
        }
    }

    #[test]
    fn resolves_own_pages() {
        let dir = Path::new("/ui");
        for (page, file) in [
            (OwnPage::Settings, "settings.html"),
            (OwnPage::History, "library.html"),
            (OwnPage::Bookmarks, "library.html"),
            (OwnPage::Downloads, "library.html"),
        ] {
            let origin = page.origin();
            let resolve = |path: &str| resolve_own(dir, &format!("{origin}{path}"), page);
            assert_eq!(resolve("/?mode=dark"), Some(dir.join(file)));
            assert_eq!(resolve("/assets/a.js"), Some(dir.join("assets/a.js")));
            for path in ["/newtab.html", "/../index.html", "x/"] {
                assert_eq!(resolve(path), None, "{origin}{path}");
            }
            assert_eq!(resolve_own(dir, "encrypt://newtab/", page), None);
            assert_eq!(
                resolve_new_tab(dir, &format!("encrypt://newtab/{file}")),
                None
            );
        }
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
