//! Открытые вкладки Safari: `LastSession.plist` и `SafariTabs.db`.
//! Все образцы синтетические, настоящие файлы Safari тесты не трогают.

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::safari::{
    Plist, TabsDb, bplist, plist_session, plist_tab, plist_window, raw_bplist, text,
};
use common::{TestResult, write};
use encrypt_import::profiles::{Browser, discover_profiles};
use encrypt_import::{ImportError, ImportedSession, ImportedWindow, safari};

const CONTAINER: &str = "Containers/com.apple.Safari/Data/Library/Safari";

fn urls(window: &ImportedWindow) -> Vec<&str> {
    window.tabs.iter().map(|t| t.url.as_str()).collect()
}

/// Номера окон и вкладок согласованы с их местом в списках.
fn assert_consistent(session: &ImportedSession) {
    for (w, window) in session.windows.iter().enumerate() {
        assert!(!window.tabs.is_empty());
        assert!(window.selected_tab.is_none_or(|i| i < window.tabs.len()));
        for (i, tab) in window.tabs.iter().enumerate() {
            assert_eq!((tab.window, tab.index), (w, i));
            assert!(tab.group.is_none_or(|g| g < window.groups.len()));
        }
    }
}

// ---------- LastSession.plist ----------

#[test]
fn plist_windows_tabs_and_selection() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("LastSession.plist");
    let bytes = plist_session(vec![
        plist_window(
            false,
            2,
            vec![
                plist_tab("https://example.com/1", "One"),
                plist_tab("", "Start Page"),
                plist_tab("https://example.com/2", "Два"),
            ],
        ),
        plist_window(
            true,
            0,
            vec![plist_tab("https://secret.example/", "Private")],
        ),
        plist_window(false, 0, vec![plist_tab("about:blank", "")]),
        plist_window(false, 7, vec![plist_tab("https://example.org/", "Org")]),
    ]);
    write(&path, bytes)?;

    let session = safari::read_last_session(&path)?;
    assert_consistent(&session);
    assert_eq!(session.windows.len(), 2);
    assert_eq!(
        urls(&session.windows[0]),
        ["https://example.com/1", "https://example.com/2"]
    );
    assert_eq!(session.windows[0].tabs[1].title, "Два");
    // Номер активной вкладки пересчитан после отсева пустой.
    assert_eq!(session.windows[0].selected_tab, Some(1));
    // Номер вне списка — активная вкладка неизвестна.
    assert_eq!(session.windows[1].selected_tab, None);
    Ok(())
}

#[test]
fn plist_unknown_schema_is_an_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("LastSession.plist");
    let window = |w: Plist| {
        bplist(&Plist::Dict(vec![(
            "SessionWindows",
            Plist::Array(vec![w]),
        )]))
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("xml", b"<?xml version=\"1.0\"?><plist></plist>".to_vec()),
        ("root is array", bplist(&Plist::Array(vec![]))),
        (
            "no windows key",
            bplist(&Plist::Dict(vec![("A", Plist::Int(1))])),
        ),
        (
            "windows not array",
            bplist(&Plist::Dict(vec![("SessionWindows", Plist::Int(1))])),
        ),
        ("window not dict", window(Plist::Int(1))),
        (
            "no TabStates",
            window(Plist::Dict(vec![("Tabs", Plist::Int(1))])),
        ),
        (
            "tabs without TabURL",
            window(plist_window(
                false,
                0,
                vec![Plist::Dict(vec![("URL", text("https://example.com/"))])],
            )),
        ),
    ];
    for (name, bytes) in cases {
        write(&path, bytes)?;
        match safari::read_last_session(&path) {
            Err(ImportError::Format { .. }) => {}
            other => panic!("{name}: expected Format error, got {other:?}"),
        }
    }
    Ok(())
}

#[test]
fn plist_without_windows_is_an_empty_session() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("LastSession.plist");
    write(&path, plist_session(vec![]))?;
    assert_eq!(safari::read_last_session(&path)?.tab_count(), 0);
    Ok(())
}

