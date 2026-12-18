//! Chrome / Edge / Brave: `Bookmarks` (JSON) и `History` (SQLite).

mod common;

use std::fs;

use common::*;
use encrypt_import::chromium;
use encrypt_import::{BookmarkKind, ImportError, ImportedBookmark};
use rusqlite::Connection;

fn url_of(b: &ImportedBookmark) -> Option<&str> {
    match &b.kind {
        BookmarkKind::Url(u) => Some(u),
        BookmarkKind::Folder(_) => None,
    }
}

fn children(b: &ImportedBookmark) -> &[ImportedBookmark] {
    match &b.kind {
        BookmarkKind::Folder(c) => c,
        BookmarkKind::Url(_) => &[],
    }
}

// ---------- Bookmarks ----------

#[test]
fn bookmarks_tree_with_nested_folders_and_unicode() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Bookmarks");
    write(&path, sample_chrome_bookmarks_json())?;

    let b = chromium::read_bookmarks(&path)?;

    // Панель: chrome:// пропущен, папка «Работа» с вложенной папкой.
    let titles: Vec<&str> = b.toolbar.iter().map(|x| x.title.as_str()).collect();
    assert_eq!(titles, ["Example", "Работа"]);
    assert_eq!(url_of(&b.toolbar[0]), Some("https://example.com/"));
    assert_eq!(b.toolbar[0].date_added, Some(unix_secs(JAN_2024)));

    let work = children(&b.toolbar[1]);
    assert_eq!(work.len(), 2);
    assert_eq!(work[0].title, "Глубже 🗂");
    let deep = children(&work[0]);
    assert_eq!(deep.len(), 1);
    assert_eq!(url_of(&deep[0]), Some("https://docs.example.org/"));
    assert_eq!(deep[0].date_added, None);
    assert_eq!(work[1].title, "Почта ✉️");
    assert_eq!(work[1].date_added, None, "date_added \"0\" = неизвестно");

    // Букмарклет — не служебный URL, сохраняется.
    assert_eq!(b.other.len(), 1);
    assert_eq!(url_of(&b.other[0]), Some("javascript:alert(1)"));

    assert_eq!(b.mobile.len(), 1);
    assert!(b.menu.is_empty(), "у Chrome нет меню закладок");
    assert_eq!(b.url_count(), 5);
    Ok(())
}

#[test]
fn bookmarks_with_empty_roots() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Bookmarks");
    write(
        &path,
        r#"{"roots":{"bookmark_bar":{"type":"folder","children":[]},"other":{"type":"folder"}},"version":1}"#,
    )?;
    let b = chromium::read_bookmarks(&path)?;
    assert!(b.is_empty());
    Ok(())
}

#[test]
fn bookmarks_corrupt_files_are_errors_not_panics() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Bookmarks");
    let full = sample_chrome_bookmarks_json();
    let cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"{ not json".to_vec(),
        full.as_bytes()[..full.len() / 2].to_vec(),
        br#"{"version":1}"#.to_vec(),
        br#"{"roots":[]}"#.to_vec(),
        br#"[1,2,3]"#.to_vec(),
        vec![0xff, 0xfe, 0x00, 0x01],
    ];
    for case in cases {
        write(&path, &case)?;
        let err = chromium::read_bookmarks(&path).expect_err("corrupt Bookmarks must fail");
        assert!(matches!(err, ImportError::Format { .. }), "{err:?}");
    }
    Ok(())
}

#[test]
fn bookmarks_tolerate_odd_nodes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Bookmarks");
    write(
        &path,
        r#"{"roots":{"bookmark_bar":{"type":"folder","children":[
            {"type":"url","name":"no url"},
            {"type":"url","name":"empty","url":""},
            {"type":"weird","name":"?"},
            42,
            {"type":"url","url":"https://example.com/x","date_added":"garbage"},
            {"type":"folder","name":"no children"}
        ]}}}"#,
    )?;
    let b = chromium::read_bookmarks(&path)?;
    assert_eq!(b.toolbar.len(), 2);
    assert_eq!(b.toolbar[0].title, "");
    assert_eq!(b.toolbar[0].date_added, None);
    assert!(children(&b.toolbar[1]).is_empty());
    Ok(())
}

#[test]
fn bookmarks_missing_file_is_io_error() {
    let err = chromium::read_bookmarks(std::path::Path::new("/nonexistent/Bookmarks"))
        .expect_err("missing file");
    assert!(err.is_not_found(), "{err:?}");
}

