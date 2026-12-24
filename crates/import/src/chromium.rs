//! Chrome / Edge / Brave: закладки (`Bookmarks`, JSON), история (`History`, SQLite)
//! и открытые вкладки (`Sessions/Session_*`, формат SNSS).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::{ImportError, Result};
use crate::model::{
    BookmarkKind, ImportedBookmark, ImportedBookmarks, ImportedHistoryEntry, ImportedProfileData,
    ImportedSession, SessionProblem,
};
use crate::snss::{self, SnssError};
use crate::sqlite::{SqliteCopy, clamp_count};
use crate::time::from_chrome_time;
use crate::url::is_importable;

/// Папка с открытыми файлами сессий и папка с их зашифрованной копией.
const SESSIONS_DIR: &str = "Sessions";
const ENCRYPTED_SESSIONS_DIR: &str = "Sessions_Encrypted";

/// Больше Chrome не пишет: журнал пересоздаётся каждые 250 команд.
const MAX_SESSION_BYTES: u64 = 256 * 1024 * 1024;

/// Насколько (мкс) зашифрованная копия может быть новее открытой. Chrome создаёт
/// обе почти одновременно; большая разница значит, что открытую он уже не пишет.
const ENCRYPTED_LEAD_MICROS: i64 = 60 * 1_000_000;

/// Закладки из файла `Bookmarks` (корни `bookmark_bar`, `other`, `synced`).
///
/// Служебные URL (`chrome://` и т.п.) пропускаются, узлы неизвестного типа
/// и ссылки без URL тоже. Файл без `roots` — ошибка формата.
pub fn read_bookmarks(path: &Path) -> Result<ImportedBookmarks> {
    let bytes = fs::read(path).map_err(|e| ImportError::io(path, e))?;
    let json: Value = serde_json::from_slice(&bytes)
        .map_err(|e| ImportError::format(path, format!("invalid JSON: {e}")))?;
    let roots = json
        .get("roots")
        .and_then(Value::as_object)
        .ok_or_else(|| ImportError::format(path, "no \"roots\" object"))?;

    let root = |key: &str| {
        roots
            .get(key)
            .and_then(|r| r.get("children"))
            .and_then(Value::as_array)
            .map(|c| convert_children(c))
            .unwrap_or_default()
    };
    Ok(ImportedBookmarks {
        toolbar: root("bookmark_bar"),
        menu: Vec::new(),
        other: root("other"),
        mobile: root("synced"),
    })
}

fn convert_children(children: &[Value]) -> Vec<ImportedBookmark> {
    children.iter().filter_map(convert_node).collect()
}

fn convert_node(node: &Value) -> Option<ImportedBookmark> {
    let kind = match node.get("type")?.as_str()? {
        "url" => {
            let url = node.get("url")?.as_str()?;
            if !is_importable(url) {
                return None;
            }
            BookmarkKind::Url(url.to_owned())
        }
        "folder" => BookmarkKind::Folder(
            node.get("children")
                .and_then(Value::as_array)
                .map(|c| convert_children(c))
                .unwrap_or_default(),
        ),
        _ => return None,
    };
    Some(ImportedBookmark {
        title: node
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        // Chrome хранит дату строкой с числом микросекунд с 1601 года.
        date_added: node
            .get("date_added")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(from_chrome_time),
        kind,
    })
}

/// История из базы `History` (таблица `urls`), новые визиты первыми.
///
/// Читается копия базы (с WAL), открытая только на чтение. Скрытые записи
/// (`hidden`, например подфреймы) и служебные URL пропускаются.
pub fn read_history(path: &Path) -> Result<Vec<ImportedHistoryEntry>> {
    let db = SqliteCopy::open(path)?;
    let mut stmt = db
        .conn
        .prepare(
            "SELECT url, title, visit_count, last_visit_time
             FROM urls
             WHERE hidden = 0
             ORDER BY last_visit_time DESC, id DESC",
        )
        .map_err(|e| db.err(e))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })
        .map_err(|e| db.err(e))?;

    let mut entries = Vec::new();
    for row in rows {
        let (url, title, visit_count, last_visit) = row.map_err(|e| db.err(e))?;
        let Some(url) = url.filter(|u| is_importable(u)) else {
            continue;
        };
        entries.push(ImportedHistoryEntry {
            url,
            title: title.unwrap_or_default(),
            last_visit: last_visit.and_then(from_chrome_time),
            visit_count: clamp_count(visit_count.unwrap_or(0)),
        });
    }
    Ok(entries)
}

