//! Списки: обновление, проверка скачанного, готовый движок на диске.

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use encrypt_adblock::{
    Decision, EngineOrigin, Fetcher, ListError, ListSource, ListStore, LoadedEngine, RequestInfo,
    ResourceType, Response, default_lists,
};

type TestResult = Result<(), Box<dyn Error>>;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

/// Сеть: ответ по адресу и журнал обращений.
#[derive(Default)]
struct Net {
    answers: RefCell<HashMap<String, Result<Response, String>>>,
    asked: RefCell<Vec<String>>,
}

impl Net {
    fn set(&self, id: &str, answer: Result<Response, String>) {
        self.answers.borrow_mut().insert(url(id), answer);
    }

    fn text(&self, id: &str, text: &str) {
        self.set(id, Ok(ok(text.as_bytes())));
    }

    fn take_asked(&self) -> usize {
        self.asked.take().len()
    }
}

impl Fetcher for Net {
    fn fetch(&self, url: &str) -> Result<Response, String> {
        self.asked.borrow_mut().push(url.to_owned());
        self.answers
            .borrow()
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err("offline".to_owned()))
    }
}

fn ok(body: &[u8]) -> Response {
    Response {
        status: 200,
        body: body.to_vec(),
        expected_len: None,
    }
}

fn url(id: &str) -> String {
    format!("https://lists.example.org/{id}.txt")
}

fn source(id: &str) -> ListSource {
    ListSource {
        id: id.to_owned(),
        title: id.to_owned(),
        url: url(id),
        min_rules: 1,
    }
}

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
}

/// Список из `n` правил для `<name>0.example.net`, `<name>1.example.net`, …
fn list(name: &str, n: usize) -> String {
    let rules: String = (0..n)
        .map(|i| format!("||{name}{i}.example.net^\n"))
        .collect();
    format!("[Adblock Plus 2.0]\n! Title: {name}\n! Expires: 2 days (comment)\n{rules}")
}

fn blocks(e: &LoadedEngine, host: &str) -> bool {
    e.engine
        .check(&RequestInfo {
            url: &format!("https://{host}/x"),
            page_url: "https://example.com/",
            resource_type: ResourceType::Image,
        })
        .is_ok_and(|d| d == Decision::Block)
}

fn load(store: &ListStore) -> LoadedEngine {
    store.load_engine().expect("engine").expect("has lists")
}

#[test]
fn first_download_then_saved_engine() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("a", &list("a", 10));
    net.text("b", &list("b", 10));
    let sources = vec![source("a"), source("b")];
    let mut store = ListStore::open(&dir.path().join("lists"), sources.clone())?;
    assert!(store.load_engine()?.is_none(), "списков ещё нет");
    assert!(store.needs_update(at(0)));

    let report = store.update(&net, at(0));
    assert_eq!(report.changed, ["a", "b"]);
    assert!(report.failed.is_empty());

    let e = load(&store);
    assert_eq!(e.origin, EngineOrigin::Built);
    assert!(blocks(&e, "a1.example.net") && blocks(&e, "b1.example.net"));

    // Новый запуск: движок загружается готовым, сеть не нужна.
    let store = ListStore::open(&dir.path().join("lists"), sources)?;
    assert!(!store.needs_update(at(DAY)));
    let e = load(&store);
    assert_eq!(e.origin, EngineOrigin::Saved);
    assert!(blocks(&e, "a1.example.net") && !blocks(&e, "c1.example.net"));

    // Набор списков изменился: готовый движок не подходит.
    let store = ListStore::open(&dir.path().join("lists"), vec![source("b")])?;
    let e = load(&store);
    assert_eq!(e.origin, EngineOrigin::Built);
    assert!(!blocks(&e, "a1.example.net"));
    Ok(())
}

#[test]
fn damaged_or_outdated_saved_engine_is_rebuilt() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("a", &list("a", 10));
    let mut store = ListStore::open(dir.path(), vec![source("a")])?;
    store.update(&net, at(0));
    load(&store);
    let path = dir.path().join("engine.dat");
    let good = fs::read(&path)?;
    let mut flipped = good.clone();
    let middle = good.len() / 2;
    flipped[middle] ^= 1;
    for bad in [&[][..], b"garbage", &good[..good.len() / 2], &flipped] {
        fs::write(&path, bad)?;
        let e = load(&store);
        assert_eq!(e.origin, EngineOrigin::Built);
        assert!(blocks(&e, "a1.example.net"));
        assert_eq!(load(&store).origin, EngineOrigin::Saved, "сохранён заново");
    }

    // Список обновился: старый движок не используется.
    net.text("a", &list("new", 12));
    assert_eq!(store.update(&net, at(2 * DAY)).changed, ["a"]);
    let e = load(&store);
    assert_eq!(e.origin, EngineOrigin::Built);
    assert!(blocks(&e, "new1.example.net") && !blocks(&e, "a1.example.net"));
    Ok(())
}

