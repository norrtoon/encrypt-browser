//! Safari: открытые вкладки. Закладки и история пока не читаются.
//!
//! # Где Safari хранит вкладки
//!
//! | Версии | Файл в `~/Library` |
//! |---|---|
//! | до Safari 14 (macOS 11) включительно, частично позже | `Safari/LastSession.plist` |
//! | Safari 15 и новее | `Containers/com.apple.Safari/Data/Library/Safari/SafariTabs.db` |
//!
//! Когда именно Safari перестал писать `LastSession.plist`, источники не говорят:
//! на macOS 11.2.1 файл есть, на macOS 15.4 его уже нет. Поэтому читается тот из
//! файлов, который изменён последним.
//!
//! # Источники
//!
//! Документации Apple на эти файлы нет. Использованы открытые разборщики и описания:
//! - DLEAPP, замеры на образах macOS 11.2.1 и 15.4 (оба файла):
//!   <https://github.com/abrignoni/DLEAPP/blob/main/scripts/artifacts/safaribrowsing.py>;
//! - mac_apt (`SelectedTabIndex`, путь в контейнере, профили):
//!   <https://github.com/ydkhatri/mac_apt/blob/master/plugins/safari.py>;
//! - запросы самого Safari в сравнении версий macOS 15.3.2 и 15.4 (таблица `windows`):
//!   <https://github.com/blacktop/ipsw-diffs/blob/main/macOS/15_3_2_24D81__vs_15_4_24E248/DYLIBS/WebBookmarks.md>;
//! - WebBookmarks из iOS 26.1 (`is_last_session`, `date_closed`, списки `pinned` и
//!   `pinned-<профиль>`, безымянные группы):
//!   <https://github.com/EthanArbuckle/iPhone18-3_26.1_23B85_Restore>;
//! - схемы баз: без профилей
//!   <https://github.com/darmado/attack-macOS> (Safari Databases.md) и Safari 26.5.2
//!   <https://github.com/nathanielng/agentic-bookmarks/blob/main/docs/cloudtabs-schema.md>;
//! - строка с корнем в `windows_tab_groups`:
//!   <https://github.com/esaruoho/apple/blob/main/wiki/concepts/safari-export-schema.md>;
//! - устройство списков и групп: <https://github.com/Compass-Browser/Compass/blob/main/docs/design/browser-import.md>.
//!
//! # Чего подтвердить не удалось
//!
//! - На файлах настоящего Safari модуль не проверен.
//! - Закреплённые вкладки в `LastSession.plist`: ключ неизвестен, вкладки
//!   импортируются как обычные.
//! - Закреплённые вкладки внутри группы: признак `PinnedAddress` описан только в
//!   Compass и там назван предположением, поэтому не используется.
//! - Ставит ли Safari `date_closed` окнам при выходе. Если ставит, окна
//!   закрытого Safari сюда не попадут.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::types::ValueRef;

use crate::bplist::{Bplist, Value};
use crate::error::{ImportError, Result};
use crate::model::{ImportedSession, ImportedTab, ImportedTabGroup, ImportedWindow};
use crate::sqlite::{SqliteCopy, sidecar};
use crate::url::is_importable;

/// Папки Safari относительно `~/Library`: контейнер (Safari 15+) и старая.
const FOLDERS: [&str; 2] = ["Containers/com.apple.Safari/Data/Library/Safari", "Safari"];
const TABS_DB: &str = "SafariTabs.db";
const LAST_SESSION: &str = "LastSession.plist";

/// В plist лежит и состояние страниц, до нескольких мегабайт на вкладку.
const MAX_PLIST_BYTES: u64 = 512 * 1024 * 1024;
const MAX_DB_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Пределы на испорченный файл; у людей бывают тысячи вкладок.
const MAX_ROWS: usize = 200_000;
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;

// ---------- Поиск файлов ----------

/// Имеющиеся файлы вкладок в папке `library` (`~/Library`), новые первыми.
///
/// Нет ни одного — Safari не использовался (или хранит вкладки иначе). Если macOS
/// не пускает хотя бы к одному, возвращается [`ImportError::AccessDenied`]:
/// нельзя узнать, какой из файлов свежее, и показать старые вкладки как текущие.
pub(crate) fn session_files(library: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for folder in FOLDERS {
        for name in [TABS_DB, LAST_SESSION] {
            let path = library.join(folder).join(name);
            let Some(mut modified) = modified(&path)? else {
                continue;
            };
            if name == TABS_DB
                && let Some(wal) = self::modified(&sidecar(&path, "-wal"))?
            {
                modified = modified.max(wal);
            }
            files.push((modified, path));
        }
    }
    files.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    Ok(files.into_iter().map(|(_, path)| path).collect())
}