#[test]
fn plist_bombs_and_cycles_are_rejected_quickly() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("LastSession.plist");
    let key = |s: &str| [&[0x50 | s.len() as u8][..], s.as_bytes()].concat();
    let long_key = |s: &str| [&[0x5f, 0x10, s.len() as u8][..], s.as_bytes()].concat();
    let array = |id: u16, n: usize| {
        let mut v = vec![0xaf, 0x12];
        v.extend_from_slice(&(n as u32).to_be_bytes());
        v.extend(std::iter::repeat_n(id.to_be_bytes(), n).flatten());
        v
    };
    // Одно окно и одна вкладка, на которые ссылаются по 60 000 раз.
    let bomb = raw_bplist(
        &[
            vec![0xd1, 0, 1, 0, 2],
            key("SessionWindows"),
            array(3, 60_000),
            vec![0xd1, 0, 4, 0, 5],
            key("TabStates"),
            array(6, 60_000),
            vec![0xd1, 0, 7, 0, 8],
            key("TabURL"),
            long_key("https://example.com/"),
        ],
        0,
    );
    // Словарь, вложенный сам в себя.
    let cycle = raw_bplist(&[vec![0xd1, 0, 1, 0, 0], key("SessionWindows")], 0);
    for bytes in [bomb, cycle] {
        write(&path, bytes)?;
        let started = std::time::Instant::now();
        let result = safari::read_last_session(&path);
        assert!(
            matches!(result, Err(ImportError::Format { .. })),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }
    Ok(())
}

// ---------- SafariTabs.db ----------

#[test]
fn db_windows_pinned_groups_and_selection() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("SafariTabs.db");
    let db = TabsDb::create(&path)?;
    db.tab(db.id_of("pinned")?, "https://pinned.example/", "Pin")?;
    db.tab(db.id_of("privatePinned")?, "https://secret.example/pin", "")?;
    db.tab(db.id_of("recentlyClosed")?, "https://closed.example/", "")?;

    let (w1, local1, private1) = db.window("one")?;
    db.tab(local1, "https://example.com/1", "One")?;
    db.tab(local1, "", "Start Page")?;
    let active = db.tab(local1, "https://example.com/2", "Два")?;
    db.tab(private1, "https://secret.example/", "Private")?;
    db.link(w1, local1, Some(active))?;
    // Строка с корнем: не группа (esaruoho/apple).
    db.link(w1, 0, None)?;

    let work = db.group("Work")?;
    let (w2, local2, _) = db.window("two")?;
    db.tab(local2, "https://example.org/", "Org")?;
    let first = db.tab(work, "https://work.example/1", "W1")?;
    db.tab(work, "https://work.example/2", "W2")?;
    // Избранное стартовой страницы группы — не вкладки.
    let favorites = db.folder(Some(work), "TopScopedBookmarkList", "fav", 0)?;
    db.tab(favorites, "https://favorite.example/", "Fav")?;
    // Группу видели оба окна, показывает второе.
    db.link(w1, work, None)?;
    db.link(w2, work, Some(first))?;
    db.show(w2, work)?;
    // Группа, которую сейчас не показывает ни одно окно.
    let idle = db.group("Idle")?;
    db.tab(idle, "https://idle.example/", "Idle")?;
    drop(db);

    let session = safari::read_tabs_db(&path)?;
    assert_consistent(&session);
    assert_eq!(session.windows.len(), 2);
    let [a, b] = [&session.windows[0], &session.windows[1]];
    assert_eq!(
        urls(a),
        [
            "https://pinned.example/",
            "https://example.com/1",
            "https://example.com/2",
            "https://idle.example/",
        ]
    );
    let pinned: Vec<bool> = a.tabs.iter().map(|t| t.pinned).collect();
    assert_eq!(pinned, [true, false, false, false]);
    assert_eq!(a.selected_tab, Some(2));
    assert_eq!(a.groups[0].title, "Idle");
    assert!(a.groups[0].collapsed);
    assert_eq!(a.tabs[3].group, Some(0));

    assert_eq!(
        urls(b),
        [
            "https://example.org/",
            "https://work.example/1",
            "https://work.example/2",
        ]
    );
    assert_eq!(b.selected_tab, Some(1));
    assert_eq!(b.groups[0].title, "Work");
    assert!(!b.groups[0].collapsed);
    assert_eq!(b.tabs[0].group, None);
    Ok(())
}

