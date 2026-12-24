//! Подсказки адресной строки: отбор и порядок.

use std::time::{Duration, Instant, SystemTime};

use encrypt_search::{Candidate, Source, suggest};

const DAY: u64 = 24 * 60 * 60;

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

/// Запись истории: `visits` визитов, последний `days` дней назад.
fn history<'a>(url: &'a str, title: &'a str, visits: u32, days: u64) -> Candidate<'a> {
    Candidate {
        url,
        title,
        source: Source::History,
        visits,
        last_visit: Some(now() - Duration::from_secs(days * DAY)),
    }
}

fn saved<'a>(source: Source, url: &'a str, title: &'a str) -> Candidate<'a> {
    Candidate {
        url,
        title,
        source,
        visits: 0,
        last_visit: None,
    }
}

fn urls<'a>(query: &str, candidates: &[Candidate<'a>]) -> Vec<&'a str> {
    suggest(query, candidates, now(), 10)
        .into_iter()
        .map(|s| s.url)
        .collect()
}

#[test]
fn empty_query_and_zero_limit_give_nothing() {
    let c = [history("https://github.com/", "GitHub", 5, 0)];
    assert!(urls("", &c).is_empty());
    assert!(urls("  \t", &c).is_empty());
    assert!(suggest("git", &c, now(), 0).is_empty());
    assert!(urls("git", &[]).is_empty());
}

#[test]
fn unrelated_candidates_are_dropped() {
    let c = [
        history("https://github.com/", "GitHub", 5, 0),
        history("https://example.org/", "Example", 500, 0),
    ];
    assert_eq!(urls("git", &c), ["https://github.com/"]);
}

#[test]
fn host_prefix_beats_title_and_path() {
    let c = [
        history("https://example.org/git", "Example", 3, 1),
        history("https://example.net/", "All about Git", 3, 1),
        history("https://gist.github.com/", "Gists", 3, 1),
        history("https://www.github.com/", "Home", 3, 1),
    ];
    assert_eq!(
        urls("git", &c),
        [
            "https://www.github.com/",
            "https://gist.github.com/",
            "https://example.net/",
            "https://example.org/git",
        ]
    );
}

#[test]
fn site_root_goes_before_deep_pages() {
    let c = [
        history("https://github.com/rust-lang/rust/issues", "Issues", 3, 1),
        history("https://github.com/", "GitHub", 3, 1),
    ];
    assert_eq!(urls("github", &c)[0], "https://github.com/");
}

#[test]
fn typed_address_matches_with_scheme_www_and_path() {
    let c = [
        history("https://www.github.com/rust-lang/rust", "Rust", 3, 1),
        history("https://www.github.com/", "GitHub", 3, 1),
    ];
    for query in [
        "github.com/rust",
        "www.github.com/rust",
        "https://github.com/rust",
        "HTTPS://WWW.GitHub.com/Rust",
    ] {
        assert_eq!(
            urls(query, &c),
            ["https://www.github.com/rust-lang/rust"],
            "{query}"
        );
    }
}

#[test]
fn frequency_and_recency_order_equal_matches() {
    let often = [
        history("https://news-a.org/", "", 2, 5),
        history("https://news-b.org/", "", 60, 5),
    ];
    assert_eq!(urls("news", &often)[0], "https://news-b.org/");
    let recent = [
        history("https://news-a.org/", "", 10, 300),
        history("https://news-b.org/", "", 10, 1),
    ];
    assert_eq!(urls("news", &recent)[0], "https://news-b.org/");
}

#[test]
fn frequent_page_beats_better_match_never_visited() {
    let c = [
        saved(Source::Bookmark, "https://mail-archive.org/x", "Archive"),
        history("https://inbox.example.org/", "Mail", 200, 0),
    ];
    assert_eq!(urls("mail", &c)[0], "https://inbox.example.org/");
}

