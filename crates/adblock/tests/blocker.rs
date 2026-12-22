//! Решение по запросу, скрытие элементов, сайты-исключения, замена движка.
//! Правила вымышленные, адреса из `example.*`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use encrypt_adblock::{
    AdBlocker, Decision, FilterEngine, RequestInfo, ResourceType, SiteExceptions,
};

const PAGE: &str = "https://news.example.com/article";

const RULES: &str = "[Adblock Plus 2.0]
! Title: Образец
||ads.example.net^
||tracker.example.org^$third-party
||cdn.example.net/ad.js$script
@@||ads.example.net/allowed/$domain=news.example.com
/banner/*/img^
||media.example.net^$rewrite=abp-resource:blank-js,domain=news.example.com
||pop.example.net^$popup
||onlysite.example.net^$domain=shop.example.com
##.ad-box
##div[data-ad]
###sponsored
news.example.com##.promo
news.example.com#@#.ad-box
@@||quiet.example.com^$generichide
";

fn engine(rules: &str) -> FilterEngine {
    FilterEngine::build([rules.to_owned()]).expect("build")
}

fn blocker(rules: &str) -> AdBlocker {
    let b = AdBlocker::new();
    b.set_engine(engine(rules));
    b
}

fn check(b: &AdBlocker, url: &str, page_url: &str, resource_type: ResourceType) -> Decision {
    b.check(&RequestInfo {
        url,
        page_url,
        resource_type,
    })
}

fn image(b: &AdBlocker, url: &str) -> Decision {
    check(b, url, PAGE, ResourceType::Image)
}

// ---------- Запросы ----------

#[test]
fn ads_and_trackers_are_blocked() {
    let b = blocker(RULES);
    for url in [
        "https://ads.example.net/x.png",
        "https://sub.ads.example.net/x.png",
        "https://tracker.example.org/pixel",
        "https://img.example.com/banner/1/img?x",
    ] {
        assert_eq!(image(&b, url), Decision::Block, "{url}");
    }
    for url in [
        "https://news.example.com/logo.png",
        "https://notads.example.net/x.png",
        "https://ads.example.net.example.com/x.png",
    ] {
        assert_eq!(image(&b, url), Decision::Allow, "{url}");
    }
    assert_eq!(
        check(&b, "wss://ads.example.net/s", PAGE, ResourceType::WebSocket),
        Decision::Block
    );
}

#[test]
fn exceptions_types_and_domains() {
    let b = blocker(RULES);
    let allowed = "https://ads.example.net/allowed/x.png";
    assert_eq!(image(&b, allowed), Decision::Allow, "правило @@");
    assert_eq!(
        check(&b, allowed, "https://example.org/", ResourceType::Image),
        Decision::Block,
        "@@ действует только на своём сайте"
    );

    let script = "https://cdn.example.net/ad.js";
    assert_eq!(
        check(&b, script, PAGE, ResourceType::Script),
        Decision::Block
    );
    assert_eq!(
        check(&b, script, PAGE, ResourceType::Fetch),
        Decision::Allow
    );

    let limited = "https://onlysite.example.net/x";
    assert_eq!(image(&b, limited), Decision::Allow);
    assert_eq!(
        check(
            &b,
            limited,
            "https://shop.example.com/",
            ResourceType::Image
        ),
        Decision::Block
    );
}

#[test]
fn first_and_third_party_differ() {
    let b = blocker(RULES);
    let url = "https://tracker.example.org/pixel";
    assert_eq!(image(&b, url), Decision::Block);
    // Свой запрос: у страницы тот же регистрируемый домен.
    assert_eq!(
        check(&b, url, "https://www.example.org/", ResourceType::Image),
        Decision::Allow
    );
    // Страница неизвестна: запрос считается сторонним.
    assert_eq!(check(&b, url, "", ResourceType::Image), Decision::Block);
}

#[test]
fn redirect_returns_stub() {
    let b = blocker(RULES);
    let url = "https://media.example.net/player.js";
    assert_eq!(
        check(&b, url, PAGE, ResourceType::Script),
        Decision::Redirect("data:application/javascript;base64,KGZ1bmN0aW9uKCl7fSkoKTs=".into())
    );
    // Заглушки нет в наборе: просто блокируем.
    let b = blocker("||x.example.net^$redirect=unknown.js\n");
    assert_eq!(image(&b, "https://x.example.net/"), Decision::Block);
}

#[test]
fn every_stub_is_available() {
    for (name, prefix) in [
        (
            "abp-resource:1x1-transparent-gif",
            "data:image/gif;base64,R0lG",
        ),
        (
            "abp-resource:blank-js",
            "data:application/javascript;base64,",
        ),
        ("abp-resource:blank-html", "data:text/html;base64,"),
        ("abp-resource:blank-css", "data:text/css;base64,"),
        ("abp-resource:blank-text", "data:text/plain;base64,"),
        ("1x1.gif", "data:image/gif;base64,"),
        ("noopjs", "data:application/javascript;base64,"),
        ("noopframe", "data:text/html;base64,"),
        ("nooptext", "data:text/plain;base64,"),
    ] {
        let b = blocker(&format!("||x.example.net^$redirect={name}\n"));
        let got = image(&b, "https://x.example.net/");
        assert!(
            matches!(&got, Decision::Redirect(u) if u.starts_with(prefix)),
            "{name}: {got:?}"
        );
    }
}

#[test]
fn main_page_is_never_blocked_but_popup_is() {
    let b = blocker(RULES);
    let ad = "https://ads.example.net/";
    assert_eq!(check(&b, ad, ad, ResourceType::MainFrame), Decision::Allow);
    assert_eq!(check(&b, ad, PAGE, ResourceType::SubFrame), Decision::Block);
    let pop = "https://pop.example.net/";
    assert_eq!(check(&b, pop, PAGE, ResourceType::Popup), Decision::Block);
    assert_eq!(check(&b, pop, PAGE, ResourceType::Image), Decision::Allow);
}

#[test]
fn internal_and_malformed_addresses_are_allowed() {
    let b = blocker("*$image\n||ads.example.net^\n");
    assert_eq!(image(&b, "https://example.org/x"), Decision::Block);
    let huge = format!("data:image/png;base64,{}", "A".repeat(8 << 20));
    for url in [
        "",
        "https://",
        "://",
        "ads.example.net",
        "encrypt://newtab/",
        "chrome-extension://abc/x.png",
        "file:///tmp/x.png",
        "blob:https://example.com/1",
        "about:blank",
        "https://\u{0}\u{ffff}/",
        huge.as_str(),
    ] {
        assert_eq!(image(&b, url), Decision::Allow, "{:.40}", url);
    }
    // На служебных страницах браузера ничего не блокируется.
    assert_eq!(
        check(
            &b,
            "https://ads.example.net/x",
            "encrypt://newtab/",
            ResourceType::Image
        ),
        Decision::Allow
    );
}

// ---------- Скрытие элементов ----------

#[test]
fn cosmetic_rules_for_page() {
    let b = blocker(RULES);
    let news = b.cosmetics(PAGE);
    assert!(news.selectors.contains(&".promo".to_owned()));
    assert!(news.selectors.contains(&"div[data-ad]".to_owned()));
    assert_eq!(news.script, None);

    let classes = ["ad-box", "text"];
    // #@# отменяет общее правило на этом сайте.
    assert!(b.generic_selectors(PAGE, &news, &classes, &[]).is_empty());
    assert_eq!(
        b.generic_selectors(PAGE, &news, &[], &["sponsored"]),
        ["#sponsored"]
    );

    let page = "https://example.org/";
    let other = b.cosmetics(page);
    assert!(!other.selectors.contains(&".promo".to_owned()));
    assert_eq!(
        b.generic_selectors(page, &other, &classes, &[]),
        [".ad-box"]
    );

    let quiet = b.cosmetics("https://quiet.example.com/");
    assert!(!quiet.generic);
    assert!(
        b.generic_selectors("https://quiet.example.com/", &quiet, &classes, &[])
            .is_empty()
    );
    assert_eq!(b.cosmetics("encrypt://newtab/"), Default::default());
}

#[test]
fn list_cannot_inject_its_own_css() {
    let b = blocker(
        "##.a{background:url(https://example.net/leak)}\n##.b, .c } body { color: red\n##div.ok[x]\n",
    );
    let c = b.cosmetics(PAGE);
    for s in c.selectors.iter().chain(&c.procedural) {
        assert!(!s.contains('{') || s.starts_with('{'), "{s}");
        assert!(!s.contains("url("), "{s}");
    }
    assert!(!c.selectors.iter().any(|s| s.contains(['{', '}'])));
    let generic = b.generic_selectors(PAGE, &c, &["a", "b", "c", "ok"], &[]);
    assert!(
        !generic.iter().any(|s| s.contains(['{', '}'])),
        "{generic:?}"
    );
}

// ---------- Сайты-исключения ----------

#[test]
fn site_exception_turns_everything_off() {
    let b = blocker(RULES);
    b.set_exceptions(["example.com"].iter().collect());
    let ad = "https://ads.example.net/x.png";
    assert_eq!(image(&b, ad), Decision::Allow);
    assert_eq!(b.cosmetics(PAGE), Default::default());
    // Исключение включили, когда правила страницы уже были получены.
    b.set_exceptions(SiteExceptions::new());
    let page = b.cosmetics(PAGE);
    b.set_exceptions(["example.com"].iter().collect());
    assert!(
        b.generic_selectors(PAGE, &page, &[], &["sponsored"])
            .is_empty()
    );
    // Другие сайты не затронуты.
    assert_eq!(
        check(&b, ad, "https://example.org/", ResourceType::Image),
        Decision::Block
    );
    b.set_exceptions(SiteExceptions::new());
    assert_eq!(image(&b, ad), Decision::Block);
}

#[test]
fn site_exception_subdomains() {
    let s: SiteExceptions = ["example.com", "news.example.org"].iter().collect();
    for page in [
        "https://example.com/",
        "http://EXAMPLE.com:8080/x?y",
        "https://example.com./",
        "https://a.b.example.com/",
        "https://news.example.org/",
        "https://m.news.example.org/",
    ] {
        assert!(s.contains(page), "{page}");
    }
    for page in [
        "https://notexample.com/",
        "https://example.com.example.net/",
        "https://example.org/",
        "https://shop.example.org/",
        "https://example.net/?u=https://example.com/",
        "https://example.com@example.net/",
        "",
        "example",
    ] {
        assert!(!s.contains(page), "{page}");
    }
}

#[test]
fn site_exception_from_page_address() {
    let mut s = SiteExceptions::new();
    assert!(s.add("https://www.example.com/path?q"));
    assert!(s.add(" Пример.рф "));
    assert!(!s.add(""));
    assert!(!s.add("https://"));
    assert!(s.contains("https://example.com/"));
    assert!(s.contains("https://xn--e1afmkfd.xn--p1ai/"));
    let names: Vec<&str> = s.iter().collect();
    assert_eq!(names, ["example.com", "xn--e1afmkfd.xn--p1ai"]);
    assert_eq!(names.iter().collect::<SiteExceptions>(), s);

    // Убирается запись, которая действует на страницу, даже если она шире.
    assert!(s.remove("https://shop.example.com/"));
    assert!(!s.contains("https://example.com/"));
    assert!(!s.remove("https://example.com/"));
}

#[test]
fn shared_suffixes_and_ip_match_exactly() {
    let s: SiteExceptions = [
        "com",
        "co.uk",
        "github.io",
        "localhost",
        "127.0.0.1",
        "[::1]",
    ]
    .iter()
    .collect();
    for page in [
        "https://github.io/",
        "http://localhost:3000/",
        "http://127.0.0.1:8080/",
        "http://[::1]:8080/",
    ] {
        assert!(s.contains(page), "{page}");
    }
    for page in [
        "https://example.com/",
        "https://example.co.uk/",
        "https://someone.github.io/",
        "http://app.localhost/",
    ] {
        assert!(!s.contains(page), "{page}");
    }
}

// ---------- Движок и потоки ----------

#[test]
fn without_engine_everything_is_allowed() {
    let b = AdBlocker::new();
    assert!(!b.has_engine());
    assert_eq!(image(&b, "https://ads.example.net/"), Decision::Allow);
    assert_eq!(b.cosmetics(PAGE), Default::default());
}

#[test]
fn saved_engine_gives_same_answers() {
    let original = engine(RULES);
    let saved = original.save();
    let b = AdBlocker::new();
    b.set_engine(FilterEngine::from_saved(&saved).expect("load"));
    assert_eq!(image(&b, "https://ads.example.net/x"), Decision::Block);
    assert!(matches!(
        check(&b, "https://media.example.net/", PAGE, ResourceType::Script),
        Decision::Redirect(_)
    ));
    assert_eq!(
        b.cosmetics(PAGE),
        original.cosmetics(PAGE).expect("cosmetics")
    );

    for bad in [&[][..], &saved[..saved.len() / 2], &saved[1..], b"garbage"] {
        assert!(FilterEngine::from_saved(bad).is_err());
    }
    for at in (0..saved.len()).step_by(7) {
        let mut bad = saved.clone();
        bad[at] ^= 0x40;
        // Поле версии и выравнивание суммой не покрыты: загрузка допустима.
        if let Ok(e) = FilterEngine::from_saved(&bad) {
            assert!(at < 40, "повреждение данных не замечено: {at}");
            e.cosmetics(PAGE).expect("cosmetics");
        }
    }
}

#[test]
fn engine_swap_during_parallel_checks() {
    // Оба движка блокируют `both`, поэтому ответ не должен меняться ни на миг.
    let first = engine("||both.example.net^\n||one.example.net^\n");
    let second = engine("||both.example.net^\n||two.example.net^\n").save();
    let b = Arc::new(AdBlocker::new());
    b.set_engine(first);
    let stop = Arc::new(AtomicBool::new(false));
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (b, stop) = (Arc::clone(&b), Arc::clone(&stop));
            thread::spawn(move || {
                let mut checks = 0_u32;
                while !stop.load(Ordering::Relaxed) || checks == 0 {
                    assert_eq!(image(&b, "https://both.example.net/x"), Decision::Block);
                    assert_eq!(image(&b, "https://example.org/x"), Decision::Allow);
                    checks += 1;
                }
                checks
            })
        })
        .collect();
    for _ in 0..200 {
        b.set_engine(FilterEngine::from_saved(&second).expect("load"));
        b.set_exceptions(SiteExceptions::new());
    }
    stop.store(true, Ordering::Relaxed);
    for w in workers {
        assert!(w.join().expect("worker") > 0);
    }
    assert_eq!(image(&b, "https://two.example.net/"), Decision::Block);
    assert_eq!(image(&b, "https://one.example.net/"), Decision::Allow);
}

#[test]
fn random_rules_and_addresses_do_not_panic() {
    // Детерминированный xorshift: падение воспроизводится.
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % bound as u64).unwrap_or(0)
    };
    let parts = [
        "||",
        "|",
        "@@",
        "^",
        "*",
        "/",
        "\\",
        "$",
        "script",
        ",",
        "domain=",
        "~",
        "example.net",
        "##",
        "#@#",
        "#?#",
        "#$#",
        ".ad",
        "+js(",
        ")",
        ":has(",
        "[",
        "]",
        "{",
        "}",
        "(",
        "éж🚀",
        "\u{0}",
        "redirect=",
        "removeparam=",
        "https://",
        ":",
        "?",
        "a=1",
        "&",
        "%",
        "%zz",
        "..",
        "-",
        "xn--",
        "\n",
        "!",
        "=",
        "|https:",
        "/(a+)+$/",
        "important",
        "badfilter",
        " ",
    ];
    let mut text = |n: usize| -> String { (0..n).map(|_| parts[next(parts.len())]).collect() };
    for round in 0..300 {
        let rules: String = (0..60).map(|_| text(7) + "\n").collect();
        let e = FilterEngine::build([rules]).unwrap_or_else(|_| panic!("build, round {round}"));
        for _ in 0..40 {
            let url = format!("https://{}", text(6));
            let page_url = format!("https://{}", text(3));
            e.check(&RequestInfo {
                url: &url,
                page_url: &page_url,
                resource_type: ResourceType::Script,
            })
            .unwrap_or_else(|_| panic!("check {url:?} on {page_url:?}, round {round}"));
            e.cosmetics(&page_url)
                .unwrap_or_else(|_| panic!("cosmetics {page_url:?}, round {round}"));
        }
        FilterEngine::from_saved(&e.save()).unwrap_or_else(|_| panic!("save, round {round}"));
    }
}