#[test]
fn db_skips_private_closed_and_deleted() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("SafariTabs.db");
    let db = TabsDb::create(&path)?;

    let (w, local, _) = db.window("open")?;
    db.tab(local, "https://example.com/", "Open")?;
    let deleted = db.tab(local, "https://deleted.example/", "")?;
    let closed_tab = db.tab(local, "https://closed-tab.example/", "")?;
    db.link(w, local, Some(deleted))?;
    db.conn
        .execute("UPDATE bookmarks SET deleted = 1 WHERE id = ?1", [deleted])?;
    db.conn.execute(
        "UPDATE bookmarks SET date_closed = 7.0 WHERE id = ?1",
        [closed_tab],
    )?;

    let (private_window, local, private) = db.window("private")?;
    db.tab(local, "https://secret.example/1", "")?;
    db.tab(private, "https://secret.example/2", "")?;
    db.show(private_window, private)?;

    for (name, sql) in [
        (
            "closed",
            "UPDATE windows SET date_closed = 7.0 WHERE id = ?1",
        ),
        (
            "old",
            "UPDATE windows SET is_last_session = 0 WHERE id = ?1",
        ),
    ] {
        let (id, local, _) = db.window(name)?;
        db.tab(local, "https://closed.example/", "")?;
        db.conn.execute(sql, [id])?;
    }
    // Приватная группа, на которую ссылается обычное окно.
    db.link(w, private, None)?;
    drop(db);

    let session = safari::read_tabs_db(&path)?;
    assert_consistent(&session);
    assert_eq!(session.windows.len(), 1);
    assert_eq!(urls(&session.windows[0]), ["https://example.com/"]);
    assert_eq!(session.windows[0].selected_tab, None);
    Ok(())
}

#[test]
fn db_profiles_have_their_own_groups_and_pinned_tabs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("SafariTabs.db");
    let db = TabsDb::with_profiles(&path)?;
    let profile = db.folder(Some(0), "Work", "PROFILE-1", 2)?;
    let pinned = db.folder(Some(profile), "pinned-PROFILE-1", "pinned-PROFILE-1", 0)?;
    db.tab(pinned, "https://pinned.example/", "Pin")?;
    let device = db.folder(Some(profile), "device", "device", 3)?;
    let unnamed = db.folder(Some(device), "Unnamed", "unnamed", 0)?;
    let tab = db.tab(unnamed, "https://example.com/", "Tab")?;
    let named = db.folder(Some(profile), "Plans", "plans", 0)?;
    db.tab(named, "https://plans.example/", "Plan")?;
    db.window("first")?;
    let (w, _, _) = db.window("second")?;
    db.conn.execute(
        "UPDATE windows SET active_profile_id = ?1, active_tab_group_id = ?2 WHERE id = ?3",
        [profile, unnamed, w],
    )?;
    db.conn.execute(
        "INSERT INTO windows_unnamed_tab_groups (tab_group_id, window_id) VALUES (?1, ?2)",
        [unnamed, w],
    )?;
    db.link(w, unnamed, Some(tab))?;
    db.link(w, named, None)?;
    drop(db);

    let session = safari::read_tabs_db(&path)?;
    assert_consistent(&session);
    assert_eq!(session.windows.len(), 1);
    let window = &session.windows[0];
    assert_eq!(
        urls(window),
        [
            "https://pinned.example/",
            "https://example.com/",
            "https://plans.example/",
        ]
    );
    assert!(window.tabs[0].pinned);
    assert_eq!(window.selected_tab, Some(1));
    // Сам профиль и папка устройства группами не считаются.
    let titles: Vec<&str> = window.groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, ["Plans"]);
    Ok(())
}

