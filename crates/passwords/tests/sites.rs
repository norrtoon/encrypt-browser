//! Какой пароль какому сайту: главная защита от поддельных сайтов.

use encrypt_passwords::{Match, Site};

fn site(address: &str) -> Site {
    Site::parse(address).unwrap_or_else(|| panic!("not a site: {address}"))
}

fn matched(saved: &str, page: &str) -> Option<Match> {
    site(saved).match_page(&site(page))
}

#[test]
fn same_site_and_same_owner_match() {
    for (saved, page, expected) in [
        (
            "https://example.com/login?a=1",
            "https://example.com/other#x",
            Match::Exact,
        ),
        (
            "https://EXAMPLE.com:443",
            "https://example.com",
            Match::Exact,
        ),
        (
            "https://user:pass@example.com",
            "https://example.com",
            Match::Exact,
        ),
        (
            "http://example.com",
            "http://example.com/login",
            Match::Exact,
        ),
        (
            "https://example.com:8443",
            "https://example.com",
            Match::SameHost,
        ),
        ("http://example.com", "https://example.com", Match::SameHost),
        (
            "https://accounts.example.com",
            "https://www.example.com",
            Match::SameDomain,
        ),
        (
            "https://example.com",
            "https://a.b.example.com",
            Match::SameDomain,
        ),
        (
            "https://a.example.co.uk",
            "https://example.co.uk",
            Match::SameDomain,
        ),
        (
            "https://user.github.io",
            "https://x.user.github.io",
            Match::SameDomain,
        ),
        (
            "https://пример.рф",
            "https://xn--e1afmkfd.xn--p1ai",
            Match::Exact,
        ),
        (
            "https://вход.пример.рф",
            "https://пример.рф",
            Match::SameDomain,
        ),
        // Полная ширина и регистр — тот же адрес и для сети.
        ("https://ｅxample.com", "https://example.com", Match::Exact),
        (
            "http://localhost:3000",
            "http://localhost:3000/x",
            Match::Exact,
        ),
        ("https://192.168.1.1", "https://192.168.1.1", Match::Exact),
        ("http://127.0.0.1", "http://127.1", Match::Exact),
    ] {
        assert_eq!(matched(saved, page), Some(expected), "{saved} -> {page}");
    }
}

#[test]
fn other_sites_never_match() {
    for (one, other) in [
        // Другой хозяин, похожее имя.
        ("https://example.com", "https://example.com.evil.com"),
        ("https://example.com", "https://evil-example.com"),
        ("https://example.com", "https://myexample.com"),
        ("https://example.com", "https://example.co"),
        ("https://example.com", "https://example.org"),
        (
            "https://example.com",
            "https://evil.com/https://example.com",
        ),
        ("https://example.com", "https://example.com@evil.com"),
        ("https://example.com", "https://evil.com?example.com"),
        // Подмена букв: кириллица, греческий, цифры, слияния, невидимые точки.
        ("https://apple.com", "https://аpple.com"),
        ("https://apple.com", "https://xn--pple-43d.com"),
        ("https://google.com", "https://gοogle.com"),
        ("https://paypal.com", "https://paypa1.com"),
        ("https://microsoft.com", "https://rnicrosoft.com"),
        ("https://example.com", "https://examplе.com"),
        ("https://straße.de", "https://strase.de"),
        // Общие суффиксы: у соседей разные хозяева.
        ("https://alice.github.io", "https://bob.github.io"),
        ("https://alice.github.io", "https://github.io"),
        ("https://one.co.uk", "https://two.co.uk"),
        ("https://one.co.uk", "https://co.uk"),
        ("https://a.vercel.app", "https://b.vercel.app"),
        ("https://a.blogspot.com", "https://b.blogspot.com"),
        ("https://a.s3.amazonaws.com", "https://b.s3.amazonaws.com"),
        ("https://one.com.ru", "https://two.com.ru"),
        ("https://a.pages.dev", "https://b.pages.dev"),
        // Адреса без хозяина домена: только точное совпадение.
        ("https://192.168.1.1", "https://192.168.1.2"),
        ("https://192.168.1.1", "https://192.168.1.1:8443"),
        ("https://1.168.1.1", "https://2.168.1.1"),
        ("https://[::1]", "https://[::2]"),
        ("http://localhost:3000", "http://localhost:8080"),
        ("https://localhost", "https://app.localhost"),
        ("https://wiki.corp", "https://mail.corp"),
        ("https://router", "https://nas"),
        ("https://example.com", "https://example.com."),
    ] {
        assert_eq!(matched(one, other), None, "{one} -> {other}");
        assert_eq!(matched(other, one), None, "{other} -> {one}");
    }
}

#[test]
fn http_pages_get_only_their_own_passwords() {
    for (saved, page) in [
        ("https://example.com", "http://example.com"),
        ("https://example.com", "http://www.example.com"),
        ("https://example.com:80", "http://example.com"),
        ("http://example.com", "http://www.example.com"),
        ("http://example.com", "http://example.com:8080"),
        ("https://localhost:3000", "http://localhost:3000"),
    ] {
        assert_eq!(matched(saved, page), None, "{saved} -> {page}");
    }
}

#[test]
fn only_web_addresses_are_sites() {
    for address in [
        "",
        "example.com",
        "https://",
        "file:///etc/passwd",
        "data:text/html,x",
        "javascript:alert(1)",
        "about:blank",
        "blob:https://example.com/1",
        "ftp://example.com",
        "encrypt://settings",
        "chrome-extension://abc",
        "android://hash@com.app/",
        "https://exa mple.com",
    ] {
        assert!(Site::parse(address).is_none(), "{address}");
    }
    assert_eq!(
        site("https://АPPLE.com").as_str(),
        "https://xn--pple-43d.com"
    );
}
