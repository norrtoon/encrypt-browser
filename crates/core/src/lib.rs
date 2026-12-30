//! Модель вкладок, окон, сессий и общие типы.

pub mod bookmarks;
pub mod closed;
pub mod icon_color;
pub mod locale;
pub mod new_tab;
pub mod session;
pub mod site_color;
pub mod tabs;
pub mod theme;

/// Адрес страницы новой вкладки (стартовая страница). Страница открывается во
/// вкладке сайта и моста IPC не получает (docs/tabs.md).
pub const NEW_TAB_URL: &str = "encrypt://newtab/";

/// Страница браузера со своим мостом (docs/ipc.md): открывается вкладкой, на сайты эта
/// вкладка не переходит. История, закладки и загрузки используют общий экран библиотеки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnPage {
    Settings,
    History,
    Bookmarks,
    Downloads,
}

impl OwnPage {
    pub const ALL: [Self; 4] = [
        Self::Settings,
        Self::History,
        Self::Bookmarks,
        Self::Downloads,
    ];

    /// Хост адреса `encrypt://<host>/`.
    pub fn host(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::History => "history",
            Self::Bookmarks => "bookmarks",
            Self::Downloads => "downloads",
        }
    }

    /// Адрес для адресной строки, без служебных параметров.
    pub fn origin(self) -> &'static str {
        match self {
            Self::Settings => "encrypt://settings",
            Self::History => "encrypt://history",
            Self::Bookmarks => "encrypt://bookmarks",
            Self::Downloads => "encrypt://downloads",
        }
    }

    /// Название вкладки, пока страница не загрузилась.
    pub fn title(self) -> &'static str {
        match self {
            Self::Settings => "Настройки",
            Self::History => "История",
            Self::Bookmarks => "Закладки",
            Self::Downloads => "Загрузки",
        }
    }

    /// Какая это страница: `encrypt://settings`, с путём или без.
    pub fn of(url: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|page| has_origin(url, page.origin()))
    }
}

/// `true`, если `url` — страница новой вкладки (`encrypt://newtab`, с путём или без).
pub fn is_new_tab_url(url: &str) -> bool {
    has_origin(url, "encrypt://newtab")
}

/// `url` начинается ровно с `origin` и дальше идёт путь, запрос или фрагмент.
pub fn has_origin(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// Превращает адрес, введённый пользователем, в URL для загрузки на вкладке сайта.
///
/// - `https://…` и `http://…` проходят как есть;
/// - `about:blank` разрешён;
/// - любая другая схема (`file:`, `javascript:`, `data:`, `encrypt:` …) отклоняется:
///   вкладка сайта не должна открывать служебные или локальные страницы;
/// - адрес без схемы получает `https://` (для `localhost`, `127.0.0.1` и `[::1]` —
///   `http://`).
///
/// Схема и порт ищутся только в начале, до первого `/`, `?` или `#`: дальше может стоять
/// другой адрес (`example.com/?next=https://…`). Пустой ввод и строки с пробелами
/// возвращают `None`. Адрес это или запрос, решает crate `search`.
pub fn normalize_user_url(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return None;
    }
    if input.eq_ignore_ascii_case("about:blank") {
        return Some("about:blank".to_owned());
    }
    // `хост[:порт]` или `схема:`, если дальше идёт `//`.
    let (start, rest) = input.split_at(input.find(['/', '?', '#']).unwrap_or(input.len()));
    if let (Some(scheme), Some(address)) = (start.strip_suffix(':'), rest.strip_prefix("//")) {
        let scheme = scheme.to_ascii_lowercase();
        return (matches!(scheme.as_str(), "http" | "https") && !address.is_empty())
            .then(|| format!("{scheme}://{address}"));
    }
    // Двоеточия внутри скобок IPv6 — не порт.
    let host_end = match start.strip_prefix('[') {
        Some(ip) => ip.find(']')? + 2,
        None => start.find(':').unwrap_or(start.len()),
    };
    let (host, port) = start.split_at(host_end);
    // `javascript:alert(1)`, `data:text/html,…`, `mailto:…` — схема без `//`, а не порт.
    if !port.is_empty() {
        let digits = port.strip_prefix(':')?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    let is_local = host.eq_ignore_ascii_case("localhost") || matches!(host, "127.0.0.1" | "[::1]");
    let scheme = if is_local { "http" } else { "https" };
    Some(format!("{scheme}://{input}"))
}

#[cfg(test)]
mod tests {
    use super::{OwnPage, normalize_user_url as n};

    #[test]
    fn own_pages_are_known_by_address() {
        assert_eq!(
            OwnPage::of("encrypt://downloads/").map(OwnPage::title),
            Some("Загрузки")
        );
        assert_eq!(OwnPage::of("encrypt://downloads.example/"), None);
        for page in OwnPage::ALL {
            assert_eq!(page.origin(), format!("encrypt://{}", page.host()));
            assert_eq!(OwnPage::of(page.origin()), Some(page));
            assert_eq!(OwnPage::of(&format!("{}/?a#b", page.origin())), Some(page));
        }
        for url in [
            "encrypt://historyx/",
            "encrypt://history.evil/",
            "encrypt://bookmarks.evil/",
            "encrypt://newtab/",
            "https://history/",
        ] {
            assert_eq!(OwnPage::of(url), None, "{url}");
        }
    }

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
    fn looks_for_scheme_and_port_only_at_the_start() {
        for (input, url) in [
            (
                "example.com/?next=https://a.b/",
                "https://example.com/?next=https://a.b/",
            ),
            (
                "example.com?next=https://a.b/",
                "https://example.com?next=https://a.b/",
            ),
            (
                "web.archive.org/web/2020/https://example.com/",
                "https://web.archive.org/web/2020/https://example.com/",
            ),
            ("example.com:8080?x=1", "https://example.com:8080?x=1"),
            ("example.com:8080#a", "https://example.com:8080#a"),
            ("example.com#a:b", "https://example.com#a:b"),
            ("localhost:5173?x=1", "http://localhost:5173?x=1"),
        ] {
            assert_eq!(n(input).as_deref(), Some(url), "{input}");
        }
    }

    #[test]
    fn ipv6_hosts() {
        assert_eq!(n("[::1]").as_deref(), Some("http://[::1]"));
        assert_eq!(n("[::1]:3000/x").as_deref(), Some("http://[::1]:3000/x"));
        assert_eq!(
            n("[2001:db8::1]:80").as_deref(),
            Some("https://[2001:db8::1]:80")
        );
        for bad in ["[::1", "[::1]abc", "[::1]:x", "::1"] {
            assert_eq!(n(bad), None, "accepted: {bad}");
        }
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
            "javascript:alert(1)/?x=https://a.b",
            "example.com:80x/",
            "https://",
            "two words",
        ] {
            assert_eq!(n(bad), None, "accepted: {bad}");
        }
    }
}
