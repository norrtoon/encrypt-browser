//! История посещений (docs/storage.md).

use std::collections::HashSet;
use std::time::{Duration, SystemTime};

use encrypt_core::session::without_credentials;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::Storage;

/// Сколько хранится история.
pub const KEEP: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// Адреса длиннее не записываем: это данные, а не страница.
const MAX_URL: usize = 8 * 1024;

/// История профиля. Записи приватных окон сюда не передаются.
#[derive(Debug, Clone)]
pub struct History(Storage);

/// Посещение страницы.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub url: String,
    /// Пустая строка, если заголовок ещё неизвестен.
    pub title: String,
    pub at: SystemTime,
    /// Адрес и время посещения, вместо которого записывается это: страница сама
    /// перенаправила дальше или сменила свой адрес.
    pub replaces: Option<(String, SystemTime)>,
}

/// Строка истории: страница и её последнее посещение за день.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Номер посещения, для [`History::remove`].
    pub id: i64,
    pub url: String,
    pub title: String,
    /// Хост без `www.`, для [`History::remove_site`].
    pub site: String,
    pub at: SystemTime,
    /// День в часовом поясе компьютера, `2026-12-24`.
    pub day: String,
}

/// Что показать.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Слова, каждое из которых есть в адресе или заголовке; пусто — вся история.
    pub text: String,
    /// Продолжить с места, где кончился прошлый ответ.
    pub after: Option<Cursor>,
    pub limit: usize,
}

/// Место в списке истории.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    at: i64,
    id: i64,
}

/// Часть списка, от новых к старым.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub entries: Vec<Entry>,
    /// `None` — дальше ничего нет.
    pub next: Option<Cursor>,
}

/// Попадает ли адрес в историю: только сайты, без логина и пароля внутри.
pub fn is_recorded(url: &str) -> bool {
    url.len() <= MAX_URL && !site_of(url).is_empty() && without_credentials(url).is_none()
}

/// Хост без `www.` и порта; пустая строка, если это не `http(s)`.
fn site_of(url: &str) -> String {
    let lower = url
        .split(['/', '?', '#'])
        .take(3)
        .collect::<Vec<_>>()
        .join("/")
        .to_ascii_lowercase();
    let Some(host) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return String::new();
    };
    let host = match host.rfind(':') {
        // Двоеточия внутри скобок IPv6 — не порт.
        Some(at) if !host[at..].contains(']') => &host[..at],
        _ => host,
    };
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

fn millis(time: SystemTime) -> i64 {
    let since = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

fn time(millis: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(millis).unwrap_or(0))
}

/// Приводит текст к виду для поиска: регистр и «ё» не важны.
fn fold(text: &str) -> String {
    text.to_lowercase().replace('ё', "е")
}

impl History {
    pub(crate) fn new(storage: Storage) -> Self {
        Self(storage)
    }

    /// Записывает посещение; адреса, которым в истории не место, пропускает.
    pub fn add(&self, visit: Visit) {
        if is_recorded(&visit.url) {
            self.0.write(move |conn| add(conn, &visit));
        }
    }

    /// Заголовок страницы стал известен или сменился.
    pub fn set_title(&self, url: String, title: String) {
        self.0.write(move |conn| {
            conn.execute(
                "UPDATE pages SET title = ?2 WHERE url = ?1 AND title <> ?2",
                [url, title],
            )
            .map(drop)
        });
    }

    /// Ищет в истории. Ответ приходит в потоке базы.
    pub fn find(&self, filter: Filter, reply: impl FnOnce(Found) + Send + 'static) {
        self.0.read(move |conn| find(conn, &filter), reply);
    }