/// Открытые окна и вкладки из одного файла `Session_*`.
///
/// Берутся обычные окна (без popup, окон приложений и DevTools), у вкладки —
/// текущая запись её истории. Служебные страницы пропускаются, окна без вкладок
/// отбрасываются. Файл читается в память целиком, оригинал не меняется.
/// Зашифрованный файл — [`ImportError::Encrypted`]. Заголовок недавно открытой
/// вкладки может быть пустым: Chrome записывает его не сразу.
pub fn read_session(path: &Path) -> Result<ImportedSession> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_SESSION_BYTES + 1).read_to_end(&mut data))
        .map_err(|e| ImportError::io(path, e))?;
    if data.len() as u64 > MAX_SESSION_BYTES {
        return Err(ImportError::format(path, "session file is too large"));
    }
    snss::parse(&data).map_err(|e| match e {
        SnssError::Encrypted => ImportError::Encrypted {
            path: path.to_owned(),
        },
        SnssError::Format(message) => ImportError::format(path, message),
    })
}

/// Открытые вкладки профиля из самого свежего пригодного файла сессии.
///
/// Повреждённый файл пропускается в пользу предыдущего; если непригодны все,
/// возвращается ошибка самого свежего. `None` — файлов сессий нет.
///
/// Chrome 159 пишет и открытую, и зашифрованную копию. Если открытой нет или она
/// заметно старше, это [`ImportError::Encrypted`], а не устаревшие вкладки.
pub fn read_latest_session(profile_dir: &Path) -> Result<Option<ImportedSession>> {
    let files = session_files(&profile_dir.join(SESSIONS_DIR))?;
    // Недоступная зашифрованная копия не мешает прочитать открытую.
    let encrypted = session_files(&profile_dir.join(ENCRYPTED_SESSIONS_DIR)).unwrap_or_default();
    if let Some((encrypted_time, path)) = encrypted.into_iter().next()
        && files
            .first()
            .is_none_or(|(time, _)| encrypted_time.saturating_sub(*time) > ENCRYPTED_LEAD_MICROS)
    {
        return Err(ImportError::Encrypted { path });
    }

    let mut newest_error = None;
    for (_, path) in files {
        match read_session(&path) {
            Ok(session) => return Ok(Some(session)),
            Err(e) => {
                newest_error.get_or_insert(e);
            }
        }
    }
    newest_error.map_or(Ok(None), Err)
}

/// Файлы `Session_<микросекунды с 1601 года>` в папке, новые первыми.
fn session_files(dir: &Path) -> Result<Vec<(i64, PathBuf)>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ImportError::io(dir, e)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| ImportError::io(dir, e))?;
        let time = entry
            .file_name()
            .to_str()
            .and_then(|n| n.strip_prefix("Session_"))
            .and_then(|t| t.parse::<i64>().ok());
        if let Some(time) = time {
            files.push((time, entry.path()));
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    Ok(files)
}

/// Заполняет пустые заголовки вкладок из истории.
///
/// Chrome записывает переход раньше, чем узнаёт заголовок страницы, и дополняет
/// его только при пересоздании журнала, поэтому у свежих вкладок он пустой.
fn fill_missing_titles(session: &mut ImportedSession, history: &[ImportedHistoryEntry]) {
    let titles: HashMap<&str, &str> = history
        .iter()
        .map(|e| (e.url.as_str(), e.title.as_str()))
        .collect();
    let tabs = session.windows.iter_mut().flat_map(|w| &mut w.tabs);
    for tab in tabs.filter(|t| t.title.is_empty()) {
        if let Some(title) = titles.get(tab.url.as_str()) {
            tab.title = (*title).to_owned();
        }
    }
}

/// Всё, что поддерживается, из папки профиля (`Default`, `Profile N`).
///
/// Отсутствующие файлы дают пустые данные, повреждённые закладки и история —
/// ошибку. Ошибка вкладок импорт не отменяет: она попадает в `session_problem`.
/// Заголовки, которых нет в файле сессии, берутся из истории.
pub fn import_profile(dir: &Path) -> Result<ImportedProfileData> {
    let bookmarks_path = dir.join("Bookmarks");
    let history_path = dir.join("History");
    let bookmarks = if bookmarks_path.is_file() {
        read_bookmarks(&bookmarks_path)?
    } else {
        ImportedBookmarks::default()
    };
    let history = if history_path.is_file() {
        read_history(&history_path)?
    } else {
        Vec::new()
    };
    let (mut session, session_problem) = match read_latest_session(dir) {
        Ok(session) => (session, None),
        Err(ImportError::Encrypted { .. }) => (None, Some(SessionProblem::Encrypted)),
        Err(ImportError::AccessDenied { .. }) => (None, Some(SessionProblem::AccessDenied)),
        Err(e) => (None, Some(SessionProblem::Unreadable(e.to_string()))),
    };
    if let Some(session) = &mut session {
        fill_missing_titles(session, &history);
    }
    Ok(ImportedProfileData {
        bookmarks,
        history,
        session,
        session_problem,
    })
}
