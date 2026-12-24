//! Обнаружение профилей по переданному корню (никаких путей пользователя).

mod common;

use std::fs;
use std::path::Path;

use common::{TestResult, write};
use encrypt_import::profiles::{
    Browser, default_profile_roots, discover_chromium_profiles, discover_firefox_profiles,
    discover_profiles,
};

fn names(profiles: &[encrypt_import::profiles::Profile]) -> Vec<&str> {
    profiles.iter().map(|p| p.name.as_str()).collect()
}

fn dirs(profiles: &[encrypt_import::profiles::Profile]) -> Vec<String> {
    profiles
        .iter()
        .map(|p| {
            p.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn chromium_finds_default_and_numbered_profiles_in_order() -> TestResult {
    let root = tempfile::tempdir()?;
    for d in [
        "Profile 10",
        "Default",
        "Profile 2",
        "System Profile",
        "Guest Profile",
        "Crashpad",
        "Profile X",
    ] {
        fs::create_dir_all(root.path().join(d))?;
    }
    // Файл с именем профиля — не профиль.
    write(&root.path().join("Profile 3"), "not a dir")?;

    let found = discover_chromium_profiles(Browser::Chrome, root.path())?;
    assert_eq!(dirs(&found), ["Default", "Profile 2", "Profile 10"]);
    assert!(found.iter().all(|p| p.browser == Browser::Chrome));
    assert!(found[0].is_default);
    assert!(!found[1].is_default);
    // Без Local State имя — имя папки.
    assert_eq!(names(&found), ["Default", "Profile 2", "Profile 10"]);
    Ok(())
}

#[test]
fn chromium_uses_names_from_local_state() -> TestResult {
    let root = tempfile::tempdir()?;
    fs::create_dir_all(root.path().join("Default"))?;
    fs::create_dir_all(root.path().join("Profile 1"))?;
    let local_state = serde_json::json!({
        "profile": { "info_cache": {
            "Default": { "name": "Личный" },
            "Profile 1": { "name": "Работа 💼" }
        } }
    });
    write(&root.path().join("Local State"), local_state.to_string())?;

    let found = discover_chromium_profiles(Browser::Brave, root.path())?;
    assert_eq!(names(&found), ["Личный", "Работа 💼"]);
    assert!(found.iter().all(|p| p.browser == Browser::Brave));
    Ok(())
}

#[test]
fn chromium_corrupt_local_state_falls_back_to_dir_names() -> TestResult {
    let root = tempfile::tempdir()?;
    fs::create_dir_all(root.path().join("Default"))?;
    write(&root.path().join("Local State"), "{ not json")?;
    let found = discover_chromium_profiles(Browser::Edge, root.path())?;
    assert_eq!(names(&found), ["Default"]);
    Ok(())
}

#[test]
fn chromium_missing_or_empty_root_has_no_profiles() -> TestResult {
    let root = tempfile::tempdir()?;
    assert!(discover_chromium_profiles(Browser::Chrome, root.path())?.is_empty());
    let missing = root.path().join("nope");
    assert!(discover_chromium_profiles(Browser::Chrome, &missing)?.is_empty());
    Ok(())
}

#[test]
fn firefox_reads_profiles_ini() -> TestResult {
    let root = tempfile::tempdir()?;
    let abs = tempfile::tempdir()?;
    fs::create_dir_all(root.path().join("Profiles/abcd1234.default-release"))?;
    fs::create_dir_all(root.path().join("Profiles/efgh5678.default"))?;
    let ini = format!(
        "[Install4F96D1932A9F858E]\r\n\
         Default=Profiles/abcd1234.default-release\r\n\
         Locked=1\r\n\
         \r\n\
         [Profile1]\r\n\
         Name=default\r\n\
         IsRelative=1\r\n\
         Path=Profiles/efgh5678.default\r\n\
         Default=1\r\n\
         \r\n\
         [Profile0]\r\n\
         Name=Основной 🦊\r\n\
         IsRelative=1\r\n\
         Path=Profiles/abcd1234.default-release\r\n\
         \r\n\
         [Profile2]\r\n\
         Name=absolute\r\n\
         IsRelative=0\r\n\
         Path={}\r\n\
         \r\n\
         [Profile3]\r\n\
         Name=gone\r\n\
         IsRelative=1\r\n\
         Path=Profiles/missing.profile\r\n\
         \r\n\
         [General]\r\n\
         StartWithLastProfile=1\r\n\
         Version=2\r\n",
        abs.path().display()
    );
    write(&root.path().join("profiles.ini"), ini)?;

    let found = discover_firefox_profiles(root.path())?;
    assert_eq!(names(&found), ["Основной 🦊", "default", "absolute"]);
    assert!(found.iter().all(|p| p.browser == Browser::Firefox));
    assert_eq!(
        found[0].path,
        root.path()
            .join("Profiles")
            .join("abcd1234.default-release")
    );
    assert_eq!(found[2].path, abs.path());
    // Профиль по умолчанию для установки важнее устаревшего Default=1.
    assert!(found[0].is_default);
    assert!(!found[1].is_default);
    assert!(!found[2].is_default);
    Ok(())
}

#[test]
fn firefox_without_install_section_uses_default_flag() -> TestResult {
    let root = tempfile::tempdir()?;
    fs::create_dir_all(root.path().join("p1"))?;
    fs::create_dir_all(root.path().join("p2"))?;
    write(
        &root.path().join("profiles.ini"),
        "[Profile0]\nName=one\nPath=p1\n\n[Profile1]\nName=two\nPath=p2\nDefault=1\n",
    )?;
    let found = discover_firefox_profiles(root.path())?;
    assert_eq!(names(&found), ["one", "two"]);
    assert!(!found[0].is_default);
    assert!(found[1].is_default);
    Ok(())
}

#[test]
fn firefox_missing_or_garbage_ini_has_no_profiles() -> TestResult {
    let root = tempfile::tempdir()?;
    assert!(discover_firefox_profiles(root.path())?.is_empty());
    write(
        &root.path().join("profiles.ini"),
        [0xff_u8, 0x00, 0x13, b'[', b'='],
    )?;
    assert!(discover_firefox_profiles(root.path())?.is_empty());
    Ok(())
}

#[test]
fn discover_profiles_dispatches_by_browser() -> TestResult {
    let root = tempfile::tempdir()?;
    fs::create_dir_all(root.path().join("Default"))?;
    assert_eq!(discover_profiles(Browser::Chrome, root.path())?.len(), 1);
    assert!(discover_profiles(Browser::Firefox, root.path())?.is_empty());
    Ok(())
}

#[test]
fn default_roots_are_under_given_home_and_touch_nothing() {
    let home = Path::new("/nonexistent-home-for-tests");
    let roots = default_profile_roots(home);
    let get = |b: Browser| {
        roots
            .iter()
            .find(|(browser, _)| *browser == b)
            .map(|(_, p)| p.clone())
    };
    let support = home.join("Library").join("Application Support");
    assert_eq!(
        get(Browser::Chrome),
        Some(support.join("Google").join("Chrome"))
    );
    assert_eq!(get(Browser::Edge), Some(support.join("Microsoft Edge")));
    assert_eq!(
        get(Browser::Brave),
        Some(support.join("BraveSoftware").join("Brave-Browser"))
    );
    assert_eq!(get(Browser::Firefox), Some(support.join("Firefox")));
    assert_eq!(get(Browser::Safari), Some(home.join("Library")));
    assert_eq!(roots.len(), 5);
}
