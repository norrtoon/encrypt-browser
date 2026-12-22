//! Chrome / Edge / Brave: открытые вкладки из `Sessions/Session_*` (SNSS).

mod common;

use std::fs;
use std::path::Path;

use common::snss::*;
use common::*;
use encrypt_import::chromium::{read_latest_session, read_session};
use encrypt_import::{
    ImportError, ImportedSession, ImportedWindow, SessionProblem, TabGroupColor, chromium,
};

const A: Nav<'static> = ("https://example.com/a", "A");
const B: Nav<'static> = ("https://example.com/b", "B");
const C: Nav<'static> = ("https://example.com/c", "C");

fn parse_bytes(bytes: &[u8]) -> Result<ImportedSession, ImportError> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("Session_1");
    fs::write(&path, bytes).expect("write sample");
    read_session(&path)
}

fn parse(s: Snss) -> Result<ImportedSession, ImportError> {
    parse_bytes(&s.0)
}

fn urls(w: &ImportedWindow) -> Vec<&str> {
    w.tabs.iter().map(|t| t.url.as_str()).collect()
}

fn one_window() -> Snss {
    Snss::new().window(1, WINDOW_NORMAL)
}

fn save(profile: &Path, folder: &str, time: i64, s: &Snss) -> TestResult {
    write(&profile.join(folder).join(format!("Session_{time}")), &s.0)
}

fn single(url: &str) -> Snss {
    one_window().tab(1, 11, 0, (url, "")).marker()
}

fn first_url(s: Option<ImportedSession>) -> Option<String> {
    Some(s?.windows.first()?.tabs.first()?.url.clone())
}

// ---------- Содержимое ----------

#[test]
fn windows_tabs_order_active_pinned_and_group() -> TestResult {
    let s = parse(sample_session())?;
    assert_eq!(s.windows.len(), 2, "закрытое окно не попадает");
    assert_eq!(s.tab_count(), 4);

    let w = &s.windows[0];
    assert_eq!(
        urls(w),
        [
            "https://example.net/pinned",
            "https://example.com/",
            "https://example.org/1"
        ]
    );
    assert_eq!(w.tabs[1].title, "Пример 🚀");
    assert_eq!(w.tabs[2].title, "Один", "текущая запись, а не последняя");
    let pinned: Vec<bool> = w.tabs.iter().map(|t| t.pinned).collect();
    assert_eq!(pinned, [true, false, false]);
    // chrome://settings перед активной вкладкой отброшена, номер сдвинулся.
    assert_eq!(w.selected_tab, Some(2));
    for (wi, w) in s.windows.iter().enumerate() {
        for (i, t) in w.tabs.iter().enumerate() {
            assert_eq!((t.window, t.index), (wi, i));
        }
    }

    assert_eq!(w.groups.len(), 1);
    assert_eq!(w.groups[0].title, "Группа");
    assert_eq!(w.groups[0].color, Some(TabGroupColor::Cyan));
    assert!(w.groups[0].collapsed);
    let groups: Vec<_> = w.tabs.iter().map(|t| t.group).collect();
    assert_eq!(groups, [None, None, Some(0)]);

    assert_eq!(urls(&s.windows[1]), ["https://example.com/w2"]);
    assert_eq!(s.windows[1].selected_tab, Some(0));
    assert!(s.windows[1].groups.is_empty());
    Ok(())
}

#[test]
fn later_commands_override_earlier_ones() -> TestResult {
    let s = parse(
        one_window()
            .window(2, WINDOW_NORMAL)
            .tab(1, 11, 0, A)
            .tab(1, 12, 1, B)
            .tab(2, 21, 0, C)
            .pin(11, true)
            .group(12, Some((1, 1)))
            .marker()
            // Переставили, открепили, перешли на новую страницу, перенесли в окно 2.
            .ints(2, &[11, 1])
            .ints(2, &[12, 0])
            .pin(11, false)
            .group(12, None)
            .nav(11, 0, ("https://example.com/new", "New"))
            .place(2, 21, 1)
            .place(2, 12, 0),
    )?;
    assert_eq!(urls(&s.windows[0]), ["https://example.com/new"]);
    assert!(!s.windows[0].tabs[0].pinned);
    assert_eq!(
        urls(&s.windows[1]),
        ["https://example.com/b", "https://example.com/c"]
    );
    assert_eq!(s.windows[1].tabs[0].group, None);
    Ok(())
}

