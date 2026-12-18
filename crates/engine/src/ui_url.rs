//! Какие адреса считаются интерфейсом браузера. Используется в двух местах:
//! renderer решает, давать ли странице мост `window.encryptIpc`, а главный процесс —
//! принимать ли от неё команду (SPEC §3).

use encrypt_ipc::UI_ORIGIN;

/// Ключ командной строки helper-процессов с origin dev-сервера Vite. Учитывается только
/// в debug-сборках: release-сборка принимает команды только от `encrypt://ui`.
pub const DEV_ORIGIN_SWITCH: &str = "encrypt-ui-dev-origin";

/// `true`, если `url` — страница интерфейса: `encrypt://ui/…` или, в debug-сборке,
/// страница dev-сервера `dev_origin`.
pub fn is_ui_url(url: &str, dev_origin: Option<&str>) -> bool {
    if has_origin(url, UI_ORIGIN) {
        return true;
    }
    match dev_origin {
        Some(origin) if cfg!(debug_assertions) && !origin.is_empty() => has_origin(url, origin),
        _ => false,
    }
}

/// `url` начинается ровно с `origin` и дальше идёт путь, запрос или фрагмент.
fn has_origin(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// Origin (`scheme://host[:port]`) из адреса dev-сервера, например
/// `http://localhost:5173/` → `http://localhost:5173`.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!scheme.is_empty() && !host.is_empty()).then(|| format!("{scheme}://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_bundled_ui() {
        assert!(is_ui_url("encrypt://ui/index.html", None));
        assert!(is_ui_url("encrypt://ui", None));
        assert!(is_ui_url("encrypt://ui/?x#y", None));
    }

    #[test]
    fn rejects_sites_and_lookalikes() {
        for url in [
            "https://example.com/",
            "https://encrypt.ui/",
            "encrypt://uix/index.html",
            "encrypt://ui.evil.com/",
            "https://example.com/encrypt://ui/",
            "about:blank",
            "",
        ] {
            assert!(!is_ui_url(url, None), "accepted {url}");
        }
    }

    #[test]
    fn dev_origin_only_in_debug_builds() {
        let dev = Some("http://localhost:5173");
        assert_eq!(
            is_ui_url("http://localhost:5173/", dev),
            cfg!(debug_assertions)
        );
        assert!(!is_ui_url("http://localhost:51730/", dev));
        assert!(!is_ui_url("http://localhost:5173/", Some("")));
    }

    #[test]
    fn extracts_origin() {
        assert_eq!(
            origin_of("http://localhost:5173/").as_deref(),
            Some("http://localhost:5173")
        );
        assert_eq!(
            origin_of("http://127.0.0.1:5173").as_deref(),
            Some("http://127.0.0.1:5173")
        );
        assert_eq!(origin_of("localhost:5173"), None);
    }
}
