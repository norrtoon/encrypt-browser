//! Firefox: `places.sqlite` (закладки, история) и сессии mozLz4.

mod common;

use std::fs;
use std::time::{Duration, SystemTime};

use common::*;
use encrypt_import::firefox;
use encrypt_import::{BookmarkKind, ImportError, ImportedBookmark, SessionProblem};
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

// ---------- places.sqlite: закладки ----------

#[test]
fn bookmarks_tree_by_roots() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    sample_places(&path)?;

    let b = firefox::read_bookmarks(&path)?;

    // Панель: разделитель пропущен, порядок по position, вложенные папки.
    let titles: Vec<&str> = b.toolbar.iter().map(|x| x.title.as_str()).collect();
    assert_eq!(titles, ["Example", "Работа"]);
    assert_eq!(url_of(&b.toolbar[0]), Some("https://example.com/"));
    assert_eq!(b.toolbar[0].date_added, Some(unix_secs(JAN_2024)));
    let work = children(&b.toolbar[1]);
    assert_eq!(work.len(), 2);
    assert_eq!(work[0].title, "Глубже 🗂");
    assert_eq!(
        url_of(&children(&work[0])[0]),
        Some("https://docs.example.org/")
    );
    assert_eq!(work[1].title, "Почта ✉️");

    // Меню: place: пропущен, заголовок NULL -> "".
    assert_eq!(b.menu.len(), 1);
    assert_eq!(b.menu[0].title, "");
    assert_eq!(url_of(&b.menu[0]), Some("https://untitled.example.com/"));

    assert_eq!(b.other.len(), 1);
    assert_eq!(url_of(&b.other[0]), Some("https://unfiled.example.com/"));
    assert_eq!(b.mobile.len(), 1);
    assert_eq!(b.url_count(), 6);
    Ok(())
}

#[test]
fn bookmarks_position_order_not_insert_order() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    let p = Places::create(&path)?;
    p.bookmark(FX_TOOLBAR, 2, Some("third"), "https://example.com/3")?;
    p.bookmark(FX_TOOLBAR, 0, Some("first"), "https://example.com/1")?;
    p.bookmark(FX_TOOLBAR, 1, Some("second"), "https://example.com/2")?;
    drop(p);
    let b = firefox::read_bookmarks(&path)?;
    let titles: Vec<&str> = b.toolbar.iter().map(|x| x.title.as_str()).collect();
    assert_eq!(titles, ["first", "second", "third"]);
    Ok(())
}

#[test]
fn bookmarks_cycle_does_not_hang() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    let p = Places::create(&path)?;
    let a = p.folder(FX_TOOLBAR, 0, "a")?;
    let b = p.folder(a, 0, "b")?;
    // Повреждённая база: папка a стала дочерней для b (цикл a -> b -> a).
    p.conn
        .execute("UPDATE moz_bookmarks SET parent = ?1 WHERE id = ?2", [b, a])?;
    p.folder(FX_TOOLBAR, 1, "ok")?;
    drop(p);
    let res = firefox::read_bookmarks(&path)?;
    assert_eq!(res.toolbar.len(), 1);
    assert_eq!(res.toolbar[0].title, "ok");
    Ok(())
}

#[test]
fn bookmarks_empty_places() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    Places::create(&path)?;
    assert!(firefox::read_bookmarks(&path)?.is_empty());
    Ok(())
}

// ---------- places.sqlite: история ----------

#[test]
fn history_counts_visits_and_skips_internal() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    sample_places(&path)?;

    let h = firefox::read_history(&path)?;
    let urls: Vec<&str> = h.iter().map(|e| e.url.as_str()).collect();
    // Закладки без визитов в историю не попадают; about: и скрытые пропущены.
    assert_eq!(
        urls,
        ["https://example.org/b", "https://example.com/history"]
    );
    assert_eq!(h[0].title, "");
    assert_eq!(h[0].visit_count, 1);
    assert_eq!(h[1].title, "История — Пример 🕰");
    assert_eq!(h[1].visit_count, 3);
    assert_eq!(h[1].last_visit, Some(unix_secs(JAN_2024 + 100)));
    Ok(())
}

#[test]
fn history_empty_places() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    Places::create(&path)?;
    assert!(firefox::read_history(&path)?.is_empty());
    Ok(())
}

#[test]
fn places_garbage_or_wrong_schema_is_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    let garbage = dir.path().join("garbage.sqlite");
    write(&garbage, b"SQLite format 2\0 but not really".repeat(200))?;
    let err = firefox::read_bookmarks(&garbage).expect_err("garbage");
    assert!(matches!(err, ImportError::Database { .. }), "{err:?}");
    let err = firefox::read_history(&garbage).expect_err("garbage");
    assert!(matches!(err, ImportError::Database { .. }), "{err:?}");

    let other = dir.path().join("other.sqlite");
    Connection::open(&other)?.execute_batch("CREATE TABLE moz_places (id INTEGER);")?;
    assert!(matches!(
        firefox::read_history(&other),
        Err(ImportError::Database { .. })
    ));
    assert!(matches!(
        firefox::read_bookmarks(&other),
        Err(ImportError::Database { .. })
    ));
    Ok(())
}