/// Время изменения файла; `None`, если файла нет.
fn modified(path: &Path) -> Result<Option<SystemTime>> {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => Ok(Some(meta.modified().unwrap_or(SystemTime::UNIX_EPOCH))),
        Ok(_) => Ok(None),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(ImportError::io(path, e)),
    }
}

/// Открытые вкладки Safari; `library` — папка `~/Library`.
///
/// `None` — файлов вкладок нет. Читается только самый свежий файл: если он не
/// разобрался, это ошибка, а не повод показать вкладки из давно забытого.
pub fn read_latest_session(library: &Path) -> Result<Option<ImportedSession>> {
    let Some(path) = session_files(library)?.into_iter().next() else {
        return Ok(None);
    };
    if path.ends_with(TABS_DB) {
        read_tabs_db(&path).map(Some)
    } else {
        read_last_session(&path).map(Some)
    }
}

// ---------- LastSession.plist ----------

/// Окна и вкладки из `LastSession.plist` (двоичный plist).
///
/// Приватные окна пропускаются. `DateClosed` есть и у вкладок открытых окон,
/// поэтому закрытыми они не считаются.
pub fn read_last_session(path: &Path) -> Result<ImportedSession> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_PLIST_BYTES + 1).read_to_end(&mut data))
        .map_err(|e| ImportError::io(path, e))?;
    if data.len() as u64 > MAX_PLIST_BYTES {
        return Err(ImportError::format(path, "file is too large"));
    }
    parse_last_session(&data).map_err(|message| ImportError::format(path, message))
}

fn parse_last_session(data: &[u8]) -> std::result::Result<ImportedSession, &'static str> {
    let plist = Bplist::parse(data)?;
    let Value::Dict(root) = plist.root()? else {
        return Err("session is not a dictionary");
    };
    let Some(Value::Array(windows)) = plist.get(root, "SessionWindows")? else {
        return Err("no SessionWindows array");
    };

    let mut session = ImportedSession::default();
    let (mut seen, mut with_url, mut text_bytes) = (0usize, 0usize, 0usize);
    for (count, window) in plist.items(windows).enumerate() {
        if count >= MAX_ROWS {
            return Err("too many windows");
        }
        let Value::Dict(window) = window? else {
            return Err("window is not a dictionary");
        };
        // Второй ключ назван только в одном описании, но ошибиться лучше так.
        let mut private = false;
        for key in ["IsPrivateWindow", "IsPrivate"] {
            private |= matches!(
                plist.get(window, key)?,
                Some(Value::Bool(true) | Value::Int(1))
            );
        }
        if private {
            continue;
        }
        let Some(Value::Array(tabs)) = plist.get(window, "TabStates")? else {
            return Err("window has no TabStates array");
        };
        let selected = match plist.get(window, "SelectedTabIndex")? {
            Some(Value::Int(n)) => usize::try_from(n).ok(),
            _ => None,
        };

        let mut out = ImportedWindow::default();
        for (raw_index, tab) in plist.items(tabs).enumerate() {
            seen += 1;
            if seen > MAX_ROWS {
                return Err("too many tabs");
            }
            let Value::Dict(tab) = tab? else {
                return Err("tab is not a dictionary");
            };
            let Some(url) = plist.get(tab, "TabURL")? else {
                continue;
            };
            with_url += 1;
            let title = plist.get(tab, "TabTitle")?;
            text_bytes += url.text_len() + title.map_or(0, |t| t.text_len());
            if text_bytes > MAX_TEXT_BYTES {
                return Err("tabs have too much text");
            }
            let Some(url) = url.text().filter(|u| is_importable(u)) else {
                continue;
            };
            if selected == Some(raw_index) {
                out.selected_tab = Some(out.tabs.len());
            }
            let title = title.and_then(|t| t.text()).unwrap_or_default();
            push_tab(&mut out, url, title, false, None);
        }
        session.windows.push(out);
    }
    if seen > 0 && with_url == 0 {
        return Err("tabs have no TabURL");
    }
    Ok(finish(session))
}

// ---------- SafariTabs.db ----------