    /// Удаляет строку списка: все посещения страницы за тот же день.
    pub fn remove(&self, id: i64) {
        self.0.erase(move |conn| {
            let visit = conn
                .query_row("SELECT page, at FROM visits WHERE id = ?1", [id], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
                })
                .optional()?;
            let Some((page, at)) = visit else {
                return Ok(());
            };
            conn.execute(
                "DELETE FROM visits WHERE page = ?1
                 AND date(at / 1000, 'unixepoch', 'localtime')
                   = date(?2 / 1000, 'unixepoch', 'localtime')",
                [page, at],
            )?;
            recount(conn, [page])
        });
    }

    /// Удаляет все страницы сайта (`site` из [`Entry`]).
    pub fn remove_site(&self, site: String) {
        self.0.erase(move |conn| {
            conn.execute("DELETE FROM pages WHERE site = ?1", [site])
                .map(drop)
        });
    }

    /// Удаляет посещения с `from` до `to`, не включая `to`.
    pub fn remove_range(&self, from: SystemTime, to: SystemTime) {
        self.0
            .erase(move |conn| remove_range(conn, millis(from), millis(to)));
    }

    /// Удаляет всю историю.
    pub fn clear(&self) {
        self.0
            .erase(|conn| conn.execute_batch("DELETE FROM visits; DELETE FROM pages"));
    }

    /// Удаляет посещения старше [`KEEP`].
    pub fn remove_expired(&self, now: SystemTime) {
        let limit = now.checked_sub(KEEP).map_or(0, millis);
        self.0.write(move |conn| remove_range(conn, 0, limit));
    }
}