#[test]
fn places_read_from_wal_and_original_untouched() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("places.sqlite");
    let writer = Connection::open(&path)?;
    writer.pragma_update(None, "journal_mode", "WAL")?;
    writer.pragma_update(None, "wal_autocheckpoint", 0)?;
    drop(writer);
    let p = sample_places(&path)?;
    p.conn.pragma_update(None, "wal_autocheckpoint", 0)?;
    p.bookmark(FX_TOOLBAR, 9, Some("fresh"), "https://fresh.example.com/")?;
    let wal_before = fs::read(dir.path().join("places.sqlite-wal"))?;
    let main_before = fs::read(&path)?;

    let b = firefox::read_bookmarks(&path)?;
    assert!(b.toolbar.iter().any(|x| x.title == "fresh"));

    assert_eq!(fs::read(&path)?, main_before);
    assert_eq!(fs::read(dir.path().join("places.sqlite-wal"))?, wal_before);
    drop(p);
    Ok(())
}

// ---------- Сессии (mozLz4) ----------

#[test]
fn session_windows_tabs_and_pinned() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sessionstore.jsonlz4");
    write(&path, mozlz4(sample_session_json().to_string().as_bytes()))?;

    let s = firefox::read_session(&path)?;

    // Окно 2 (только about:blank) выброшено, закрытые окна не импортируются.
    assert_eq!(s.windows.len(), 2);
    assert_eq!(s.tab_count(), 3);

    let w0 = &s.windows[0];
    assert_eq!(w0.tabs.len(), 2, "about:newtab пропущен");
    assert_eq!(w0.tabs[0].url, "https://mail.example.org/");
    assert_eq!(w0.tabs[0].title, "Почта ✉️");
    assert!(w0.tabs[0].pinned);
    // index = 2 -> вторая запись истории вкладки.
    assert_eq!(w0.tabs[1].url, "https://example.com/page2");
    assert_eq!(w0.tabs[1].title, "Страница 2 🚀");
    assert!(!w0.tabs[1].pinned);
    // selected = 3 (1-based, с учётом пропущенной about:newtab) -> вторая из оставшихся.
    assert_eq!(w0.selected_tab, Some(1));
    for (i, t) in w0.tabs.iter().enumerate() {
        assert_eq!(t.window, 0);
        assert_eq!(t.index, i);
    }

    let w1 = &s.windows[1];
    assert_eq!(w1.tabs[0].url, "https://example.net/");
    assert_eq!(w1.tabs[0].window, 1);
    assert_eq!(w1.selected_tab, Some(0));
    Ok(())
}

#[test]
fn session_index_out_of_range_or_missing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("recovery.jsonlz4");
    let json = serde_json::json!({ "windows": [ { "tabs": [
        { "index": 99, "entries": [ {"url": "https://example.com/a"}, {"url": "https://example.com/b"} ] },
        { "entries": [ {"url": "https://example.com/c"}, {"url": "https://example.com/d"} ] },
        { "index": 0, "entries": [ {"url": "https://example.com/e"}, {"url": "https://example.com/f"} ] },
        { "index": 1, "entries": [] },
        { "index": 1 },
        { "index": "x", "entries": [ {"title": "no url"} ] }
    ] } ] });
    write(&path, mozlz4(json.to_string().as_bytes()))?;
    let s = firefox::read_session(&path)?;
    let urls: Vec<&str> = s.windows[0].tabs.iter().map(|t| t.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://example.com/b",
            "https://example.com/d",
            "https://example.com/e"
        ]
    );
    assert_eq!(s.windows[0].selected_tab, None);
    Ok(())
}