/// Без этих столбцов нельзя отличить открытое от закрытого и приватного.
const REQUIRED: [(&str, &[&str]); 3] = [
    (
        "bookmarks",
        &[
            "id",
            "parent",
            "type",
            "subtype",
            "title",
            "url",
            "hidden",
            "deleted",
            "date_closed",
            "order_index",
            "external_uuid",
        ],
    ),
    (
        "windows",
        &[
            "id",
            "active_tab_group_id",
            "date_closed",
            "is_last_session",
            "local_tab_group_id",
            "private_tab_group_id",
        ],
    ),
    (
        "windows_tab_groups",
        &["active_tab_id", "tab_group_id", "window_id"],
    ),
];

/// Группы окна профиля (Safari 17+).
const UNNAMED_GROUPS: &str = "windows_unnamed_tab_groups";

/// `bookmarks.type`: вкладка или папка (группа, профиль, служебный список).
const TYPE_TAB: i64 = 0;
const TYPE_FOLDER: i64 = 1;
/// `bookmarks.subtype` профиля.
const SUBTYPE_PROFILE: i64 = 2;
/// Корень дерева. В `windows_tab_groups` он встречается, но группой не является.
const ROOT: i64 = 0;

struct Tab {
    id: i64,
    url: String,
    title: String,
}

struct Folder {
    id: i64,
    parent: Option<i64>,
    subtype: i64,
    hidden: bool,
    title: String,
    uuid: String,
}

#[derive(Default)]
struct Window {
    id: i64,
    active_group: Option<i64>,
    /// Безымянные группы: обычные вкладки окна, не входящие ни в одну группу.
    unnamed: Vec<i64>,
    profile: Option<i64>,
}

struct Link {
    window: i64,
    group: i64,
    active_tab: Option<i64>,
}

#[derive(Default)]
struct TabsDb {
    /// Папка -> её вкладки по порядку.
    tabs: HashMap<i64, Vec<Tab>>,
    folders: Vec<Folder>,
    windows: Vec<Window>,
    links: Vec<Link>,
}

/// Окна, закреплённые вкладки и группы из `SafariTabs.db`.
///
/// Берутся окна последней сессии без даты закрытия. Порядок вкладок в окне:
/// закреплённые, свои, затем группы. Закреплённые вкладки в Safari общие для всех
/// окон профиля, поэтому попадают в первое из них. Группы тоже не привязаны к окну:
/// группа достаётся окну, которое её показывает, иначе тому, где её открывали,
/// иначе первому. Показанная группа развёрнута, остальные свёрнуты.
pub fn read_tabs_db(path: &Path) -> Result<ImportedSession> {
    let db = SqliteCopy::open_limited(path, MAX_DB_BYTES)?;
    check_schema(&db)?;
    Ok(build_session(load(&db)?))
}

fn check_schema(db: &SqliteCopy) -> Result<()> {
    for (table, columns) in REQUIRED {
        let present = table_columns(db, table)?;
        if present.is_empty() {
            let message = format!("unknown Safari schema: no table {table}");
            return Err(ImportError::format(&db.source, message));
        }
        if let Some(missing) = columns.iter().find(|c| !present.contains(**c)) {
            let message = format!("unknown Safari schema: no column {table}.{missing}");
            return Err(ImportError::format(&db.source, message));
        }
    }
    Ok(())
}

/// Столбцы таблицы; пусто, если её нет или это не обычная таблица.
fn table_columns(db: &SqliteCopy, table: &str) -> Result<HashSet<String>> {
    let mut stmt = db
        .conn
        .prepare(
            "SELECT c.name FROM sqlite_master m JOIN pragma_table_info(m.name) c
             WHERE m.type = 'table' AND m.name = ?1 AND m.sql LIKE 'CREATE TABLE%'",
        )
        .map_err(|e| db.err(e))?;
    let names = stmt.query_map([table], |row| row.get(0));
    names.and_then(Iterator::collect).map_err(|e| db.err(e))
}

/// Читает строки запроса, не больше [`MAX_ROWS`].
fn for_each_row(
    db: &SqliteCopy,
    sql: &str,
    mut f: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<()>,
) -> Result<()> {
    let mut stmt = db.conn.prepare(sql).map_err(|e| db.err(e))?;
    let mut rows = stmt.query([]).map_err(|e| db.err(e))?;
    let mut count = 0;
    while let Some(row) = rows.next().map_err(|e| db.err(e))? {
        count += 1;
        if count > MAX_ROWS {
            return Err(ImportError::format(&db.source, "too many rows"));
        }
        f(row).map_err(|e| db.err(e))?;
    }
    Ok(())
}

// SQLite не проверяет типы столбцов: значение другого типа считаем пустым.