#[test]
fn active_tab_is_matched_by_visual_index() -> TestResult {
    // После закрытия вкладок в номерах бывают пропуски.
    let s = parse(
        one_window()
            .tab(1, 11, 2, A)
            .tab(1, 12, 5, B)
            .select_tab(1, 5)
            .marker(),
    )?;
    assert_eq!(s.windows[0].selected_tab, Some(1));

    // Неизвестный номер: как в Chrome, первая вкладка.
    let s = parse(one_window().tab(1, 11, 0, A).select_tab(1, 9).marker())?;
    assert_eq!(s.windows[0].selected_tab, Some(0));

    // Активная вкладка служебная: активной среди перенесённых нет.
    let s = parse(
        one_window()
            .tab(1, 11, 0, A)
            .tab(1, 12, 1, ("chrome://newtab/", "Новая вкладка"))
            .select_tab(1, 1)
            .marker(),
    )?;
    assert_eq!(s.windows[0].selected_tab, None);
    Ok(())
}

#[test]
fn current_navigation_follows_history_pruning() -> TestResult {
    let nav = |i: i32| (format!("https://example.com/{i}"), format!("T{i}"));
    let history = |current: i32| {
        let mut s = one_window().place(1, 11, 0);
        for i in 0..5 {
            let (u, t) = nav(i);
            s = s.nav(11, i, (&u, &t));
        }
        s.select_nav(11, current).marker()
    };
    let current =
        |s: Snss| -> Result<String, ImportError> { Ok(parse(s)?.windows[0].tabs[0].url.clone()) };

    assert_eq!(current(history(2))?, "https://example.com/2");
    // Номер больше последнего: последняя запись.
    assert_eq!(current(history(99))?, "https://example.com/4");
    // Обрезка сзади (5) и спереди (11).
    assert_eq!(
        current(history(4).ints(5, &[11, 3]))?,
        "https://example.com/2"
    );
    assert_eq!(
        current(history(3).ints(11, &[11, 2]))?,
        "https://example.com/3"
    );
    // Обрезка середины (24): до текущей, вместе с текущей, после текущей.
    assert_eq!(
        current(history(4).ints(24, &[11, 1, 2]))?,
        "https://example.com/4"
    );
    assert_eq!(
        current(history(2).ints(24, &[11, 1, 2]))?,
        "https://example.com/0"
    );
    assert_eq!(
        current(history(1).ints(24, &[11, 3, 1]))?,
        "https://example.com/1"
    );
    // Крайние значения не переполняются.
    assert_eq!(
        current(history(1).ints(24, &[11, i32::MAX, i32::MAX]))?,
        "https://example.com/1"
    );
    Ok(())
}

#[test]
fn only_normal_windows_with_tabs_are_imported() -> TestResult {
    let s = parse(
        Snss::new()
            .window(1, WINDOW_POPUP)
            .tab(1, 11, 0, A)
            // Тип окна неизвестен: Chrome такое окно тоже не восстанавливает.
            .tab(2, 21, 0, B)
            .window(3, WINDOW_NORMAL)
            .window(4, WINDOW_NORMAL)
            .place(4, 41, 0)
            .window(5, WINDOW_NORMAL)
            .tab(5, 51, 0, C)
            .marker(),
    )?;
    assert_eq!(s.windows.len(), 1);
    assert_eq!(urls(&s.windows[0]), ["https://example.com/c"]);
    assert_eq!(s.windows[0].tabs[0].window, 0);
    Ok(())
}

#[test]
fn unknown_commands_are_skipped() -> TestResult {
    let s = parse(
        one_window()
            .command(200, b"future")
            .tab(1, 11, 0, A)
            .marker()
            .command(77, &[])
            .tab(1, 12, 1, B),
    )?;
    assert_eq!(s.tab_count(), 2);
    Ok(())
}

