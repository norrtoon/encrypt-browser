//! Firefox: закладки и история (`places.sqlite`) и открытые вкладки
//! (`sessionstore.jsonlz4`, `sessionstore-backups/recovery.jsonlz4`, формат mozLz4).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use crate::error::{ImportError, Result};
use crate::model::{
    BookmarkKind, ImportedBookmark, ImportedBookmarks, ImportedHistoryEntry, ImportedProfileData,
    ImportedSession, ImportedTab, ImportedWindow, SessionProblem,
};
use crate::sqlite::{SqliteCopy, clamp_count};
use crate::time::from_unix_micros;
use crate::url::is_importable;

/// Типы записей `moz_bookmarks.type`.
const TYPE_BOOKMARK: i64 = 1;
const TYPE_FOLDER: i64 = 2;

/// Магия mozLz4: `mozLz40\0`, затем размер (u32 LE) и LZ4-блок.
const MOZLZ4_MAGIC: &[u8; 8] = b"mozLz40\0";

/// Верхняя граница распакованного файла сессии. Защищает от гигантского
/// выделения памяти, если заголовок повреждён.
const MAX_SESSION_BYTES: usize = 256 * 1024 * 1024;

// ---------- Закладки ----------

struct BookmarkRow {
    id: i64,
    kind: i64,
    title: Option<String>,
    date_added: Option<i64>,
    url: Option<String>,
}

/// Закладки из `places.sqlite` по корням `toolbar_____`, `menu________`,
/// `unfiled_____`, `mobile______`.
///
/// Разделители, «умные папки» (`place:`) и служебные URL пропускаются.
/// Порядок — по `position`. Циклы в повреждённой базе не приводят к зависанию.
pub fn read_bookmarks(places: &Path) -> Result<ImportedBookmarks> {
    let db = SqliteCopy::open(places)?;
    let mut stmt = db
        .conn
        .prepare(
            "SELECT b.id, b.type, b.parent, b.title, b.dateAdded, b.guid, p.url
             FROM moz_bookmarks b
             LEFT JOIN moz_places p ON p.id = b.fk
             ORDER BY b.parent, b.position, b.id",
        )
        .map_err(|e| db.err(e))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<String>>(5)?,
                BookmarkRow {
                    id: row.get(0)?,
                    kind: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    title: row.get(3)?,
                    date_added: row.get(4)?,
                    url: row.get(6)?,
                },
            ))
        })
        .map_err(|e| db.err(e))?;

    let mut children: HashMap<i64, Vec<BookmarkRow>> = HashMap::new();
    let mut roots: HashMap<String, i64> = HashMap::new();
    for row in rows {
        let (parent, guid, row) = row.map_err(|e| db.err(e))?;
        if let Some(guid) = guid {
            roots.insert(guid, row.id);
        }
        if let Some(parent) = parent {
            children.entry(parent).or_default().push(row);
        }
    }

    let tree = |guid: &str| {
        let mut visited = HashSet::new();
        roots
            .get(guid)
            .map(|&id| {
                visited.insert(id);
                build_children(id, &children, &mut visited)
            })
            .unwrap_or_default()
    };
    Ok(ImportedBookmarks {
        toolbar: tree("toolbar_____"),
        menu: tree("menu________"),
        other: tree("unfiled_____"),
        mobile: tree("mobile______"),
    })
}

fn build_children(
    parent: i64,
    children: &HashMap<i64, Vec<BookmarkRow>>,
    visited: &mut HashSet<i64>,
) -> Vec<ImportedBookmark> {
    let Some(rows) = children.get(&parent) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let kind = match row.kind {
            TYPE_BOOKMARK => match &row.url {
                Some(url) if is_importable(url) => BookmarkKind::Url(url.clone()),
                _ => continue,
            },
            TYPE_FOLDER => {
                // Узел, уже встреченный выше по дереву, означает цикл.
                if !visited.insert(row.id) {
                    continue;
                }
                BookmarkKind::Folder(build_children(row.id, children, visited))
            }
            _ => continue, // разделители и неизвестные типы
        };
        out.push(ImportedBookmark {
            title: row.title.clone().unwrap_or_default(),
            date_added: row.date_added.and_then(from_unix_micros),
            kind,
        });
    }
    out
}

