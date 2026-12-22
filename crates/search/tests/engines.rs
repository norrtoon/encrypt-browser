//! Поисковики: встроенный список, свой шаблон, сериализация.

use encrypt_search::{BuiltinEngine, CustomEngine, SearchEngine, TemplateError};

fn custom(template: &str) -> Result<CustomEngine, TemplateError> {
    CustomEngine::new("Мой", template)
}

/// Те же id, названия и шаблоны, что в `ui/src/newtab/engines.ts`.
#[test]
fn builtin_list() {
    let list: Vec<_> = BuiltinEngine::ALL
        .iter()
        .map(|e| (e.id(), e.name(), e.template()))
        .collect();
    assert_eq!(
        list,
        [
            ("google", "Google", "https://www.google.com/search?q=%s"),
            ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q=%s"),
            ("bing", "Bing", "https://www.bing.com/search?q=%s"),
            ("yandex", "Яндекс", "https://yandex.ru/search/?text=%s"),
            (
                "brave",
                "Brave Search",
                "https://search.brave.com/search?q=%s"
            ),
            (
                "startpage",
                "Startpage",
                "https://www.startpage.com/sp/search?query=%s"
            ),
        ]
    );
    assert_eq!(BuiltinEngine::default(), BuiltinEngine::Google);
    assert_eq!(
        SearchEngine::default(),
        SearchEngine::Builtin(BuiltinEngine::Google)
    );
}

#[test]
fn builtin_by_id_and_valid_templates() {
    for engine in BuiltinEngine::ALL {
        assert_eq!(BuiltinEngine::from_id(engine.id()), Some(engine));
        custom(engine.template()).expect("builtin template passes own validation");
    }
    assert_eq!(BuiltinEngine::from_id("altavista"), None);
}

#[test]
fn query_is_encoded_and_cannot_escape_the_parameter() {
    let google = SearchEngine::default();
    assert_eq!(
        google.search_url(" кот & пёс? "),
        "https://www.google.com/search?q=%D0%BA%D0%BE%D1%82%20%26%20%D0%BF%D1%91%D1%81%3F"
    );
    assert_eq!(
        google.search_url("a&q=evil#x"),
        "https://www.google.com/search?q=a%26q%3Devil%23x"
    );
    // Как encodeURIComponent: эти знаки не кодируются, остальные — да.
    assert_eq!(
        google.search_url("-_.!~*'() %s+/$"),
        "https://www.google.com/search?q=-_.!~*'()%20%25s%2B%2F%24"
    );
}

#[test]
fn custom_engine_accepts_placeholder_after_host() {
    for (template, expected) in [
        (
            "https://example.org/find/%s/all",
            "https://example.org/find/a%2Fb/all",
        ),
        ("https://example.org?q=%s", "https://example.org?q=a%2Fb"),
        ("https://example.org/#q=%s", "https://example.org/#q=a%2Fb"),
        ("  HTTPS://example.org/%s ", "HTTPS://example.org/a%2Fb"),
        (
            "https://поиск.рф/?q=%s&n=%20",
            "https://поиск.рф/?q=a%2Fb&n=%20",
        ),
        (
            "http://localhost:8080/?q=%s",
            "http://localhost:8080/?q=a%2Fb",
        ),
        ("http://127.0.0.1/?q=%s", "http://127.0.0.1/?q=a%2Fb"),
        ("http://[::1]:80/?q=%s", "http://[::1]:80/?q=a%2Fb"),
    ] {
        let engine = SearchEngine::Custom(custom(template).expect(template));
        assert_eq!(engine.search_url("a/b"), expected);
        assert_eq!(engine.name(), "Мой");
    }
}

#[test]
fn custom_engine_rejects_bad_templates() {
    use TemplateError as E;
    for (template, error) in [
        ("", E::InvalidUrl),
        ("%s", E::InvalidUrl),
        ("example.org/?q=%s", E::InvalidUrl),
        ("https:example.org/?q=%s", E::InvalidUrl),
        ("https:///example.org/?q=%s", E::InvalidUrl),
        ("https:///%s", E::InvalidUrl),
        ("https://exa mple.org/?q=%s", E::InvalidUrl),
        ("https://exam\nple.org/?q=%s", E::InvalidUrl),
        ("https://example.org:99999/?q=%s", E::InvalidUrl),
        ("http://example.org/?q=%s", E::InsecureScheme),
        ("http://localhost.evil.com/?q=%s", E::InsecureScheme),
        ("http://localhost@evil.com/?q=%s", E::InsecureScheme),
        ("ftp://example.org/?q=%s", E::InsecureScheme),
        ("file:///tmp/%s", E::InsecureScheme),
        ("javascript://example.org/%s", E::InsecureScheme),
        ("https://example.org/", E::MissingPlaceholder),
        ("https://example.org/?q=%S", E::MissingPlaceholder),
        ("https://example.org/%s?q=%s", E::MultiplePlaceholders),
        ("https://%s/", E::PlaceholderInHost),
        ("https://%s.example.org/", E::PlaceholderInHost),
        ("https://example.org:%s/", E::PlaceholderInHost),
        ("https://%s@example.org/", E::PlaceholderInHost),
        ("https://user:pass@example.org/?q=%s", E::Credentials),
    ] {
        assert_eq!(custom(template), Err(error), "{template:?}");
    }
    assert_eq!(
        CustomEngine::new("  ", "https://example.org/?q=%s"),
        Err(E::EmptyName)
    );
}

#[test]
fn errors_are_readable() {
    let text = TemplateError::PlaceholderInHost.to_string();
    assert!(text.contains("%s"), "{text}");
}

#[test]
fn serde_round_trip_and_format() {
    let builtin = SearchEngine::Builtin(BuiltinEngine::DuckDuckGo);
    let own = SearchEngine::Custom(custom("https://example.org/?q=%s").expect("valid"));
    for (engine, json) in [
        (builtin, r#"{"builtin":"duckduckgo"}"#),
        (
            own,
            r#"{"custom":{"name":"Мой","template":"https://example.org/?q=%s"}}"#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&engine).expect("serialize"), json);
        let back: SearchEngine = serde_json::from_str(json).expect("deserialize");
        assert_eq!(back, engine);
    }
    for engine in BuiltinEngine::ALL {
        assert_eq!(
            serde_json::to_value(engine).expect("serialize"),
            engine.id()
        );
    }
}

/// Испорченные настройки не обходят проверку шаблона.
#[test]
fn deserialization_validates_template() {
    let error = serde_json::from_str::<SearchEngine>(
        r#"{"custom":{"name":"x","template":"javascript:%s"}}"#,
    )
    .expect_err("invalid template");
    assert!(!error.to_string().is_empty());
    assert!(serde_json::from_str::<SearchEngine>(r#"{"builtin":"altavista"}"#).is_err());
}