#[test]
fn db_groups_survive_without_open_windows() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("SafariTabs.db");
    let db = TabsDb::create(&path)?;
    let group = db.group("Trip")?;
    db.tab(group, "https://trip.example/", "Trip")?;
    drop(db);
    let session = safari::read_tabs_db(&path)?;
    assert_consistent(&session);
    assert_eq!(session.windows.len(), 1);
    assert_eq!(session.windows[0].groups[0].title, "Trip");
    Ok(())
}

#[test]
fn db_reads_the_wal_and_leaves_the_original_alone() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("SafariTabs.db");
    let db = TabsDb::create(&path)?;
    db.conn
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;")?;
    let (_, local, _) = db.window("one")?;
    db.tab(local, "https://wal.example/", "Wal")?;

    let before = fs::read(&path)?;
    let session = safari::read_tabs_db(&path)?;
    assert_eq!(urls(&session.windows[0]), ["https://wal.example/"]);
    assert_eq!(fs::read(&path)?, before);
    Ok(())
}

#[test]
fn db_unknown_schema_is_an_error() -> TestResult {
    let dir = tempfile::tempdir()?;
    let changes = [
        "DROP TABLE windows",
        "DROP TABLE bookmarks",
        "DROP TABLE windows_tab_groups",
        "ALTER TABLE windows RENAME COLUMN private_tab_group_id TO private_group",
        "ALTER TABLE windows RENAME COLUMN date_closed TO closed",
        "ALTER TABLE bookmarks RENAME COLUMN url TO address",
        // Вместо таблицы — бесконечный запрос.
        "DROP TABLE bookmarks; CREATE VIEW bookmarks AS WITH RECURSIVE c(id) AS
         (SELECT 1 UNION ALL SELECT id + 1 FROM c) SELECT id, 0 AS parent FROM c",
    ];
    for (i, sql) in changes.iter().enumerate() {
        let path = dir.path().join(format!("{i}.db"));
        TabsDb::create(&path)?.conn.execute_batch(sql)?;
        match safari::read_tabs_db(&path) {
            Err(ImportError::Format { .. }) => {}
            other => panic!("{sql}: expected Format error, got {other:?}"),
        }
    }
    let path = dir.path().join("text.db");
    write(&path, "not a database, just a text file of some length")?;
    let result = safari::read_tabs_db(&path);
    assert!(
        matches!(result, Err(ImportError::Database { .. })),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn db_values_of_wrong_type_are_skipped() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("SafariTabs.db");
    let db = TabsDb::create(&path)?;
    let (_, local, _) = db.window("one")?;
    db.tab(local, "https://example.com/", "Ok")?;
    let bad = db.tab(local, "x", "x")?;
    db.conn.execute(
        "UPDATE bookmarks SET url = x'FFFE00', title = 5 WHERE id = ?1",
        [bad],
    )?;
    db.conn
        .execute("UPDATE windows SET active_tab_group_id = 'junk'", [])?;
    drop(db);
    let session = safari::read_tabs_db(&path)?;
    assert_eq!(urls(&session.windows[0]), ["https://example.com/"]);
    Ok(())
}

// ---------- Испорченные копии ----------

/// Детерминированный генератор (xorshift64).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn damage(good: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut bytes = good.to_vec();
    for _ in 0..=rng.below(8) {
        let at = rng.below(bytes.len());
        bytes[at] = rng.below(256) as u8;
    }
    if rng.below(4) == 0 {
        bytes.truncate(rng.below(bytes.len()));
    }
    bytes
}

#[test]
fn damaged_copies_never_panic() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sample");
    let mut rng = Rng(0x5AFA_2115);

    let plist = plist_session(vec![plist_window(
        false,
        1,
        vec![
            plist_tab("https://example.com/1", "One"),
            plist_tab("https://example.com/2", "Два"),
        ],
    )]);
    for _ in 0..3000 {
        fs::write(&path, damage(&plist, &mut rng))?;
        if let Ok(session) = safari::read_last_session(&path) {
            assert_consistent(&session);
        }
    }

    let good = dir.path().join("good.db");
    let db = TabsDb::create(&good)?;
    let (w, local, _) = db.window("one")?;
    let tab = db.tab(local, "https://example.com/", "One")?;
    db.link(w, local, Some(tab))?;
    let group = db.group("Work")?;
    db.tab(group, "https://work.example/", "Work")?;
    drop(db);
    let good = fs::read(&good)?;
    for _ in 0..400 {
        fs::write(&path, damage(&good, &mut rng))?;
        if let Ok(session) = safari::read_tabs_db(&path) {
            assert_consistent(&session);
        }
    }
    Ok(())
}