// ---------- История ----------

/// История из `places.sqlite`: URL с числом визитов и последним визитом
/// по `moz_historyvisits`, новые первыми. Скрытые и служебные URL пропускаются.
pub fn read_history(places: &Path) -> Result<Vec<ImportedHistoryEntry>> {
    let db = SqliteCopy::open(places)?;
    let mut stmt = db
        .conn
        .prepare(
            "SELECT p.url, p.title, COUNT(v.id) AS visits, MAX(v.visit_date) AS last_visit
             FROM moz_places p
             JOIN moz_historyvisits v ON v.place_id = p.id
             WHERE p.hidden = 0
             GROUP BY p.id
             ORDER BY last_visit DESC, p.id DESC",
        )
        .map_err(|e| db.err(e))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })
        .map_err(|e| db.err(e))?;

    let mut entries = Vec::new();
    for row in rows {
        let (url, title, visits, last_visit) = row.map_err(|e| db.err(e))?;
        let Some(url) = url.filter(|u| is_importable(u)) else {
            continue;
        };
        entries.push(ImportedHistoryEntry {
            url,
            title: title.unwrap_or_default(),
            last_visit: last_visit.and_then(from_unix_micros),
            visit_count: clamp_count(visits),
        });
    }
    Ok(entries)
}

// ---------- Сессии ----------

/// Распаковка mozLz4. Ошибка — строка с причиной.
fn decode_mozlz4(data: &[u8]) -> std::result::Result<Vec<u8>, String> {
    let rest = data
        .strip_prefix(MOZLZ4_MAGIC.as_slice())
        .ok_or("no mozLz4 magic header")?;
    let size_bytes: [u8; 4] = rest
        .get(..4)
        .and_then(|b| b.try_into().ok())
        .ok_or("truncated mozLz4 header")?;
    let size = u32::from_le_bytes(size_bytes) as usize;
    if size > MAX_SESSION_BYTES {
        return Err(format!("declared size {size} bytes is too large"));
    }
    let out = lz4_flex::block::decompress_size_prepended(rest)
        .map_err(|e| format!("corrupt LZ4 block: {e}"))?;
    if out.len() != size {
        return Err(format!(
            "decompressed {} bytes, header says {size}",
            out.len()
        ));
    }
    Ok(out)
}

/// Открытые окна и вкладки из файла сессии Firefox (mozLz4 + JSON).
///
/// Для каждой вкладки берётся активная запись её истории (`entries[index-1]`,
/// индекс приводится к допустимому диапазону). Служебные страницы
/// (`about:newtab` и т.п.) пропускаются, окна без вкладок отбрасываются.
/// Закрытые окна (`_closedWindows`) не импортируются.
pub fn read_session(path: &Path) -> Result<ImportedSession> {
    let raw = fs::read(path).map_err(|e| ImportError::io(path, e))?;
    let json_bytes = decode_mozlz4(&raw).map_err(|m| ImportError::format(path, m))?;
    let json: Value = serde_json::from_slice(&json_bytes)
        .map_err(|e| ImportError::format(path, format!("invalid JSON: {e}")))?;
    let obj = json
        .as_object()
        .ok_or_else(|| ImportError::format(path, "session is not a JSON object"))?;

    let windows = match obj.get("windows") {
        None | Some(Value::Null) => return Ok(ImportedSession::default()),
        Some(Value::Array(w)) => w,
        Some(_) => return Err(ImportError::format(path, "\"windows\" is not an array")),
    };

    let mut session = ImportedSession::default();
    for window in windows {
        let window_index = session.windows.len();
        let tabs = window
            .get("tabs")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        // `selected` — номер вкладки с 1 среди всех вкладок окна, до фильтрации.
        let selected_raw = window
            .get("selected")
            .and_then(Value::as_u64)
            .and_then(|s| usize::try_from(s).ok())
            .and_then(|s| s.checked_sub(1));

        let mut out = ImportedWindow::default();
        for (raw_index, tab) in tabs.iter().enumerate() {
            let Some((url, title)) = current_entry(tab) else {
                continue;
            };
            if selected_raw == Some(raw_index) {
                out.selected_tab = Some(out.tabs.len());
            }
            out.tabs.push(ImportedTab {
                url,
                title,
                window: window_index,
                index: out.tabs.len(),
                pinned: tab.get("pinned").and_then(Value::as_bool).unwrap_or(false),
                group: None,
            });
        }
        if !out.tabs.is_empty() {
            session.windows.push(out);
        }
    }
    Ok(session)
}