fn int(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Option<i64>> {
    Ok(match row.get_ref(index)? {
        ValueRef::Integer(n) => Some(n),
        _ => None,
    })
}

fn text(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(match row.get_ref(index)? {
        ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        _ => String::new(),
    })
}

fn load(db: &SqliteCopy) -> Result<TabsDb> {
    let mut out = TabsDb::default();
    let mut text_bytes = 0;
    for_each_row(
        db,
        "SELECT id, parent, type, subtype, hidden, title, url, external_uuid FROM bookmarks
         WHERE ifnull(deleted, 0) = 0 AND date_closed IS NULL
         ORDER BY order_index, id",
        |row| {
            let Some(id) = int(row, 0)? else {
                return Ok(());
            };
            let (parent, kind) = (int(row, 1)?, int(row, 2)?);
            let title = text(row, 5)?;
            text_bytes += title.len();
            if kind == Some(TYPE_FOLDER) {
                let uuid = text(row, 7)?;
                text_bytes += uuid.len();
                out.folders.push(Folder {
                    id,
                    parent,
                    subtype: int(row, 3)?.unwrap_or(0),
                    hidden: int(row, 4)?.unwrap_or(0) != 0,
                    title,
                    uuid,
                });
            } else if let (Some(TYPE_TAB), Some(parent)) = (kind, parent) {
                let url = text(row, 6)?;
                text_bytes += url.len();
                out.tabs
                    .entry(parent)
                    .or_default()
                    .push(Tab { id, url, title });
            }
            Ok(())
        },
    )?;
    if text_bytes > MAX_TEXT_BYTES {
        return Err(ImportError::format(&db.source, "tabs have too much text"));
    }

    // Приватные группы всех окон, в том числе закрытых.
    let mut private: HashSet<i64> = HashSet::new();
    for_each_row(db, "SELECT private_tab_group_id FROM windows", |row| {
        private.extend(int(row, 0)?);
        Ok(())
    })?;
    for folder in &out.folders {
        // Служебные списки лежат вне дерева, поэтому группу пользователя с таким
        // же названием это не заденет.
        if folder.parent.is_none() && (folder.title == "Private" || folder.uuid == "privatePinned")
        {
            private.insert(folder.id);
        }
    }
    for id in &private {
        out.tabs.remove(id);
    }

    let has_profiles = table_columns(db, "windows")?.contains("active_profile_id");
    let profile = if has_profiles {
        "active_profile_id"
    } else {
        "NULL"
    };
    let sql = format!(
        "SELECT id, active_tab_group_id, local_tab_group_id, {profile} FROM windows
         WHERE is_last_session = 1 AND date_closed IS NULL ORDER BY id"
    );
    for_each_row(db, &sql, |row| {
        let active_group = int(row, 1)?;
        if let Some(id) = int(row, 0)?
            && active_group.is_none_or(|group| !private.contains(&group))
        {
            out.windows.push(Window {
                id,
                active_group,
                unnamed: int(row, 2)?.into_iter().collect(),
                profile: int(row, 3)?,
            });
        }
        Ok(())
    })?;

    for_each_row(
        db,
        "SELECT window_id, tab_group_id, active_tab_id FROM windows_tab_groups ORDER BY id",
        |row| {
            if let (Some(window), Some(group)) = (int(row, 0)?, int(row, 1)?) {
                out.links.push(Link {
                    window,
                    group,
                    active_tab: int(row, 2)?,
                });
            }
            Ok(())
        },
    )?;

    let columns = table_columns(db, UNNAMED_GROUPS)?;
    if columns.contains("window_id") && columns.contains("tab_group_id") {
        let positions: HashMap<i64, usize> = out
            .windows
            .iter()
            .enumerate()
            .map(|(i, w)| (w.id, i))
            .collect();
        let sql = format!("SELECT window_id, tab_group_id FROM {UNNAMED_GROUPS} ORDER BY id");
        for_each_row(db, &sql, |row| {
            if let (Some(window), Some(group)) = (int(row, 0)?, int(row, 1)?)
                && let Some(&at) = positions.get(&window)
            {
                out.windows[at].unnamed.push(group);
            }
            Ok(())
        })?;
    }
    Ok(out)
}

fn build_session(mut db: TabsDb) -> ImportedSession {
    // Группа остаётся и тогда, когда в Safari не открыто ни одного окна.
    if db.windows.is_empty() {
        db.windows.push(Window::default());
    }
    let positions: HashMap<i64, usize> = db
        .windows
        .iter()
        .enumerate()
        .map(|(i, w)| (w.id, i))
        .collect();
    // Активная вкладка окна: последняя выбранная в группе, которую оно показывает.
    let mut active_tabs: Vec<Option<i64>> = vec![None; db.windows.len()];
    // Группа -> окно, где её открывали.
    let mut opened_in: HashMap<i64, usize> = HashMap::new();
    for link in &db.links {
        if let Some(&at) = positions.get(&link.window) {
            opened_in.entry(link.group).or_insert(at);
            if db.windows[at].active_group == Some(link.group) {
                active_tabs[at] = link.active_tab;
            }
        }
    }
    let mut shown_in: HashMap<i64, usize> = HashMap::new();
    for (at, window) in db.windows.iter().enumerate() {
        if let Some(group) = window.active_group {
            shown_in.entry(group).or_insert(at);
        }
    }

    let mut out: Vec<ImportedWindow> = Vec::new();
    out.resize_with(db.windows.len(), ImportedWindow::default);
    let mut add = |at: usize, folder: i64, pinned: bool, group: Option<usize>| {
        // Каждая папка попадает в импорт один раз.
        let before = out[at].tabs.len();
        for tab in db.tabs.remove(&folder).unwrap_or_default() {
            if is_importable(&tab.url) {
                if active_tabs[at] == Some(tab.id) {
                    out[at].selected_tab = Some(out[at].tabs.len());
                }
                push_tab(&mut out[at], tab.url, tab.title, pinned, group);
            }
        }
        out[at].tabs.len() > before
    };

    // Закреплённые: список `pinned` и по списку на профиль, `pinned-<профиль>`.
    let uuids: HashMap<i64, &str> = db.folders.iter().map(|f| (f.id, f.uuid.as_str())).collect();
    let pinned_uuid = |window: &Window| {
        let profile = window.profile.and_then(|id| uuids.get(&id));
        profile.map(|uuid| format!("pinned-{uuid}"))
    };
    let own_lists: Vec<Option<String>> = db.windows.iter().map(pinned_uuid).collect();
    for folder in &db.folders {
        let at = if folder.uuid == "pinned" {
            own_lists.iter().position(|own| {
                own.as_ref()
                    .is_none_or(|own| !db.folders.iter().any(|f| f.uuid == *own))
            })
        } else if folder.uuid.starts_with("pinned-") {
            own_lists
                .iter()
                .position(|own| own.as_ref() == Some(&folder.uuid))
        } else {
            continue;
        };
        add(at.unwrap_or(0), folder.id, true, None);
    }

    for (at, window) in db.windows.iter().enumerate() {
        for &group in window.unnamed.iter().filter(|&&group| group != ROOT) {
            add(at, group, false, None);
        }
    }

    let profiles: HashSet<i64> = db
        .folders
        .iter()
        .filter(|f| f.subtype == SUBTYPE_PROFILE)
        .map(|f| f.id)
        .collect();
    let mut groups: Vec<Vec<ImportedTabGroup>> = vec![Vec::new(); db.windows.len()];
    for folder in &db.folders {
        // Группы пользователя лежат в корне или в профиле, служебные списки — нет.
        let in_tree = folder
            .parent
            .is_some_and(|p| p == ROOT || profiles.contains(&p));
        if !in_tree || folder.subtype != 0 || folder.hidden || folder.uuid.starts_with("pinned-") {
            continue;
        }
        let shown = shown_in.get(&folder.id).copied();
        let at = shown.or_else(|| opened_in.get(&folder.id).copied());
        let at = at.unwrap_or(0);
        if add(at, folder.id, false, Some(groups[at].len())) {
            groups[at].push(ImportedTabGroup {
                title: folder.title.clone(),
                color: None,
                collapsed: shown.is_none(),
            });
        }
    }
    for (window, groups) in out.iter_mut().zip(groups) {
        window.groups = groups;
    }
    finish(ImportedSession { windows: out })
}

// ---------- Общее ----------

fn push_tab(
    window: &mut ImportedWindow,
    url: String,
    title: String,
    pinned: bool,
    group: Option<usize>,
) {
    window.tabs.push(ImportedTab {
        url,
        title,
        window: 0, // настоящий номер ставит `finish`
        index: window.tabs.len(),
        pinned,
        group,
    });
}

/// Убирает окна без вкладок и нумерует остальные.
fn finish(mut session: ImportedSession) -> ImportedSession {
    session.windows.retain(|window| !window.tabs.is_empty());
    for (number, window) in session.windows.iter_mut().enumerate() {
        for tab in &mut window.tabs {
            tab.window = number;
        }
    }
    session
}