#[test]
fn update_follows_expiry_from_header() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    let mut store = ListStore::open(
        dir.path(),
        vec![source("two_days"), source("hours"), source("default")],
    )?;
    net.text("two_days", &list("a", 3));
    net.text("hours", "! Expires: 5 hours\n||h.example.net^\n");
    net.text("default", "! Title: x\n||d.example.net^\n");
    store.update(&net, at(0));
    assert_eq!(net.take_asked(), 3);

    let mut asked_at = |secs| {
        store.update(&net, at(secs));
        net.take_asked()
    };
    assert_eq!(asked_at(5 * HOUR - 1), 0);
    assert_eq!(asked_at(5 * HOUR), 1);
    assert_eq!(asked_at(5 * HOUR + 1), 0);
    // Через двое суток: первый и «часовой».
    assert_eq!(asked_at(2 * DAY), 2);
    // Через четверо: все три.
    assert_eq!(asked_at(4 * DAY), 3);
    // Часы перевели назад: проверяем, а не ждём.
    assert_eq!(asked_at(0), 3);
    assert_eq!(asked_at(1), 0);
    Ok(())
}

#[test]
fn unchanged_list_is_not_reported_but_deadline_moves() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("a", &list("a", 3));
    let mut store = ListStore::open(dir.path(), vec![source("a")])?;
    store.update(&net, at(0));
    let report = store.update(&net, at(2 * DAY));
    assert_eq!(report, Default::default());
    assert!(!store.needs_update(at(3 * DAY)));
    Ok(())
}

#[test]
fn retry_after_errors_slows_down() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    let mut store = ListStore::open(dir.path(), vec![source("a")])?;
    let mut now = 0;
    let mut waits = Vec::new();
    for _ in 0..10 {
        let report = store.update(&net, at(now));
        assert_eq!(
            report.failed,
            [("a".to_owned(), ListError::Transport("offline".to_owned()))]
        );
        // Ошибки помнятся и после перезапуска.
        store = ListStore::open(dir.path(), vec![source("a")])?;
        let wait = (1..=2 * DAY / 60)
            .map(|m| m * 60)
            .find(|w| store.needs_update(at(now + w)))
            .ok_or("never retries")?;
        waits.push(wait / 60);
        now += wait;
    }
    assert_eq!(waits, [10, 20, 40, 80, 160, 320, 640, 1280, 1440, 1440]);

    net.text("a", &list("a", 3));
    assert_eq!(store.update(&net, at(now)).changed, ["a"]);
    assert!(
        !store.needs_update(at(now + DAY)),
        "после успеха обычный срок"
    );
    Ok(())
}

#[test]
fn bad_answers_do_not_replace_working_list() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    let good = list("a", 100);
    net.text("a", &good);
    let mut store = ListStore::open(dir.path(), vec![source("a")])?;
    store.update(&net, at(0));

    let status = |status| Response {
        status,
        ..ok(good.as_bytes())
    };
    let cases = [
        (Ok(ok(b"")), ListError::Empty),
        (Ok(ok(b" \r\n\n")), ListError::Empty),
        (
            Ok(ok(b"\n<!DOCTYPE html><html>Wi-Fi login</html>")),
            ListError::Html,
        ),
        (Ok(ok(b"<html></html>")), ListError::Html),
        (Ok(ok(b"{\"error\":1}")), ListError::NotAList),
        (Ok(ok(b"Service unavailable")), ListError::NotAList),
        (Ok(ok(b"[Adblock \xff\xfe")), ListError::NotAList),
        (
            Ok(ok(b"[Adblock Plus 2.0]\n! Title: x\n")),
            ListError::Truncated,
        ),
        (Ok(status(404)), ListError::Status(404)),
        (Ok(status(304)), ListError::Status(304)),
        (
            Ok(ok(&good.as_bytes()[..good.len() / 2])),
            ListError::Truncated,
        ),
        (
            Ok(Response {
                expected_len: Some(good.len() as u64),
                ..ok(&good.as_bytes()[..good.len() - 5])
            }),
            ListError::Truncated,
        ),
        (
            Err("reset".to_owned()),
            ListError::Transport("reset".to_owned()),
        ),
    ];
    let mut now = 2 * DAY;
    for (answer, error) in cases {
        net.set("a", answer);
        let report = store.update(&net, at(now));
        assert_eq!(report.failed, [("a".to_owned(), error)]);
        assert!(report.changed.is_empty());
        assert_eq!(fs::read_to_string(dir.path().join("a.txt"))?, good);
        assert!(blocks(&load(&store), "a99.example.net"));
        now += DAY;
    }
    Ok(())
}