#[test]
fn future_and_unknown_times_are_safe() {
    let mut future = history("https://news-a.org/", "", 10, 0);
    future.last_visit = Some(now() + Duration::from_secs(400 * DAY));
    let mut unknown = history("https://news-b.org/", "", 10, 0);
    unknown.last_visit = None;
    assert_eq!(
        urls("news", &[unknown, future]),
        ["https://news-a.org/", "https://news-b.org/"]
    );
}

#[test]
fn cyrillic_case_and_yo() {
    let c = [history(
        "https://example.org/1",
        "Ёлка и Пёс — рецепты",
        1,
        1,
    )];
    for query in ["ёлка", "ЕЛКА", "пес", "РЕЦ"] {
        assert_eq!(urls(query, &c).len(), 1, "{query}");
    }
}

#[test]
fn every_word_must_match_in_any_order() {
    let c = [
        history("https://docs.rs/serde", "Serde — документация", 1, 1),
        history("https://docs.rs/tokio", "Tokio — документация", 1, 1),
    ];
    assert_eq!(urls("документация serde", &c), ["https://docs.rs/serde"]);
    assert_eq!(urls("docs ser", &c), ["https://docs.rs/serde"]);
    assert!(urls("docs python", &c).is_empty());
}

#[test]
fn word_start_beats_middle_and_short_middle_is_ignored() {
    let c = [
        history("https://example.org/1", "Подмосковье", 1, 1),
        history("https://example.org/2", "Метро: Москва", 1, 1),
    ];
    assert_eq!(
        urls("моск", &c),
        ["https://example.org/2", "https://example.org/1"]
    );
    assert_eq!(urls("мо", &c), ["https://example.org/2"]);
}

#[test]
fn idn_hosts_and_encoded_paths_match_as_text() {
    let c = [
        history("https://xn--j1ail.xn--p1ai/", "", 1, 1),
        history(
            "https://ru.wikipedia.org/wiki/%D0%91%D1%80%D0%B0%D1%83%D0%B7%D0%B5%D1%80",
            "",
            1,
            1,
        ),
    ];
    assert_eq!(urls("кто", &c), [c[0].url]);
    assert_eq!(urls("кто.рф", &c), [c[0].url]);
    assert_eq!(urls("xn--j1ail", &c), [c[0].url]);
    assert_eq!(urls("браузер", &c), [c[1].url]);
}

#[test]
fn duplicates_are_merged() {
    let c = [
        history("http://www.example.org", "", 3, 40),
        history("https://example.org/", "Example", 7, 2),
        saved(Source::Bookmark, "https://example.org/", "Мой пример"),
        saved(Source::OpenTab, "https://www.example.org/", "Example"),
        history("https://example.org/#route", "Route", 1, 2),
    ];
    let found = suggest("example", &c, now(), 10);
    assert_eq!(found.len(), 2);
    // Представитель — открытая вкладка, но визиты учтены от всех копий.
    assert_eq!(found[0].source, Source::OpenTab);
    assert_eq!(found[0].index, 3);
    assert_eq!(found[1].url, "https://example.org/#route");
    // Совпадение по заголовку закладки тоже находит объединённую запись.
    let by_title = suggest("пример", &c, now(), 10);
    assert_eq!(by_title.len(), 1);
    assert_eq!(by_title[0].index, 3);
    assert_eq!(by_title[0].title, "Мой пример");
}

#[test]
fn of_equal_tabs_the_one_with_the_shown_title_is_opened() {
    let tab = |title| saved(Source::OpenTab, "https://a.example/", title);
    let tabs = [tab("Почта"), tab("Рецепты")];
    let found = suggest("рецепты", &tabs, now(), 8);
    assert_eq!((found[0].index, found[0].title), (1, "Рецепты"));
}

#[test]
fn https_copy_is_preferred() {
    let c = [
        history("http://example.org/", "", 90, 1),
        history("https://example.org/", "", 1, 1),
    ];
    assert_eq!(urls("exam", &c), ["https://example.org/"]);
}

#[test]
fn different_letter_case_in_path_is_not_a_duplicate() {
    let c = [
        history("https://example.org/A", "", 1, 1),
        history("https://example.org/a", "", 1, 1),
    ];
    assert_eq!(urls("example", &c).len(), 2);
}

