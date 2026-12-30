//! Закладки профиля. Изменения и снимок дерева выполняются в одной транзакции.
use super::Storage;
use encrypt_core::bookmarks::{Bookmark, Edit};

use rusqlite::{Connection, Result, params};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
struct Row {
    item: Bookmark,
    position: i64,
    added: i64,
}

/// Последняя удалённая ветка принадлежит одной вкладке библиотеки.
#[derive(Debug, Clone, Default)]
pub struct Undo(Arc<Mutex<Vec<Row>>>);

fn rows(conn: &Connection) -> Result<Vec<Row>> {
    let mut stmt = conn.prepare(
        "SELECT CAST(id AS TEXT), CAST(parent AS TEXT), title, url, position, added
         FROM bookmarks ORDER BY position, id",
    )?;
    stmt.query_map([], |r| {
        Ok(Row {
            item: Bookmark {
                id: r.get(0)?,
                parent: r.get(1)?,
                title: r.get(2)?,
                url: r.get(3)?,
            },
            position: r.get(4)?,
            added: r.get(5)?,
        })
    })?
    .collect()
}

fn list(conn: &Connection) -> Result<Vec<Bookmark>> {
    Ok(rows(conn)?.into_iter().map(|r| r.item).collect())
}

impl Storage {
    /// Начальный список при открытии профиля.
    pub fn bookmarks(&self) -> Vec<Bookmark> {
        self.read_blocking(list)
    }

    pub fn edit_bookmarks(
        &self,
        edit: Edit,
        undo: Undo,
        reply: impl FnOnce(Option<Vec<Bookmark>>) + Send + 'static,
    ) {
        self.read(
            move |conn| {
                let tx = conn.unchecked_transaction()?;
                let mut removed = undo
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let mut next = None;
                if !apply(&tx, edit, &removed, &mut next)? {
                    return Ok(None);
                }
                let items = list(&tx)?;
                tx.commit()?;
                if let Some(next) = next {
                    *removed = next;
                }
                Ok(Some(items))
            },
            reply,
        );
    }
}