#[test]
fn group_without_metadata_and_unknown_color() -> TestResult {
    let s = parse(
        one_window()
            .tab(1, 11, 0, A)
            .group(11, Some((1, 2)))
            .tab(1, 12, 1, B)
            .group(12, Some((3, 4)))
            .group_data((3, 4), "", 1000, false)
            // Группа без вкладок не попадает.
            .group_data((5, 6), "Пустая", 1, false)
            .marker(),
    )?;
    let g = &s.windows[0].groups;
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].title.as_str(), g[0].color), ("", None));
    assert_eq!(g[1].color, None);
    Ok(())
}

#[test]
fn all_tabs_closed_is_empty_session() -> TestResult {
    let s = parse(one_window().tab(1, 11, 0, A).marker().close_window(1))?;
    assert_eq!(s, ImportedSession::default());
    Ok(())
}

// ---------- Повреждения и версии ----------

#[test]
fn truncated_last_command_is_not_an_error() -> TestResult {
    let start = sample_session().0;
    let full = Snss(start.clone()).tab(2, 22, 1, A).0;
    let expected = parse_bytes(&start)?;
    // Команда place(): 11 байт. Оборвана на любом байте — вкладки нет, ошибки нет.
    for cut in start.len()..start.len() + 11 {
        assert_eq!(parse_bytes(&full[..cut])?, expected, "cut {cut}");
    }
    assert_eq!(parse_bytes(&full)?.tab_count(), 5);
    Ok(())
}

#[test]
fn encrypted_versions_are_a_clear_error() {
    for version in [2, 4, 5] {
        let err = parse(Snss::with_version(version).marker()).expect_err("encrypted");
        assert!(
            matches!(err, ImportError::Encrypted { .. }),
            "{version}: {err:?}"
        );
        assert!(err.to_string().contains("encrypted"), "{err}");
    }
}

#[test]
fn unsupported_or_damaged_files_are_format_errors() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("short header", b"SNSS\x03".to_vec()),
        ("signature", b"SSNS\x03\0\0\0".to_vec()),
        ("version 1", Snss::with_version(1).marker().0),
        ("version 6", Snss::with_version(6).marker().0),
        ("negative version", Snss::with_version(-1).marker().0),
        ("no marker", one_window().tab(1, 11, 0, A).0),
        ("zero size", {
            let mut b = one_window().0;
            b.extend([0, 0, 0, 0]);
            b
        }),
        ("bad payload before any tab", {
            Snss::new().marker().ints(9, &[1]).tab(1, 11, 0, A).0
        }),
    ];
    for (name, bytes) in cases {
        let err = parse_bytes(&bytes).expect_err(name);
        assert!(matches!(err, ImportError::Format { .. }), "{name}: {err:?}");
    }
}

#[test]
fn damage_after_tabs_keeps_what_was_read() -> TestResult {
    // Chrome поступает так же: останавливается и восстанавливает прочитанное.
    let good = one_window().tab(1, 11, 0, A).marker();
    let bad_pickles = [
        // Длина строки больше содержимого, отрицательная, размер pickle больше команды.
        Pickle::default().i32(11).i32(0).i32(i32::MAX).finish(),
        Pickle::default().i32(11).i32(0).i32(-1).finish(),
        vec![0xff, 0xff, 0xff, 0x7f, 1, 0, 0, 0],
        vec![1],
    ];
    for body in bad_pickles {
        let s = parse(good.clone().command(6, &body).tab(1, 12, 1, B))?;
        assert_eq!(urls(&s.windows[0]), ["https://example.com/a"]);
    }
    Ok(())
}

