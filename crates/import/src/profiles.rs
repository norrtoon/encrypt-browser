//! Обнаружение профилей браузеров.
//!
//! Функции поиска принимают корень папки браузера параметром и ничего не знают
//! о домашней папке пользователя. Стандартные корни на macOS даёт
//! [`default_profile_roots`], которая только строит пути и ничего не читает.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::{ImportError, Result};
use crate::safari;

/// Браузер-источник.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Browser {
    Chrome,
    Edge,
    Brave,
    Firefox,
    Safari,
}

impl Browser {
    /// Браузер на движке Chromium (общий формат профиля).
    pub fn is_chromium(self) -> bool {
        matches!(self, Self::Chrome | Self::Edge | Self::Brave)
    }
}

/// Найденный профиль браузера.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub browser: Browser,
    /// Имя для показа пользователю.
    pub name: String,
    /// Папка профиля.
    pub path: PathBuf,
    /// Профиль, который браузер открывает по умолчанию.
    pub is_default: bool,
}

/// Стандартные корни профилей на macOS относительно домашней папки `home`.
///
/// Только строит пути: ничего не читает и не проверяет существование.
pub fn default_profile_roots(home: &Path) -> Vec<(Browser, PathBuf)> {
    let support = home.join("Library").join("Application Support");
    vec![
        (Browser::Chrome, support.join("Google").join("Chrome")),
        (Browser::Edge, support.join("Microsoft Edge")),
        (
            Browser::Brave,
            support.join("BraveSoftware").join("Brave-Browser"),
        ),
        (Browser::Firefox, support.join("Firefox")),
        (Browser::Safari, home.join("Library")),
    ]
}

/// Профили браузера в корне `root` (формат выбирается по браузеру).
pub fn discover_profiles(browser: Browser, root: &Path) -> Result<Vec<Profile>> {
    match browser {
        Browser::Chrome | Browser::Edge | Browser::Brave => {
            discover_chromium_profiles(browser, root)
        }
        Browser::Firefox => discover_firefox_profiles(root),
        Browser::Safari => discover_safari_profiles(root),
    }
}

/// Safari: один профиль на `library` (`~/Library`), если в нём есть файлы вкладок.
///
/// Папок у Safari две (своя и в контейнере), поэтому `path` профиля — сама
/// `library`. Профили внутри Safari 17+ не разделяются: их вкладки в общей базе.
/// Нет файлов — нет профилей. Если macOS не пускает к папкам, возвращается
/// [`ImportError::AccessDenied`]: узнать, пользовались ли Safari, тогда нельзя.
pub fn discover_safari_profiles(library: &Path) -> Result<Vec<Profile>> {
    if safari::session_files(library)?.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![Profile {
        browser: Browser::Safari,
        name: "Safari".to_owned(),
        path: library.to_owned(),
        is_default: true,
    }])
}

/// Профили Chrome/Edge/Brave: папки `Default` и `Profile N` в `root`.
///
/// Имена берутся из `Local State` (`profile.info_cache`), если он читается.
/// Нет папки `root` — нет профилей (браузер не установлен), это не ошибка.
pub fn discover_chromium_profiles(browser: Browser, root: &Path) -> Result<Vec<Profile>> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ImportError::io(root, e)),
    };

    // (порядок сортировки, имя папки, путь)
    let mut found: Vec<(u64, String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| ImportError::io(root, e))?;
        let Ok(dir_name) = entry.file_name().into_string() else {
            continue;
        };
        let Some(order) = chromium_profile_order(&dir_name) else {
            continue;
        };
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            found.push((order, dir_name, entry.path()));
        }
    }
    found.sort();

    let names = chromium_profile_names(&root.join("Local State"));
    Ok(found
        .into_iter()
        .map(|(_, dir_name, path)| Profile {
            browser,
            name: names
                .get(&dir_name)
                .cloned()
                .unwrap_or_else(|| dir_name.clone()),
            is_default: dir_name == "Default",
            path,
        })
        .collect())
}