fn apply(
    conn: &Connection,
    edit: Edit,
    removed: &[Row],
    next: &mut Option<Vec<Row>>,
) -> Result<bool> {
    let all = rows(conn)?;
    let find = |id: &str| all.iter().find(|r| r.item.id == id);
    match edit {
        Edit::Save {
            id,
            parent,
            title,
            url,
        } => {
            let title = title.trim();
            if title.len() > 4096 || (url.is_none() && title.is_empty()) {
                return Ok(false);
            }
            let url = if let Some(raw) = url {
                let Ok(url) = url::Url::parse(&raw) else {
                    return Ok(false);
                };
                if !matches!(url.scheme(), "http" | "https")
                    || !url.has_host()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.as_str().len() > 8192
                {
                    return Ok(false);
                }
                Some(url.to_string())
            } else {
                None
            };
            // Нельзя переносить папку в саму себя или в потомка.
            let mut ancestor = parent.as_deref();
            let mut depth = 0;
            while let Some(key) = ancestor {
                let Some(folder) = find(key) else {
                    return Ok(false);
                };
                depth += 1;
                if depth > 128 || folder.item.url.is_some() || id.as_deref() == Some(key) {
                    return Ok(false);
                }
                ancestor = folder.item.parent.as_deref();
            }
            let end = all.last().map_or(0, |r| r.position.saturating_add(1));
            if let Some(id) = id {
                let Some(old) = find(&id) else {
                    return Ok(false);
                };
                if old.item.url.is_some() != url.is_some() {
                    return Ok(false);
                }
                let position = if parent == old.item.parent {
                    old.position
                } else {
                    end
                };
                conn.execute(
                    "UPDATE bookmarks SET parent=?,position=?,title=?,url=? WHERE id=?",
                    params![parent, position, title, url, id],
                )?;
            } else {
                // Не переиспользуем номер удалённой строки: она ещё может вернуться по отмене.
                // Двойной щелчок по звезде до ответа базы.
                if url.is_some()
                    && all.iter().any(|r| {
                        r.item.url == url && r.item.parent == parent && r.item.title == title
                    })
                {
                    return Ok(true);
                }
                conn.execute(
                    "INSERT INTO bookmarks(id,parent,position,title,url,added)
                     VALUES(abs(random()),?,?,?,?,unixepoch()*1000)",
                    params![parent, end, title, url],
                )?;
            }
        }
        Edit::Reorder { id, delta } => {
            let Some(row) = find(&id) else {
                return Ok(false);
            };
            let siblings: Vec<_> = all
                .iter()
                .filter(|r| r.item.parent == row.item.parent)
                .collect();
            let Some(i) = siblings.iter().position(|r| r.item.id == id) else {
                return Ok(false);
            };
            let Some(other) = siblings.get(i.wrapping_add_signed(isize::from(delta))) else {
                return Ok(false);
            };
            if !matches!(delta, -1 | 1) {
                return Ok(false);
            }
            conn.execute(
                "UPDATE bookmarks SET position=? WHERE id=?",
                params![other.position, id],
            )?;
            conn.execute(
                "UPDATE bookmarks SET position=? WHERE id=?",
                params![row.position, other.item.id],
            )?;
        }
        Edit::Remove { id } => {
            if find(&id).is_none() {
                return Ok(false);
            }
            conn.execute("DELETE FROM bookmarks WHERE id=?", [id])?;
            let remaining: std::collections::HashSet<_> =
                list(conn)?.into_iter().map(|b| b.id).collect();
            *next = Some(
                all.into_iter()
                    .filter(|r| !remaining.contains(&r.item.id))
                    .collect(),
            );
        }
        Edit::Undo => {
            if removed.is_empty() {
                return Ok(false);
            }
            // После переноса родитель может идти после ребёнка.
            conn.execute_batch("PRAGMA defer_foreign_keys=ON")?;
            for row in removed {
                let b = &row.item;
                // В другом окне могли занять место последней удалённой строки.
                if all
                    .iter()
                    .any(|r| r.position == row.position && r.item.parent == b.parent)
                {
                    conn.execute(
                        "UPDATE bookmarks SET position = position + 1 WHERE parent IS ? AND position >= ?",
                        params![b.parent, row.position],
                    )?;
                }
                conn.execute(
                    "INSERT INTO bookmarks(id,parent,position,title,url,added) VALUES(?,?,?,?,?,?)",
                    params![b.id, b.parent, row.position, b.title, b.url, row.added],
                )?;
            }
            *next = Some(Vec::new());
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_profile::Profile;
    use std::sync::mpsc::channel;

    fn edit(db: &Storage, undo: &Undo, edit: Edit) -> Option<Vec<Bookmark>> {
        let (tx, rx) = channel();
        db.edit_bookmarks(edit, undo.clone(), move |r| tx.send(r).expect("reply"));
        rx.recv().expect("answer")
    }

    fn save(id: Option<&str>, parent: Option<&str>, title: &str, url: Option<&str>) -> Edit {
        Edit::Save {
            id: id.map(String::from),
            parent: parent.map(String::from),
            title: title.into(),
            url: url.map(String::from),
        }
    }

    #[test]
    fn nested_move_remove_undo_and_reopen() {
        let profile = Profile::new("bookmarks");
        let db = profile.open();
        let undo = Undo::default();
        let apply = |op| edit(&db, &undo, op).expect("valid edit");
        let folder = apply(save(None, None, "Папка", None))[0].id.clone();
        let child = apply(save(None, Some(&folder), "Внутри", None))
            .into_iter()
            .find(|b| b.parent.is_some())
            .expect("child")
            .id;
        assert!(edit(&db, &undo, save(Some(&folder), Some(&child), "Цикл", None)).is_none());
        let url = "https://example.org/";
        let link = apply(save(None, None, "Сайт", Some(url)))
            .into_iter()
            .find(|b| b.url.is_some())
            .expect("link")
            .id;
        assert_eq!(
            apply(Edit::Reorder {
                id: link.clone(),
                delta: -1
            })[0]
                .id,
            link
        );
        let before = apply(save(Some(&link), Some(&child), "Новое", Some(url)));
        assert!(apply(Edit::Remove { id: folder }).is_empty());
        assert!(edit(&db, &Undo::default(), Edit::Undo).is_none());
        assert_eq!(apply(Edit::Undo), before);
        db.close();
        assert_eq!(profile.open().bookmarks(), before);
    }

    #[test]
    fn rejects_bad_input_and_stale_edits() {
        let db = Storage::open(None);
        let undo = Undo::default();
        for url in [
            "javascript:alert(1)",
            "file:///x",
            "https://a:b@example.org",
            "encrypt://settings",
            "https://",
        ] {
            assert!(edit(&db, &undo, save(None, None, "x", Some(url))).is_none());
        }
        assert!(edit(&db, &undo, save(None, None, " ", None)).is_none());
        assert!(edit(&db, &undo, save(Some("1"), None, "x", None)).is_none());
        assert!(db.bookmarks().is_empty());
    }
}