#[test]
fn only_web_addresses_are_suggested() {
    let c = [
        saved(Source::Bookmark, "javascript:alert('test')", "test"),
        saved(Source::Bookmark, "data:text/html,test", "test"),
        history("file:///tmp/test", "test", 9, 0),
        saved(Source::OpenTab, "encrypt://newtab/", "test"),
        history("не адрес test", "test", 9, 0),
        history("https://", "test", 9, 0),
        history("HTTPS://test.org/", "test", 1, 0),
    ];
    assert_eq!(urls("test", &c), ["HTTPS://test.org/"]);
}

/// Логин и пароль из адреса не участвуют в поиске.
#[test]
fn credentials_do_not_match() {
    let c = [history("https://admin:secret@example.org/", "", 1, 1)];
    assert!(urls("secret", &c).is_empty());
    assert!(urls("admin", &c).is_empty());
    assert_eq!(urls("example", &c).len(), 1);
}

#[test]
fn limit_and_input_order_do_not_change_ranking() {
    let mut c: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .zip([
            "https://t.org/a",
            "https://t.org/b",
            "https://t.org/c",
            "https://t.org/d",
        ])
        .map(|(title, url)| history(url, title, 1, 1))
        .collect();
    let direct = urls("t.org", &c);
    c.reverse();
    assert_eq!(urls("t.org", &c), direct);
    let top: Vec<_> = suggest("t.org", &c, now(), 2)
        .into_iter()
        .map(|s| s.url)
        .collect();
    assert_eq!(top, direct[..2]);
}

/// Странные байты и кодировки не роняют поиск.
#[test]
fn malformed_urls_do_not_panic() {
    let c = [
        history("https://example.org/%", "", 1, 1),
        history("https://example.org/%D0", "", 1, 1),
        history("https://example.org/%zz%я", "", 1, 1),
        history("https://xn--/", "", 1, 1),
        history("https://@/", "", 1, 1),
        history("http://я", "", 1, 1),
    ];
    for query in [
        "example", "%", "я", "@", "/", "https://", "www.", "://", "İ", "ß",
    ] {
        let _ = urls(query, &c);
    }
}

/// Замер скорости: `cargo test -p encrypt-search --release -- --ignored --nocapture`.
#[test]
#[ignore = "замер скорости, запускать в release"]
fn speed_10k_candidates() {
    const WORDS: [&str; 8] = [
        "новости",
        "Rust",
        "документация",
        "погода",
        "GitHub",
        "рецепты",
        "Видео",
        "forum",
    ];
    let data: Vec<(String, String)> = (0..10_000_usize)
        .map(|i| {
            let word = |k: usize| WORDS[(i / k) % WORDS.len()];
            let host = match i % 10 {
                0 => format!("xn--j1ail{}.xn--p1ai", i % 700),
                n => format!("www.site{}-{n}.example.org", i % 700),
            };
            let path = match i % 4 {
                0 => format!("wiki/%D0%91%D1%80%D0%B0%D1%83%D0%B7%D0%B5%D1%80_{i}"),
                _ => format!("section/{}/article-{i}?from=main&utm=abc", i % 50),
            };
            (
                format!("https://{host}/{path}"),
                format!(
                    "{} — {} и {} на каждый день, страница {i}",
                    word(1),
                    word(8),
                    word(64)
                ),
            )
        })
        .collect();
    let candidates: Vec<_> = data
        .iter()
        .enumerate()
        .map(|(i, (url, title))| history(url, title, (i % 97) as u32, (i % 400) as u64))
        .collect();
    let mut slow = false;
    for query in [
        "s",
        "site",
        "нов",
        "rust документация",
        "example.org/sec",
        "нетничего",
    ] {
        let mut times: Vec<_> = (0..51)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(suggest(query, &candidates, now(), 8));
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("{query:?}: median {:?}, max {:?}", times[25], times[50]);
        slow |= times[25] > Duration::from_millis(5);
    }
    assert!(!slow, "медленнее 5 мс");
}
