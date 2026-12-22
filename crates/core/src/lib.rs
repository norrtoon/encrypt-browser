//! Модель вкладок, окон, сессий и общие типы.

pub mod locale;
pub mod site_color;
pub mod tabs;

/// Адрес страницы новой вкладки (стартовая страница). Страница открывается во
/// вкладке сайта и моста IPC не получает (docs/tabs.md).
pub const NEW_TAB_URL: &str = "encrypt://newtab/";

/// `true`, если `url` — страница новой вкладки (`encrypt://newtab`, с путём или без).
pub fn is_new_tab_url(url: &str) -> bool {
    url.strip_prefix("encrypt://newtab")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// Превращает ввод адресной строки в URL для загрузки на вкладке сайта.
///
/// - `https://…` и `http://…` проходят как есть;
/// - `about:blank` разрешён;
/// - любая другая схема (`file:`, `javascript:`, `data:`, `encrypt:` …) отклоняется:
///   вкладка сайта не должна открывать служебные или локальные страницы;
/// - адрес без схемы получает `https://` (для `localhost` и `127.0.0.1` — `http://`).
///
/// Пустой ввод и строки с пробелами (будущий поиск, этап 1) возвращают `None`.
pub fn normalize_user_url(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return None;
    }
    if input.eq_ignore_ascii_case("about:blank") {
        return Some("about:blank".to_owned());
    }
    if let Some((scheme, rest)) = input.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        return match scheme.as_str() {
            "http" | "https" if !rest.is_empty() => Some(format!("{scheme}://{rest}")),
            _ => None,
        };
    }
    // `javascript:alert(1)`, `data:text/html,…`, `mailto:…` — схема без `//`.
    if let Some((before, _)) = input.split_once(':') {
        let looks_like_scheme = before
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && before.chars().any(|c| c.is_ascii_alphabetic());
        let is_host_port = input
            .split_once(':')
            .map(|(_, after)| {
                after
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .chars()
                    .all(|c| c.is_ascii_digit())
            })
            .unwrap_or(false);
        if looks_like_scheme && !is_host_port {
            return None;
        }
    }
    let host = input.split(['/', ':', '?', '#']).next().unwrap_or("");
    let scheme = if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" {
        "http"
    } else {
        "https"
    };
    Some(format!("{scheme}://{input}"))
}

#[cfg(test)]
mod tests {
    use super::normalize_user_url as n;

    #[test]
    fn keeps_web_urls() {
        assert_eq!(
            n("https://example.com").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(n("  http://a.b/c?d  ").as_deref(), Some("http://a.b/c?d"));
        assert_eq!(
            n("HTTPS://Example.com").as_deref(),
            Some("https://Example.com")
        );
        assert_eq!(n("about:blank").as_deref(), Some("about:blank"));
    }

    #[test]
    fn adds_scheme() {
        assert_eq!(n("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(
            n("example.com/a:b").as_deref(),
            Some("https://example.com/a:b")
        );
        assert_eq!(
            n("localhost:5173").as_deref(),
            Some("http://localhost:5173")
        );
        assert_eq!(
            n("127.0.0.1:8080/x").as_deref(),
            Some("http://127.0.0.1:8080/x")
        );
        assert_eq!(
            n("example.com:8443").as_deref(),
            Some("https://example.com:8443")
        );
    }

    #[test]
    fn rejects_dangerous_or_empty_input() {
        for bad in [
            "",
            "   ",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "data:text/html,<b>x</b>",
            "file:///etc/passwd",
            "encrypt://ui/index.html",
            "chrome://settings",
            "mailto:a@b.c",
            "https://",
            "two words",
        ] {
            assert_eq!(n(bad), None, "accepted: {bad}");
        }
    }
}