#[test]
fn session_empty_json_is_empty_session() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sessionstore.jsonlz4");
    write(&path, mozlz4(b"{}"))?;
    assert_eq!(firefox::read_session(&path)?.tab_count(), 0);
    write(&path, mozlz4(br#"{"windows":[]}"#))?;
    assert!(firefox::read_session(&path)?.windows.is_empty());
    Ok(())
}

#[test]
fn session_corrupt_files_are_format_errors() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sessionstore.jsonlz4");
    let good = mozlz4(sample_session_json().to_string().as_bytes());

    let mut huge_size = b"mozLz40\0".to_vec();
    huge_size.extend_from_slice(&u32::MAX.to_le_bytes());
    huge_size.extend_from_slice(&[0x10, b'a']);

    let mut wrong_size = b"mozLz40\0".to_vec();
    wrong_size.extend_from_slice(&1000_u32.to_le_bytes());
    wrong_size.extend_from_slice(&lz4_flex::block::compress(b"{}"));

    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("short magic", b"mozLz4".to_vec()),
        ("bad magic", {
            let mut v = good.clone();
            v[0] = b'X';
            v
        }),
        ("plain json", sample_session_json().to_string().into_bytes()),
        ("magic only", b"mozLz40\0".to_vec()),
        ("magic + partial size", b"mozLz40\0\x10\x00".to_vec()),
        ("truncated block", good[..good.len() / 2].to_vec()),
        ("huge declared size", huge_size),
        ("wrong declared size", wrong_size),
        ("lz4 of non-json", mozlz4(b"definitely not json")),
        ("lz4 of json array", mozlz4(b"[1,2]")),
        ("windows not array", mozlz4(br#"{"windows": 5}"#)),
    ];
    for (name, bytes) in cases {
        write(&path, &bytes)?;
        match firefox::read_session(&path) {
            Err(ImportError::Format { .. }) => {}
            other => panic!("{name}: expected Format error, got {other:?}"),
        }
    }
    Ok(())
}

#[test]
fn find_session_file_prefers_newest() -> TestResult {
    let dir = tempfile::tempdir()?;
    assert_eq!(firefox::find_session_file(dir.path()), None);

    let main = dir.path().join("sessionstore.jsonlz4");
    write(&main, mozlz4(b"{}"))?;
    assert_eq!(firefox::find_session_file(dir.path()), Some(main.clone()));

    let recovery = dir
        .path()
        .join("sessionstore-backups")
        .join("recovery.jsonlz4");
    write(&recovery, mozlz4(b"{}"))?;
    let old = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&main)?
        .set_modified(old)?;
    assert_eq!(
        firefox::find_session_file(dir.path()),
        Some(recovery.clone())
    );

    fs::File::options()
        .write(true)
        .open(&recovery)?
        .set_modified(old - Duration::from_secs(3600))?;
    assert_eq!(firefox::find_session_file(dir.path()), Some(main));
    Ok(())
}

// ---------- Профиль ----------

#[test]
fn import_empty_profile() -> TestResult {
    let dir = tempfile::tempdir()?;
    let data = firefox::import_profile(dir.path())?;
    assert!(data.bookmarks.is_empty());
    assert!(data.history.is_empty());
    assert!(data.session.is_none());
    Ok(())
}

#[test]
fn import_full_profile() -> TestResult {
    let dir = tempfile::tempdir()?;
    sample_places(&dir.path().join("places.sqlite"))?;
    write(
        &dir.path()
            .join("sessionstore-backups")
            .join("recovery.jsonlz4"),
        mozlz4(sample_session_json().to_string().as_bytes()),
    )?;
    let data = firefox::import_profile(dir.path())?;
    assert_eq!(data.bookmarks.url_count(), 6);
    assert_eq!(data.history.len(), 2);
    assert_eq!(data.session.map(|s| s.tab_count()), Some(3));
    Ok(())
}

#[test]
fn corrupt_session_does_not_cancel_bookmarks_and_history() -> TestResult {
    let dir = tempfile::tempdir()?;
    sample_places(&dir.path().join("places.sqlite"))?;
    write(&dir.path().join("sessionstore.jsonlz4"), b"garbage")?;
    let data = firefox::import_profile(dir.path())?;
    assert_eq!(data.bookmarks.url_count(), 6);
    assert_eq!(data.history.len(), 2);
    assert_eq!(data.session, None);
    assert!(
        matches!(data.session_problem, Some(SessionProblem::Unreadable(ref m)) if m.contains("sessionstore.jsonlz4")),
        "{:?}",
        data.session_problem
    );
    Ok(())
}

#[test]
fn corrupt_session_falls_back_to_next_file() -> TestResult {
    let good = mozlz4(sample_session_json().to_string().as_bytes());
    let at = |secs| SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
    // Свежий файл повреждён, рядом лежит любой из запасных.
    for spare in [
        "sessionstore.jsonlz4",
        "sessionstore-backups/recovery.baklz4",
        "sessionstore-backups/previous.jsonlz4",
    ] {
        let dir = tempfile::tempdir()?;
        let newest = dir.path().join("sessionstore-backups/recovery.jsonlz4");
        write(&newest, &good[..good.len() / 2])?;
        fs::File::options()
            .write(true)
            .open(&newest)?
            .set_modified(at(2_000_000))?;
        let spare = dir.path().join(spare);
        write(&spare, &good)?;
        fs::File::options()
            .write(true)
            .open(&spare)?
            .set_modified(at(1_000_000))?;

        let data = firefox::import_profile(dir.path())?;
        assert_eq!(data.session.map(|s| s.tab_count()), Some(3), "{spare:?}");
        assert_eq!(data.session_problem, None);

        // Повреждены оба: причина от самого свежего.
        write(&spare, b"garbage")?;
        fs::File::options()
            .write(true)
            .open(&spare)?
            .set_modified(at(1_000_000))?;
        let err = firefox::read_latest_session(dir.path()).expect_err("both corrupt");
        assert_eq!(err.path(), newest);
    }
    Ok(())
}