// ---------- Поиск, свежесть и доступ ----------

fn set_age(path: &Path, secs: u64) -> TestResult {
    fs::File::options()
        .write(true)
        .open(path)?
        .set_modified(SystemTime::now() - Duration::from_secs(secs))?;
    Ok(())
}

fn sample_db(path: &Path, url: &str) -> TestResult {
    let db = TabsDb::create(path)?;
    let (_, local, _) = db.window("one")?;
    db.tab(local, url, "")?;
    Ok(())
}

fn sample_plist(path: &Path, url: &str) -> TestResult {
    let tabs = vec![plist_tab(url, "")];
    write(path, plist_session(vec![plist_window(false, 0, tabs)]))
}

#[test]
fn unused_safari_is_not_an_error() -> TestResult {
    let library = tempfile::tempdir()?;
    assert!(discover_profiles(Browser::Safari, library.path())?.is_empty());
    assert_eq!(safari::read_latest_session(library.path())?, None);
    fs::create_dir_all(library.path().join("Safari"))?;
    fs::create_dir_all(library.path().join(CONTAINER))?;
    assert!(discover_profiles(Browser::Safari, library.path())?.is_empty());
    assert_eq!(safari::read_latest_session(library.path())?, None);
    Ok(())
}

#[test]
fn newest_storage_wins() -> TestResult {
    let library = tempfile::tempdir()?;
    let db = library.path().join(CONTAINER).join("SafariTabs.db");
    let plist = library.path().join("Safari/LastSession.plist");
    sample_db(&db, "https://db.example/")?;
    sample_plist(&plist, "https://plist.example/")?;

    let found = discover_profiles(Browser::Safari, library.path())?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, library.path());
    assert!(found[0].is_default);

    let newest = || -> Result<String, Box<dyn std::error::Error>> {
        let session = safari::read_latest_session(&found[0].path)?.ok_or("no session")?;
        Ok(session.windows[0].tabs[0].url.clone())
    };
    set_age(&plist, 1000)?;
    assert_eq!(newest()?, "https://db.example/");
    set_age(&db, 2000)?;
    assert_eq!(newest()?, "https://plist.example/");

    // Незнакомая новая база не подменяется вкладками из старого файла.
    write(&db, "not a database, just a text file of some length")?;
    let result = safari::read_latest_session(library.path());
    assert!(
        matches!(result, Err(ImportError::Database { .. })),
        "{result:?}"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn missing_permission_is_a_separate_error() -> TestResult {
    use std::os::unix::fs::PermissionsExt;

    let library = tempfile::tempdir()?;
    let folder = library.path().join(CONTAINER);
    let db = folder.join("SafariTabs.db");
    sample_db(&db, "https://db.example/")?;
    // Старый файл доступен, но выдавать его вкладки за текущие нельзя.
    let plist = library.path().join("Safari/LastSession.plist");
    sample_plist(&plist, "https://old.example/")?;
    set_age(&plist, 1000)?;
    let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));

    mode(&db, 0o000)?;
    if fs::read(&db).is_ok() {
        return Ok(()); // root читает всё, проверять нечего
    }
    let unreadable = safari::read_latest_session(library.path());
    mode(&db, 0o600)?;

    mode(&folder, 0o000)?;
    let hidden = safari::read_latest_session(library.path());
    fs::remove_file(&plist)?;
    let undiscovered = discover_profiles(Browser::Safari, library.path());
    mode(&folder, 0o700)?;

    for result in [
        unreadable.map(|_| ()),
        hidden.map(|_| ()),
        undiscovered.map(|_| ()),
    ] {
        match result {
            Err(e @ ImportError::AccessDenied { .. }) => assert!(!e.is_not_found()),
            other => panic!("expected AccessDenied, got {other:?}"),
        }
    }
    Ok(())
}