/// URL и заголовок активной записи истории вкладки, если её стоит импортировать.
fn current_entry(tab: &Value) -> Option<(String, String)> {
    let entries = tab.get("entries")?.as_array()?;
    let last = entries.len().checked_sub(1)?;
    let index = tab
        .get("index")
        .and_then(Value::as_u64)
        .and_then(|i| usize::try_from(i).ok())
        .map_or(last, |i| i.saturating_sub(1).min(last));
    let entry = entries.get(index)?;
    let url = entry.get("url")?.as_str()?;
    if !is_importable(url) {
        return None;
    }
    let title = entry
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some((url.to_owned(), title.to_owned()))
}

/// Файлы сессии относительно папки профиля. Порядок решает, если время
/// изменения совпало.
const SESSION_FILES: [&str; 4] = [
    // Пишется, пока Firefox работает, и его прошлая версия.
    "sessionstore-backups/recovery.jsonlz4",
    "sessionstore-backups/recovery.baklz4",
    // Пишется при выходе.
    "sessionstore.jsonlz4",
    // Предыдущая сессия.
    "sessionstore-backups/previous.jsonlz4",
];

/// Имеющиеся файлы сессии, новые первыми.
fn session_files(profile_dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<(SystemTime, PathBuf)> = SESSION_FILES
        .iter()
        .filter_map(|name| {
            let path = profile_dir.join(name);
            let meta = fs::metadata(&path).ok().filter(fs::Metadata::is_file)?;
            Some((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), path))
        })
        .collect();
    files.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    files.into_iter().map(|(_, path)| path).collect()
}

/// Самый свежий файл сессии в папке профиля.
pub fn find_session_file(profile_dir: &Path) -> Option<PathBuf> {
    session_files(profile_dir).into_iter().next()
}

/// Открытые вкладки из самого свежего пригодного файла сессии.
///
/// Повреждённый файл пропускается в пользу следующего; если непригодны все,
/// возвращается ошибка самого свежего. `None` — файлов сессий нет.
pub fn read_latest_session(profile_dir: &Path) -> Result<Option<ImportedSession>> {
    let mut newest_error = None;
    for path in session_files(profile_dir) {
        match read_session(&path) {
            Ok(session) => return Ok(Some(session)),
            Err(e) => {
                newest_error.get_or_insert(e);
            }
        }
    }
    newest_error.map_or(Ok(None), Err)
}

// ---------- Профиль ----------

/// Всё, что поддерживается, из папки профиля Firefox.
///
/// Отсутствующие файлы дают пустые данные, повреждённая база — ошибку.
/// Ошибка вкладок импорт не отменяет: она попадает в `session_problem`.
pub fn import_profile(dir: &Path) -> Result<ImportedProfileData> {
    let places = dir.join("places.sqlite");
    let (bookmarks, history) = if places.is_file() {
        (read_bookmarks(&places)?, read_history(&places)?)
    } else {
        (ImportedBookmarks::default(), Vec::new())
    };
    let (session, session_problem) = match read_latest_session(dir) {
        Ok(session) => (session, None),
        Err(ImportError::AccessDenied { .. }) => (None, Some(SessionProblem::AccessDenied)),
        Err(e) => (None, Some(SessionProblem::Unreadable(e.to_string()))),
    };
    Ok(ImportedProfileData {
        bookmarks,
        history,
        session,
        session_problem,
    })
}