#[test]
fn bookmarks_deep_nesting_does_not_overflow() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Bookmarks");
    let mut node = r#"{"type":"url","name":"leaf","url":"https://example.com/leaf"}"#.to_owned();
    for _ in 0..100 {
        node = format!(r#"{{"type":"folder","name":"f","children":[{node}]}}"#);
    }
    write(&path, format!(r#"{{"roots":{{"bookmark_bar":{node}}}}}"#))?;
    // serde_json ограничивает глубину рекурсии: ошибка формата допустима, паника — нет.
    let _ = chromium::read_bookmarks(&path);
    Ok(())
}

// ---------- History ----------

#[test]
fn history_normal_case() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("History");
    chrome_history(&path, &sample_chrome_urls())?;

    let h = chromium::read_history(&path)?;

    let urls: Vec<&str> = h.iter().map(|e| e.url.as_str()).collect();
    // По убыванию времени визита, без chrome:// и скрытых.
    assert_eq!(
        urls,
        [
            "https://example.org/новости",
            "https://example.com/",
            "https://example.net/no-title"
        ]
    );
    assert_eq!(h[0].title, "Новости 📰 — Пример");
    assert_eq!(h[0].visit_count, 2);
    assert_eq!(h[0].last_visit, Some(unix_secs(JAN_2024 + 3600)));
    assert_eq!(h[1].visit_count, 5);
    assert_eq!(h[2].title, "", "NULL title -> пустая строка");
    Ok(())
}

#[test]
fn history_empty_database() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("History");
    chrome_history(&path, &[])?;
    assert!(chromium::read_history(&path)?.is_empty());
    Ok(())
}

#[test]
fn history_garbage_or_wrong_schema_is_error() -> TestResult {
    let dir = tempfile::tempdir()?;

    let garbage = dir.path().join("Garbage");
    write(
        &garbage,
        b"this is definitely not an SQLite database, just text".repeat(100),
    )?;
    let err = chromium::read_history(&garbage).expect_err("garbage");
    assert!(matches!(err, ImportError::Database { .. }), "{err:?}");

    let empty_file = dir.path().join("Empty");
    write(&empty_file, b"")?;
    let err = chromium::read_history(&empty_file).expect_err("no tables");
    assert!(matches!(err, ImportError::Database { .. }), "{err:?}");

    let other = dir.path().join("Other");
    Connection::open(&other)?.execute_batch("CREATE TABLE foo (x INTEGER);")?;
    let err = chromium::read_history(&other).expect_err("wrong schema");
    assert!(matches!(err, ImportError::Database { .. }), "{err:?}");

    let err = chromium::read_history(&dir.path().join("missing")).expect_err("missing");
    assert!(err.is_not_found(), "{err:?}");
    Ok(())
}

#[test]
fn history_truncated_file_is_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("History");
    let rows: Vec<ChromeUrl<'_>> = (0..2000)
        .map(|_| ChromeUrl {
            url: "https://example.com/long/path/to/fill/pages",
            title: Some("filler"),
            visit_count: 0,
            last_visit_unix: JAN_2024,
            hidden: false,
        })
        .collect();
    chrome_history(&path, &rows)?;
    let bytes = fs::read(&path)?;
    write(&path, &bytes[..bytes.len() / 3])?;
    let err = chromium::read_history(&path).expect_err("truncated");
    assert!(matches!(err, ImportError::Database { .. }), "{err:?}");
    Ok(())
}

#[test]
fn history_reads_data_still_in_wal() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("History");
    // Браузер держит базу открытой в режиме WAL, свежие записи ещё не в основном файле.
    let writer = Connection::open(&path)?;
    writer.pragma_update(None, "journal_mode", "WAL")?;
    writer.pragma_update(None, "wal_autocheckpoint", 0)?;
    writer.execute_batch(CHROME_HISTORY_SCHEMA)?;
    insert_chrome_urls(&writer, &sample_chrome_urls())?;
    assert!(dir.path().join("History-wal").exists());

    let h = chromium::read_history(&path)?;
    assert_eq!(h.len(), 3);
    drop(writer);
    Ok(())
}

#[test]
fn history_does_not_modify_original() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("History");
    chrome_history(&path, &sample_chrome_urls())?;
    let before = fs::read(&path)?;
    let entries_before: Vec<_> = fs::read_dir(dir.path())?.collect();

    chromium::read_history(&path)?;

    assert_eq!(fs::read(&path)?, before);
    let entries_after: Vec<_> = fs::read_dir(dir.path())?.collect();
    assert_eq!(
        entries_before.len(),
        entries_after.len(),
        "no -wal/-shm/-journal left next to original"
    );
    Ok(())
}

// ---------- Profile ----------

#[test]
fn import_empty_profile() -> TestResult {
    let dir = tempfile::tempdir()?;
    let data = chromium::import_profile(dir.path())?;
    assert!(data.bookmarks.is_empty());
    assert!(data.history.is_empty());
    assert!(data.session.is_none());
    Ok(())
}

#[test]
fn import_full_profile() -> TestResult {
    let dir = tempfile::tempdir()?;
    write(
        &dir.path().join("Bookmarks"),
        sample_chrome_bookmarks_json(),
    )?;
    chrome_history(&dir.path().join("History"), &sample_chrome_urls())?;
    let data = chromium::import_profile(dir.path())?;
    assert_eq!(data.bookmarks.url_count(), 5);
    assert_eq!(data.history.len(), 3);
    Ok(())
}

#[test]
fn import_profile_with_corrupt_file_is_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    write(&dir.path().join("Bookmarks"), "{ broken")?;
    assert!(chromium::import_profile(dir.path()).is_err());
    Ok(())
}