#[test]
fn random_corruption_never_panics() {
    // Детерминированный xorshift: падение воспроизводится по номеру прохода.
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % (bound as u64)).unwrap_or(0)
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("Session_1");
    let sample = sample_session().0;
    let mut readable = 0;
    for _ in 0..20_000 {
        let mut b = sample.clone();
        for _ in 0..=next(6) {
            let at = next(b.len());
            match next(5) {
                0 => b[at] = u8::try_from(next(256)).unwrap_or(0),
                1 => b[at] ^= 1 << next(8),
                2 => b[at] = [0x00, 0xff, 0x7f, 0x80][next(4)],
                3 => b.truncate(at.max(8)),
                _ => {
                    let end = (at + 1 + next(16)).min(b.len());
                    b.drain(at..end);
                    if b.is_empty() {
                        b.push(0);
                    }
                }
            }
        }
        fs::write(&path, &b).expect("write sample");
        if let Ok(s) = read_session(&path) {
            readable += 1;
            for (wi, w) in s.windows.iter().enumerate() {
                assert!(!w.tabs.is_empty());
                assert!(w.selected_tab.is_none_or(|i| i < w.tabs.len()));
                for (i, t) in w.tabs.iter().enumerate() {
                    assert_eq!((t.window, t.index), (wi, i));
                    assert!(t.group.is_none_or(|g| g < w.groups.len()));
                }
            }
        }
    }
    assert!(readable > 1000, "проверка дошла до сборки окон: {readable}");
}

#[test]
fn hostile_history_does_not_hang() -> TestResult {
    // Много записей истории и много обрезок: время не должно расти квадратично.
    let mut s = one_window().place(1, 11, 0);
    for i in 0..60_000 {
        s = s.nav(11, i, A);
    }
    for _ in 0..200_000 {
        s = s.ints(24, &[11, 0, 1]);
    }
    let started = std::time::Instant::now();
    parse(s.tab(1, 12, 1, B).marker())?;
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    Ok(())
}

// ---------- Выбор файла ----------

#[test]
fn newest_file_is_chosen_by_time_in_name() -> TestResult {
    let dir = tempfile::tempdir()?;
    let p = dir.path();
    // Числовое сравнение, а не строковое; порядок записи обратный.
    save(p, "Sessions", 10_000, &single("https://example.com/new"))?;
    save(p, "Sessions", 9_999, &single("https://example.com/old"))?;
    let other = single("https://example.com/other");
    for name in ["Tabs_99999", "Apps_99999", "Session_x", "Session_1_99999"] {
        write(&p.join("Sessions").join(name), &other.0)?;
    }
    assert_eq!(
        first_url(read_latest_session(p)?).as_deref(),
        Some("https://example.com/new")
    );
    Ok(())
}

#[test]
fn damaged_newest_file_falls_back_to_previous() -> TestResult {
    let dir = tempfile::tempdir()?;
    let p = dir.path();
    save(p, "Sessions", 1, &single("https://example.com/1"))?;
    save(p, "Sessions", 2, &single("https://example.com/2"))?;
    save(p, "Sessions", 3, &Snss(b"garbage".to_vec()))?;
    save(p, "Sessions", 4, &one_window().tab(1, 11, 0, A))?;
    assert_eq!(
        first_url(read_latest_session(p)?).as_deref(),
        Some("https://example.com/2")
    );
    Ok(())
}

#[test]
fn all_files_damaged_reports_the_newest() -> TestResult {
    let dir = tempfile::tempdir()?;
    save(dir.path(), "Sessions", 1, &Snss(b"garbage".to_vec()))?;
    save(dir.path(), "Sessions", 2, &Snss(b"garbage".to_vec()))?;
    let err = read_latest_session(dir.path()).expect_err("all damaged");
    assert!(err.path().ends_with("Session_2"), "{err}");
    Ok(())
}

#[test]
fn valid_newest_file_without_tabs_does_not_revive_old_ones() -> TestResult {
    let dir = tempfile::tempdir()?;
    save(dir.path(), "Sessions", 1, &single("https://example.com/1"))?;
    save(dir.path(), "Sessions", 2, &single("chrome://newtab/"))?;
    assert_eq!(
        read_latest_session(dir.path())?,
        Some(ImportedSession::default())
    );
    Ok(())
}

