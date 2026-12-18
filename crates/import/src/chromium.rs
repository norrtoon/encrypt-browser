//! Chrome / Edge / Brave: закладки (`Bookmarks`, JSON) и история (`History`, SQLite).
//!
//! Открытые вкладки хранятся в файлах сессий SNSS (бинарный формат) и пока
//! не поддерживаются: [`import_profile`] возвращает `session: None`.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::error::{ImportError, Result};
use crate::model::{
    BookmarkKind, ImportedBookmark, ImportedBookmarks, ImportedHistoryEntry, ImportedProfileData,
};
use crate::sqlite::{SqliteCopy, clamp_count};
use crate::time::from_chrome_time;
use crate::url::is_importable;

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

/// Всё, что поддерживается, из папки профиля (`Default`, `Profile N`).
///
/// Отсутствующие файлы дают пустые данные, повреждённые — ошибку.
pub fn import_profile(dir: &Path) -> Result<ImportedProfileData> {
    let bookmarks_path = dir.join("Bookmarks");
    let history_path = dir.join("History");
    Ok(ImportedProfileData {
        bookmarks: if bookmarks_path.is_file() {
            read_bookmarks(&bookmarks_path)?
        } else {
            ImportedBookmarks::default()
        },
        history: if history_path.is_file() {
            read_history(&history_path)?
        } else {
            Vec::new()
        },
        session: None,
    })
}
