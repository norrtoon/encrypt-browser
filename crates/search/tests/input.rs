//! Разбор ввода адресной строки по файлу-образцу `input_cases.json`.
//!
//! `expect` — что должен вернуть Rust: `{"url"}`, `{"search"}`,
//! `{"unsupported": true}` или `null` (пустой ввод).
//! `newtab` есть только там, где `ui/src/newtab/input.ts` отвечает иначе
//! (снято 22.12.2026), и здесь не проверяется.

use encrypt_search::{BuiltinEngine, Destination, Input, SearchEngine, destination, parse_input};
use serde_json::{Value, json};

fn cases() -> Vec<Value> {
    serde_json::from_str(include_str!("input_cases.json")).expect("valid input_cases.json")
}

#[test]
fn matches_sample_file() {
    let mut failures = Vec::new();
    for case in cases() {
        let input = case["input"].as_str().expect("input");
        let actual = match parse_input(input) {
            None => Value::Null,
            Some(Input::Url(url)) => json!({ "url": url }),
            Some(Input::Search(query)) => json!({ "search": query }),
            Some(Input::Unsupported) => json!({ "unsupported": true }),
        };
        if actual != case["expect"] {
            failures.push(format!(
                "{input:?}: expected {}, got {actual}",
                case["expect"]
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn opens_only_web_addresses() {
    for case in cases() {
        let input = case["input"].as_str().expect("input");
        if let Some(Input::Url(url)) = parse_input(input) {
            assert!(
                url.starts_with("https://") || url.starts_with("http://") || url == "about:blank",
                "{input:?} -> {url}"
            );
        }
    }
}

/// Полученный адрес — неподвижная точка: повторный разбор его не меняет.
#[test]
fn resulting_urls_are_stable() {
    for case in cases() {
        let input = case["input"].as_str().expect("input");
        if let Some(Input::Url(url)) = parse_input(input) {
            assert_eq!(
                parse_input(&url),
                Some(Input::Url(url.clone())),
                "{input:?}"
            );
        }
    }
}

fn open(url: &str) -> Option<Destination> {
    Some(Destination::Open(url.to_owned()))
}

#[test]
fn destination_opens_address_or_searches() {
    let ddg = SearchEngine::Builtin(BuiltinEngine::DuckDuckGo);
    assert_eq!(destination("github.com", &ddg), open("https://github.com/"));
    assert_eq!(
        destination(" github ", &ddg),
        open("https://duckduckgo.com/?q=github")
    );
    assert_eq!(
        destination("note: a/b", &ddg),
        open("https://duckduckgo.com/?q=note%3A%20a%2Fb")
    );
}

#[test]
fn destination_tells_empty_from_unsupported() {
    let google = SearchEngine::default();
    assert_eq!(destination("  ", &google), None);
    for input in [
        "javascript:alert(1)",
        "file:///etc/hosts",
        "/Users/имя/файл",
    ] {
        assert_eq!(
            destination(input, &google),
            Some(Destination::Unsupported),
            "{input}"
        );
    }
}

/// Ни один неподдерживаемый ввод не превращается в адрес поисковика.
#[test]
fn unsupported_input_never_leaves_the_browser() {
    let google = SearchEngine::default();
    let mut checked = 0;
    for case in cases() {
        if case["expect"]["unsupported"] == true {
            let input = case["input"].as_str().expect("input");
            assert_eq!(
                destination(input, &google),
                Some(Destination::Unsupported),
                "{input:?}"
            );
            checked += 1;
        }
    }
    assert!(checked > 20, "only {checked} cases");
}