/// `Default` -> 0, `Profile N` -> N + 1, прочие папки не профили.
fn chromium_profile_order(dir_name: &str) -> Option<u64> {
    if dir_name == "Default" {
        return Some(0);
    }
    let n = dir_name.strip_prefix("Profile ")?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse::<u64>().ok().map(|n| n.saturating_add(1))
}

/// Имена профилей из `Local State`. Любая ошибка — пустая таблица.
fn chromium_profile_names(local_state: &Path) -> HashMap<String, String> {
    let Ok(text) = fs::read(local_state) else {
        return HashMap::new();
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    json.pointer("/profile/info_cache")
        .and_then(|v| v.as_object())
        .map(|cache| {
            cache
                .iter()
                .filter_map(|(dir, info)| {
                    let name = info.get("name")?.as_str()?.trim();
                    (!name.is_empty()).then(|| (dir.clone(), name.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Профили Firefox из `root/profiles.ini`.
///
/// Профиль по умолчанию берётся из секции `[Install…]` (современный Firefox),
/// а если её нет — из флага `Default=1`. Профили, чьих папок нет, пропускаются.
/// Нет `profiles.ini` — нет профилей, это не ошибка.
pub fn discover_firefox_profiles(root: &Path) -> Result<Vec<Profile>> {
    let ini_path = root.join("profiles.ini");
    let bytes = match fs::read(&ini_path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ImportError::io(&ini_path, e)),
    };
    let text = String::from_utf8_lossy(&bytes);
    let sections = parse_ini(&text);

    let install_defaults: Vec<&str> = sections
        .iter()
        .filter(|(name, _)| name.starts_with("Install"))
        .filter_map(|(_, keys)| keys.get("Default").map(String::as_str))
        .collect();

    // (номер секции ProfileN, профиль, Path из ini, флаг Default=1)
    let mut profiles: Vec<(u64, Profile, String, bool)> = Vec::new();
    for (section, keys) in &sections {
        let Some(n) = section
            .strip_prefix("Profile")
            .and_then(|n| n.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(raw_path) = keys.get("Path").filter(|p| !p.is_empty()) else {
            continue;
        };
        let relative = keys.get("IsRelative").is_none_or(|v| v != "0");
        let path = if relative {
            raw_path
                .split('/')
                .filter(|c| !c.is_empty())
                .fold(root.to_owned(), |acc, c| acc.join(c))
        } else {
            PathBuf::from(raw_path)
        };
        if !path.is_dir() {
            continue;
        }
        let name = keys
            .get("Name")
            .filter(|n| !n.is_empty())
            .cloned()
            .unwrap_or_else(|| raw_path.clone());
        let flag_default = keys.get("Default").is_some_and(|v| v == "1");
        profiles.push((
            n,
            Profile {
                browser: Browser::Firefox,
                name,
                path,
                is_default: false,
            },
            raw_path.clone(),
            flag_default,
        ));
    }
    profiles.sort_by_key(|(n, ..)| *n);

    let use_install = profiles
        .iter()
        .any(|(_, _, raw, _)| install_defaults.contains(&raw.as_str()));
    Ok(profiles
        .into_iter()
        .map(|(_, mut profile, raw, flag_default)| {
            profile.is_default = if use_install {
                install_defaults.contains(&raw.as_str())
            } else {
                flag_default
            };
            profile
        })
        .collect())
}

/// Минимальный разбор INI: `[секция]` и `ключ=значение`, остальное игнорируется.
fn parse_ini(text: &str) -> Vec<(String, HashMap<String, String>)> {
    let mut sections: Vec<(String, HashMap<String, String>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sections.push((name.trim().to_owned(), HashMap::new()));
        } else if let (Some((key, value)), Some((_, keys))) =
            (line.split_once('='), sections.last_mut())
        {
            keys.insert(key.trim().to_owned(), value.trim().to_owned());
        }
    }
    sections
}