#[test]
fn encrypted_copy_is_reported_only_when_open_one_is_missing_or_stale() -> TestResult {
    const MINUTE: i64 = 60_000_000;
    let encrypted = Snss::with_version(5).command(1, b"v11");
    let open = single("https://example.com/open");

    // Chrome 159 пишет обе копии почти одновременно: берём открытую.
    let both = tempfile::tempdir()?;
    save(both.path(), "Sessions", 100 * MINUTE, &open)?;
    save(
        both.path(),
        "Sessions_Encrypted",
        100 * MINUTE + 400,
        &encrypted,
    )?;
    assert_eq!(
        first_url(read_latest_session(both.path())?).as_deref(),
        Some("https://example.com/open")
    );

    // Осталась только зашифрованная.
    let only = tempfile::tempdir()?;
    save(only.path(), "Sessions_Encrypted", 1, &encrypted)?;
    let err = read_latest_session(only.path()).expect_err("encrypted only");
    assert!(matches!(err, ImportError::Encrypted { .. }), "{err:?}");

    // Открытая осталась от прошлых запусков: устаревшие вкладки не выдаём.
    let stale = tempfile::tempdir()?;
    save(stale.path(), "Sessions", 100 * MINUTE, &open)?;
    save(stale.path(), "Sessions_Encrypted", 102 * MINUTE, &encrypted)?;
    let err = read_latest_session(stale.path()).expect_err("stale");
    assert!(matches!(err, ImportError::Encrypted { .. }), "{err:?}");
    Ok(())
}

#[test]
fn no_session_files() -> TestResult {
    let dir = tempfile::tempdir()?;
    assert_eq!(read_latest_session(dir.path())?, None);
    fs::create_dir(dir.path().join("Sessions"))?;
    assert_eq!(read_latest_session(dir.path())?, None);
    let err = read_session(&dir.path().join("Session_1")).expect_err("missing");
    assert!(err.is_not_found());
    Ok(())
}

// ---------- Профиль ----------

#[test]
fn profile_import_includes_session_and_keeps_originals() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Sessions/Session_5");
    write(&path, &sample_session().0)?;
    let data = chromium::import_profile(dir.path())?;
    assert_eq!(data.session.map(|s| s.tab_count()), Some(4));
    assert_eq!(data.session_problem, None);
    assert_eq!(fs::read(&path)?, sample_session().0);
    assert_eq!(fs::read_dir(dir.path().join("Sessions"))?.count(), 1);
    Ok(())
}

#[test]
fn missing_titles_are_taken_from_history() -> TestResult {
    // Chrome пишет запись о переходе раньше, чем узнаёт заголовок страницы.
    let dir = tempfile::tempdir()?;
    chrome_history(&dir.path().join("History"), &sample_chrome_urls())?;
    let s = one_window()
        .tab(1, 11, 0, ("https://example.org/новости", ""))
        .tab(1, 12, 1, ("https://example.com/", "Свой заголовок"))
        .tab(1, 13, 2, ("https://example.com/not-in-history", ""))
        .marker();
    save(dir.path(), "Sessions", 1, &s)?;

    let session = chromium::import_profile(dir.path())?
        .session
        .ok_or("no session")?;
    let titles: Vec<&str> = session.windows[0]
        .tabs
        .iter()
        .map(|t| t.title.as_str())
        .collect();
    assert_eq!(titles, ["Новости 📰 — Пример", "Свой заголовок", ""]);
    Ok(())
}

#[test]
fn session_error_does_not_cancel_bookmarks_and_history() -> TestResult {
    let dir = tempfile::tempdir()?;
    write(
        &dir.path().join("Bookmarks"),
        sample_chrome_bookmarks_json(),
    )?;
    chrome_history(&dir.path().join("History"), &sample_chrome_urls())?;
    save(dir.path(), "Sessions", 1, &Snss(b"garbage".to_vec()))?;

    let data = chromium::import_profile(dir.path())?;
    assert_eq!(data.bookmarks.url_count(), 5);
    assert_eq!(data.history.len(), 3);
    assert_eq!(data.session, None);
    assert!(
        matches!(data.session_problem, Some(SessionProblem::Unreadable(ref m)) if m.contains("Session_1")),
        "{:?}",
        data.session_problem
    );

    fs::remove_dir_all(dir.path().join("Sessions"))?;
    save(
        dir.path(),
        "Sessions_Encrypted",
        2,
        &Snss::with_version(5).marker(),
    )?;
    let data = chromium::import_profile(dir.path())?;
    assert_eq!(data.history.len(), 3);
    assert_eq!(data.session_problem, Some(SessionProblem::Encrypted));
    Ok(())
}
