//! Фильтр служебных URL, которые не имеет смысла переносить в Encrypt.

/// Схемы внутренних страниц браузеров и расширений.
const INTERNAL_SCHEMES: &[&str] = &[
    "about",
    "brave",
    "chrome",
    "chrome-extension",
    "chrome-native",
    "chrome-search",
    "chrome-untrusted",
    "devtools",
    "edge",
    "favorites",
    "moz-extension",
    "opera",
    "place",
    "resource",
    "safari-extension",
    "safari-web-extension",
    "topsites",
    "view-source",
    "vivaldi",
];

/// URL можно импортировать: он не пустой, у него есть схема,
/// и это не внутренняя страница браузера (`chrome://`, `about:`, `place:` …).
///
/// `javascript:` (букмарклеты), `file:`, `data:` и прочие допускаются.
pub(crate) fn is_importable(url: &str) -> bool {
    let url = url.trim();
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    let valid_scheme = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid_scheme
        && !INTERNAL_SCHEMES
            .iter()
            .any(|s| s.eq_ignore_ascii_case(scheme))
}

#[cfg(test)]
mod tests {
    use super::is_importable;

    #[test]
    fn regular_urls_are_importable() {
        for url in [
            "https://example.com/",
            "http://example.com/путь",
            "file:///tmp/x.html",
            "javascript:alert(1)",
            "ftp://example.com/",
        ] {
            assert!(is_importable(url), "{url}");
        }
    }

    #[test]
    fn internal_and_malformed_urls_are_skipped() {
        for url in [
            "",
            "   ",
            "example.com",
            "chrome://settings",
            "CHROME://settings",
            "about:blank",
            "about:newtab",
            "edge://favorites",
            "brave://rewards",
            "chrome-extension://abc/page.html",
            "moz-extension://abc/page.html",
            "place:sort=8",
            "favorites://",
            "topsites://",
            "safari-web-extension://abc/page.html",
            "view-source:https://example.com",
            "1http://x",
            ":nothing",
        ] {
            assert!(!is_importable(url), "{url}");
        }
    }
}