fn add(conn: &Connection, visit: &Visit) -> rusqlite::Result<()> {
    if let Some((url, at)) = &visit.replaces {
        let replaced = conn
            .query_row(
                "SELECT visits.id, page FROM visits JOIN pages ON pages.id = page
                 WHERE url = ?1 AND at = ?2",
                params![url, millis(*at)],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?;
        if let Some((id, page)) = replaced {
            conn.execute("DELETE FROM visits WHERE id = ?1", [id])?;
            recount(conn, [page])?;
        }
    }
    let at = millis(visit.at);
    let page: i64 = conn.query_row(
        "INSERT INTO pages (url, title, site, visits, last_visit) VALUES (?1, ?2, ?3, 1, ?4)
         ON CONFLICT (url) DO UPDATE SET
             visits = visits + 1,
             last_visit = max(last_visit, excluded.last_visit),
             title = CASE excluded.title WHEN '' THEN title ELSE excluded.title END
         RETURNING id",
        params![visit.url, visit.title, site_of(&visit.url), at],
        |row| row.get(0),
    )?;
    conn.execute("INSERT INTO visits (page, at) VALUES (?1, ?2)", [page, at])
        .map(drop)
}

/// Пересчитывает посещения страниц, а страницы без них удаляет.
fn recount(conn: &Connection, pages: impl IntoIterator<Item = i64>) -> rusqlite::Result<()> {
    let mut update = conn.prepare(
        "UPDATE pages SET (visits, last_visit) =
             (SELECT count(*), ifnull(max(at), 0) FROM visits WHERE page = ?1)
         WHERE id = ?1",
    )?;
    let mut delete = conn.prepare("DELETE FROM pages WHERE id = ?1 AND visits = 0")?;
    for page in pages {
        update.execute([page])?;
        delete.execute([page])?;
    }
    Ok(())
}

fn remove_range(conn: &Connection, from: i64, to: i64) -> rusqlite::Result<()> {
    let pages = conn
        .prepare("SELECT DISTINCT page FROM visits WHERE at >= ?1 AND at < ?2")?
        .query_map([from, to], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    conn.execute("DELETE FROM visits WHERE at >= ?1 AND at < ?2", [from, to])?;
    recount(conn, pages)
}

/// Страницы, в адресе или заголовке которых есть все слова. SQLite не приводит регистр
/// русских букв, поэтому сравниваем сами.
fn matching(conn: &Connection, text: &str) -> rusqlite::Result<HashSet<i64>> {
    let text = fold(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut pages = HashSet::new();
    let mut query = conn.prepare("SELECT id, url, title FROM pages")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let url = fold(row.get_ref(1)?.as_str()?);
        let title = fold(row.get_ref(2)?.as_str()?);
        if words
            .iter()
            .all(|word| title.contains(word) || url.contains(word))
        {
            pages.insert(row.get(0)?);
        }
    }
    Ok(pages)
}

fn find(conn: &Connection, filter: &Filter) -> rusqlite::Result<Found> {
    let pages = match filter.text.trim() {
        "" => None,
        text => Some(matching(conn, text)?),
    };
    if pages.as_ref().is_some_and(HashSet::is_empty) || filter.limit == 0 {
        return Ok(Found::default());
    }
    // Страница видна раз в день, по последнему посещению: следующее либо в другой день,
    // либо его нет.
    let mut query = conn.prepare(
        "SELECT v.id, page, at, url, title, site,
                date(at / 1000, 'unixepoch', 'localtime') AS day
         FROM visits AS v JOIN pages ON pages.id = page
         WHERE (at, v.id) < (?1, ?2)
           AND day IS NOT (
               SELECT date(later.at / 1000, 'unixepoch', 'localtime') FROM visits AS later
               WHERE later.page = v.page AND (later.at, later.id) > (v.at, v.id)
               ORDER BY later.at, later.id LIMIT 1)
         ORDER BY at DESC, v.id DESC",
    )?;
    let after = filter.after.unwrap_or(Cursor {
        at: i64::MAX,
        id: i64::MAX,
    });
    let mut rows = query.query([after.at, after.id])?;
    let mut found = Found::default();
    let mut last = after;
    while let Some(row) = rows.next()? {
        let page: i64 = row.get(1)?;
        if pages.as_ref().is_some_and(|pages| !pages.contains(&page)) {
            continue;
        }
        if found.entries.len() == filter.limit {
            found.next = Some(last);
            break;
        }
        last = Cursor {
            at: row.get(2)?,
            id: row.get(0)?,
        };
        found.entries.push(entry(row)?);
    }
    Ok(found)
}

fn entry(row: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?,
        at: time(row.get(2)?),
        url: row.get(3)?,
        title: row.get(4)?,
        site: row.get(5)?,
        day: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::mpsc::channel;

    use super::*;
    use crate::test_profile::Profile;

    const HOUR: u64 = 60 * 60;

    /// Полдень `day`-го дня по UTC: в любом поясе соседние дни различаются.
    fn noon(day: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs((20_000 + day) * 24 * HOUR + 12 * HOUR)
    }

    fn visit(url: &str, title: &str, at: SystemTime) -> Visit {
        Visit {
            url: url.to_owned(),
            title: title.to_owned(),
            at,
            replaces: None,
        }
    }

    fn search(history: &History, filter: Filter) -> Found {
        let (reply, answer) = channel();
        history.find(filter, move |found| reply.send(found).expect("receiver"));
        answer.recv().expect("reply")
    }

    fn urls(history: &History, text: &str) -> Vec<String> {
        let filter = Filter {
            text: text.to_owned(),
            limit: 100,
            ..Default::default()
        };
        let found = search(history, filter);
        assert_eq!(found.next, None);
        found.entries.into_iter().map(|entry| entry.url).collect()
    }

    fn page(storage: &Storage, url: &str) -> Option<(String, i64, i64)> {
        let url = url.to_owned();
        storage.read_blocking(move |conn| {
            conn.query_row(
                "SELECT title, visits, last_visit FROM pages WHERE url = ?1",
                [url],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
        })
    }

    #[test]
    fn visits_are_counted_and_titles_kept() {
        let storage = Storage::open(None);
        let history = storage.history();
        let url = "https://a.example/";
        history.add(visit(url, "", noon(1)));
        history.set_title(url.to_owned(), "Первая".to_owned());
        history.add(visit(url, "", noon(3)));
        // Время из прошлого (сбитые часы) последнее посещение не отодвигает.
        history.add(visit(url, "", noon(2)));
        assert_eq!(
            page(&storage, url),
            Some(("Первая".to_owned(), 3, millis(noon(3))))
        );
        history.add(visit(url, "Новая", noon(4)));
        assert_eq!(page(&storage, url).expect("page").0, "Новая");
    }

    #[test]
    fn unsuitable_addresses_are_skipped() {
        for url in [
            "https://a.example/",
            "HTTP://A.example:80/x?y",
            "http://[::1]:3000/",
            "https://a.example/@user",
        ] {
            assert!(is_recorded(url), "skipped {url}");
        }
        let long = format!("https://a.example/{}", "x".repeat(MAX_URL));
        for url in [
            "https://user:secret@a.example/",
            "https://user@a.example/",
            "encrypt://newtab/",
            "about:blank",
            "data:text/html,x",
            "blob:https://a.example/1",
            "file:///etc/passwd",
            "chrome-error://chromewebdata/",
            "https://",
            "",
            &long,
        ] {
            assert!(!is_recorded(url), "recorded {url}");
        }
        let storage = Storage::open(None);
        storage
            .history()
            .add(visit("https://u:p@a.example/", "", noon(1)));
        assert_eq!(urls(&storage.history(), ""), [""; 0]);
    }

    #[test]
    fn site_is_the_host_without_www_and_port() {
        for (url, site) in [
            ("https://www.a.example/x", "a.example"),
            ("https://WWW.A.example:8080?x", "a.example"),
            ("http://[::1]:3000/", "[::1]"),
            ("http://[::1]", "[::1]"),
            ("https://mail.a.example#x:1", "mail.a.example"),
            ("ftp://a.example/", ""),
        ] {
            assert_eq!(site_of(url), site, "{url}");
        }
    }

    #[test]
    fn redirect_replaces_the_previous_visit() {
        let storage = Storage::open(None);
        let history = storage.history();
        let (short, long) = ("https://s.example/1", "https://a.example/");
        history.add(visit(short, "", noon(1)));
        history.add(visit(short, "", noon(2)));
        history.add(Visit {
            replaces: Some((short.to_owned(), noon(2))),
            ..visit(long, "", noon(3))
        });
        assert_eq!(page(&storage, short).expect("page").1, 1);
        history.add(Visit {
            replaces: Some((short.to_owned(), noon(1))),
            ..visit(long, "", noon(4))
        });
        assert_eq!(page(&storage, short), None);
        assert_eq!(page(&storage, long).expect("page").1, 2);
    }

    #[test]
    fn list_shows_a_page_once_a_day_and_continues() {
        let storage = Storage::open(None);
        let history = storage.history();
        for day in 1..=3 {
            for (url, minute) in [("a", 0), ("b", 1), ("a", 2), ("a", 3)] {
                let at = noon(day) + Duration::from_secs(60 * minute);
                history.add(visit(&format!("https://{url}.example/"), url, at));
            }
        }
        let mut seen = Vec::new();
        let mut after = None;
        loop {
            let found = search(
                &history,
                Filter {
                    after,
                    limit: 2,
                    ..Default::default()
                },
            );
            seen.extend(found.entries);
            after = found.next;
            if after.is_none() {
                break;
            }
        }
        let list: Vec<_> = seen
            .iter()
            .map(|entry| (entry.title.as_str(), entry.at))
            .collect();
        let minute = |day, minutes: u64| noon(day) + Duration::from_secs(60 * minutes);
        assert_eq!(
            list,
            [
                ("a", minute(3, 3)),
                ("b", minute(3, 1)),
                ("a", minute(2, 3)),
                ("b", minute(2, 1)),
                ("a", minute(1, 3)),
                ("b", minute(1, 1)),
            ]
        );
        let days: HashSet<_> = seen.iter().map(|entry| &entry.day).collect();
        assert_eq!(days.len(), 3);
    }

    #[test]
    fn search_ignores_case_in_any_language() {
        let storage = Storage::open(None);
        let history = storage.history();
        history.add(visit("https://a.example/", "Ёлка и СНЕГ", noon(1)));
        history.add(visit("https://b.example/Snow", "Зима", noon(2)));
        assert_eq!(urls(&history, "снег елка"), ["https://a.example/"]);
        assert_eq!(urls(&history, "SNOW зим"), ["https://b.example/Snow"]);
        assert_eq!(urls(&history, "example").len(), 2);
        assert_eq!(urls(&history, "снег snow"), [""; 0]);
        // Знаки поиска SQL — обычные символы.
        assert_eq!(urls(&history, "%"), [""; 0]);
    }

    #[test]
    fn removes_a_row_a_site_a_period_and_everything() {
        let storage = Storage::open(None);
        let history = storage.history();
        let fill = || {
            for day in 1..=3 {
                for url in [
                    "https://a.example/",
                    "https://www.a.example/2",
                    "https://b.example/",
                ] {
                    history.add(visit(url, "", noon(day)));
                    history.add(visit(url, "", noon(day) + Duration::from_secs(1)));
                }
            }
        };
        fill();
        let filter = Filter {
            limit: 1,
            ..Default::default()
        };
        let last = search(&history, filter).entries.remove(0);
        assert_eq!(last.url, "https://b.example/");
        history.remove(last.id);
        assert_eq!(page(&storage, "https://b.example/").expect("page").1, 4);
        assert_eq!(urls(&history, "").len(), 8);
        history.remove_site(last.site);
        assert_eq!(urls(&history, "").len(), 6);
        history.remove_range(noon(2), noon(3));
        assert_eq!(urls(&history, "").len(), 4);
        assert_eq!(page(&storage, "https://a.example/").expect("page").1, 4);
        history.remove_site("a.example".to_owned());
        assert_eq!(urls(&history, ""), [""; 0]);
        fill();
        history.clear();
        assert_eq!(urls(&history, ""), [""; 0]);
        let left: i64 = storage.read_blocking(|conn| {
            conn.query_row(
                "SELECT (SELECT count(*) FROM pages) + (SELECT count(*) FROM visits)",
                [],
                |row| row.get(0),
            )
        });
        assert_eq!(left, 0);
    }

    #[test]
    fn old_visits_expire() {
        let storage = Storage::open(None);
        let history = storage.history();
        history.add(visit("https://old.example/", "", noon(1)));
        history.add(visit("https://new.example/", "", noon(300)));
        history.remove_expired(noon(1) + KEEP);
        assert_eq!(urls(&history, "").len(), 2);
        history.remove_expired(noon(2) + KEEP);
        assert_eq!(urls(&history, ""), ["https://new.example/"]);
    }

    /// Есть ли `needle` в файле базы или в журналах рядом с ним.
    fn on_disk(profile: &Profile, needle: &str) -> bool {
        fs::read_dir(&**profile)
            .expect("read profile")
            .map(|entry| fs::read(entry.expect("entry").path()).expect("read file"))
            .any(|bytes| {
                bytes
                    .windows(needle.len())
                    .any(|part| part == needle.as_bytes())
            })
    }

    #[test]
    fn removed_pages_leave_no_trace_in_the_file() {
        let profile = Profile::new("erase");
        let storage = profile.open();
        let history = storage.history();
        // Много страниц вперемешку: дерево делится и сливается, записи переезжают.
        for i in 0..3000_u64 {
            let site = if i % 3 == 0 { "hidden-site" } else { "kept" };
            let at = noon(1) + Duration::from_secs(i);
            history.add(visit(
                &format!("https://{site}.example/{}/{i}", i * 7919 % 3000),
                &format!("title of {site} {}", "x".repeat((i % 90) as usize)),
                at,
            ));
        }
        history.add(visit(
            &format!("https://long.example/{}", "hidden-long".repeat(700)),
            "hidden-title",
            noon(2),
        ));
        let count = |text: &str| {
            let filter = Filter {
                text: text.to_owned(),
                limit: 5000,
                ..Default::default()
            };
            search(&history, filter).entries.len()
        };
        assert_eq!(count(""), 3001);
        assert!(on_disk(&profile, "hidden-site"));
        history.remove_site("hidden-site.example".to_owned());
        assert_eq!(count(""), 2001);
        assert!(!on_disk(&profile, "hidden-site"), "site is still there");
        history.remove_site("long.example".to_owned());
        assert_eq!(count("hidden"), 0);
        assert!(!on_disk(&profile, "hidden"), "long address is still there");
        assert!(on_disk(&profile, "kept.example"));
        history.clear();
        assert_eq!(count(""), 0);
        assert!(!on_disk(&profile, "example"), "history is still there");
        storage.close();
        assert!(!on_disk(&profile, "example"));
    }
}