#[test]
fn one_failed_list_does_not_affect_others() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("b", &list("b", 3));
    let mut store = ListStore::open(dir.path(), vec![source("a"), source("b")])?;
    let report = store.update(&net, at(0));
    assert_eq!(report.changed, ["b"]);
    assert_eq!(report.failed.len(), 1);
    assert!(blocks(&load(&store), "b1.example.net"));
    Ok(())
}

#[test]
fn really_shortened_list_is_accepted_on_second_look() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("a", &list("a", 100));
    let mut store = ListStore::open(dir.path(), vec![source("a")])?;
    store.update(&net, at(0));

    net.text("a", &list("short", 20));
    let report = store.update(&net, at(2 * DAY));
    assert_eq!(report.failed, [("a".to_owned(), ListError::Truncated)]);
    // Другой короткий ответ доверия не добавляет.
    net.text("a", &list("other", 21));
    assert_eq!(store.update(&net, at(3 * DAY)).failed.len(), 1);
    assert_eq!(store.update(&net, at(4 * DAY)).changed, ["a"]);
    assert!(blocks(&load(&store), "other1.example.net"));
    Ok(())
}

#[test]
fn first_download_respects_minimum_size() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("a", &list("a", 49));
    let big = ListSource {
        min_rules: 50,
        ..source("a")
    };
    let mut store = ListStore::open(dir.path(), vec![big])?;
    assert_eq!(
        store.update(&net, at(0)).failed,
        [("a".to_owned(), ListError::Truncated)]
    );
    assert!(store.load_engine()?.is_none());
    Ok(())
}

#[test]
fn damaged_folder_recovers() -> TestResult {
    let dir = tempfile::tempdir()?;
    let net = Net::default();
    net.text("a", &list("a", 10));
    let open = || ListStore::open(dir.path(), vec![source("a")]);
    open()?.update(&net, at(0));

    // Потеряны сроки: список работает, но проверяется заново.
    fs::write(dir.path().join("state.json"), "{ broken")?;
    let store = open()?;
    assert!(blocks(&load(&store), "a1.example.net"));
    assert!(store.needs_update(at(1)));

    // Испорчен текст: не используется, после обновления восстановлен.
    open()?.update(&net, at(2));
    fs::write(dir.path().join("a.txt"), "<html>")?;
    let mut store = open()?;
    assert!(store.load_engine()?.is_none());
    store.update(&net, at(2 * DAY + 2));
    assert!(blocks(&load(&store), "a1.example.net"));

    // Текст удалён: скачивается, не дожидаясь срока.
    fs::remove_file(dir.path().join("a.txt"))?;
    assert!(store.needs_update(at(2 * DAY + 3)));
    Ok(())
}

#[test]
fn unsafe_and_repeated_ids_are_ignored() -> TestResult {
    let dir = tempfile::tempdir()?;
    let inner = dir.path().join("lists");
    let net = Net::default();
    for id in ["../evil", "a/b", "", "a.b"] {
        net.text(id, &list("x", 3));
    }
    net.text("a", &list("a", 3));
    let mut sources: Vec<_> = ["../evil", "a/b", "", "a.b"].map(source).into();
    sources.extend([source("a"), source("a")]);
    let mut store = ListStore::open(&inner, sources)?;
    store.update(&net, at(0));
    assert_eq!(net.take_asked(), 1);
    assert!(!Path::new(&dir.path().join("evil.txt")).exists());
    Ok(())
}

#[test]
fn default_lists_are_valid() {
    let lists = default_lists();
    let ids: Vec<&str> = lists.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["easylist", "easyprivacy", "ruadlist"]);
    assert!(lists.iter().all(|l| l.url.starts_with("https://")));
}
