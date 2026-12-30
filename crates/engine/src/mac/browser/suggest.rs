//! Подсказки адресной строки (docs/suggestions.md): история, закладки и открытые вкладки. Отбор — в
//! `encrypt_search::suggest`, здесь данные для него и действия.
//!
//! Страницы истории лежат в памяти, только пока в адресной строке стоит фокус. Отбор идёт в
//! своём потоке: набор текста его не ждёт.

use std::sync::mpsc::{Receiver, Sender, channel};

use encrypt_ipc::{SuggestionItem, SuggestionKind};
use encrypt_search::{Candidate, Folded, Source, suggest_folded};
use encrypt_storage::history::Page;

use super::*;
use encrypt_search::{BuiltinEngine, SearchEngine};
mod network;

/// Сколько страниц истории просматриваем: последние по времени. Замеры — в
/// docs/suggestions.md.
const MAX_PAGES: usize = 20_000;

/// Сколько строк в списке (`MAX_ROWS` в ui/src/suggest/suggest.ts).
const MAX_ROWS: usize = 8;

/// Фокус стоит в адресной строке окна `window`.
pub(super) struct Session {
    window: WindowId,
    /// Отличает ответы этому сеансу от запоздавших прежнему.
    id: u64,
    jobs: Sender<Job>,
    network: Option<Sender<Option<network::Request>>>,
    current: Option<u32>,
    /// Показанный список: интерфейс выбирает строку по номеру, адрес берём отсюда.
    shown: Vec<Target>,
    batch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Url(String),
    /// Адрес — на случай, если вкладку успели закрыть.
    Tab(TabId, String),
}

/// Открытая вкладка.
struct TabPage {
    id: TabId,
    url: String,
    title: String,
    favicon: Option<String>,
}

struct Query {
    request: u32,
    text: String,
    tabs: Vec<TabPage>,
}

enum Job {
    /// История прочитана: впервые или заново, после удаления.
    Pages(Vec<Page>),
    Bookmarks(Vec<encrypt_core::bookmarks::Bookmark>),
    Query(Query),
    Network(u32, BuiltinEngine, Vec<String>),
}

/// Готовый список.
#[derive(Clone)]
struct Answer {
    request: u32,
    items: Vec<SuggestionItem>,
    targets: Vec<Target>,
}

/// Фокус пришёл в адресную строку окна: читаем историю, пока пользователь тянется к
/// клавишам.
pub(super) fn start(window: WindowId) {
    let (jobs, queue) = channel();
    let id = {
        let mut state = state();
        if state
            .suggestions
            .as_ref()
            .is_some_and(|session| session.window == window)
        {
            return;
        }
        state.suggestion_sessions += 1;
        let id = state.suggestion_sessions;
        state.suggestions = Some(Session {
            window,
            id,
            jobs,
            network: None,
            current: None,
            shown: Vec::new(),
            batch: 0,
        });
        id
    };
    let thread = std::thread::Builder::new().name("suggestions".to_owned());
    if let Err(err) = thread.spawn(move || run(id, &queue)) {
        eprintln!("[encrypt] suggestions: cannot start: {err}");
    }
    bookmarks_changed();
    load_pages();
}

/// Фокус ушёл из адресной строки. Поток завершается и освобождает историю.
pub(super) fn stop(window: WindowId) {
    let session = state()
        .suggestions
        .take_if(|session| session.window == window);
    drop(session);
}

/// Историю изменили: перечитываем, открытый список обновится сам.
pub(super) fn history_changed() {
    load_pages();
}

pub(super) fn bookmarks_changed() {
    let state = state();
    if let Some(session) = &state.suggestions {
        let _ = session.jobs.send(Job::Bookmarks(state.bookmarks.clone()));
    }
}

fn load_pages() {
    let (jobs, history) = {
        let state = state();
        let (Some(session), Some(storage)) = (&state.suggestions, &state.storage) else {
            return;
        };
        (session.jobs.clone(), storage.history())
    };
    history.recent(MAX_PAGES, move |pages| {
        // Поток мог уже завершиться: фокус ушёл.
        let _ = jobs.send(Job::Pages(pages));
    });
}

pub(super) fn cancel_network() {
    if let Some(session) = state().suggestions.as_mut() {
        session.network = None;
        session.current = None;
    }
}

/// Пользователь набрал `text` в адресной строке окна.
pub(super) fn query(window: WindowId, request: u32, text: String) {
    let mut state = state();
    let private = state.window(window).is_none_or(|w| w.strip.private);
    let remote = network::request(&state.prefs.search, private, request, &text);
    let Some(session) = state
        .suggestions
        .as_mut()
        .filter(|session| session.window == window)
    else {
        return;
    };
    session.current = Some(request);
    if remote.is_some() && session.network.is_none() {
        session.network = Some(network::start(session.jobs.clone()));
    }
    if let Some(network) = &session.network {
        let _ = network.send(remote);
    }
    if text.is_empty() {
        return;
    }
    let jobs = session.jobs.clone();
    // На свою вкладку переходить незачем; вкладок приватных окон в подсказках нет.
    let own = state
        .window(window)
        .and_then(|window| window.strip.active_tab());
    let windows = state.windows.iter().filter(|window| !window.strip.private);
    let tabs = windows
        .flat_map(|window| window.strip.tabs())
        .filter(|tab| Some(tab.id) != own)
        .map(|tab| TabPage {
            id: tab.id,
            url: tab.url.clone(),
            title: tab.title.clone(),
            favicon: tab.favicon.clone(),
        })
        .collect();
    let _ = jobs.send(Job::Query(Query {
        request,
        text,
        tabs,
    }));
}

/// Открывает строку списка номер `index`. `batch` — номер списка, который видел
/// пользователь: если он уже сменился, под этим номером другая страница.
pub(super) fn open(window: WindowId, batch: u64, index: usize, new_tab: bool) {
    let target = state()
        .suggestions
        .as_ref()
        .filter(|session| session.window == window && session.batch == batch)
        .and_then(|session| session.shown.get(index).cloned());
    match target {
        Some(Target::Tab(tab, url)) => {
            let owner = state().window_of(tab).map(|window| window.id);
            match owner {
                Some(owner) => {
                    activate_tab(tab, true);
                    if owner != window {
                        raise_window(owner);
                    }
                }
                None => navigate(window, &url),
            }
        }
        Some(Target::Url(url)) if new_tab => {
            let active = state()
                .window(window)
                .and_then(|window| window.strip.active_tab());
            if let Some(tab) = active {
                open_from_page(tab.0, &url, true);
            }
        }
        Some(Target::Url(url)) => navigate(window, &url),
        None => {}
    }
}

/// Поток сеанса. Завершается вместе с ним: отправитель уничтожен.
fn run(session: u64, queue: &Receiver<Job>) {
    let mut pages = None;
    let mut bookmarks = Vec::new();
    let mut query: Option<Query> = None;
    let mut network = None;
    while let Ok(job) = queue.recv() {
        // Набирают быстрее, чем мы отбираем: нужен только последний запрос.
        for job in std::iter::once(job).chain(queue.try_iter()) {
            match job {
                Job::Bookmarks(items) => {
                    bookmarks = items
                        .into_iter()
                        .filter_map(|b| {
                            let url = b.url?;
                            let folded = Folded::new(&url, &b.title);
                            Some((url, b.title, folded))
                        })
                        .collect();
                }
                Job::Pages(read) => {
                    // Прежние страницы освобождаем до того, как готовить новые.
                    drop(pages.take());
                    pages = Some(read.into_iter().map(fold).collect::<Vec<_>>());
                }
                Job::Query(next) => {
                    network = None;
                    query = Some(next);
                }
                Job::Network(id, engine, rows) => {
                    if query.as_ref().is_some_and(|q| q.request == id) {
                        network = Some((SearchEngine::Builtin(engine), rows));
                    } else {
                        continue;
                    }
                }
            }
        }
        // Запрос храним: после удаления из истории список собирается заново.
        if let (Some(pages), Some(query)) = (&pages, &query) {
            let started = Instant::now();
            let mut answer = answer(query, pages, &bookmarks, SystemTime::now());
            if let Some((engine, rows)) = &network {
                for title in rows.iter().take(MAX_ROWS - answer.items.len()) {
                    answer.items.push(SuggestionItem {
                        kind: SuggestionKind::Search,
                        title: title.clone(),
                        url: String::new(),
                        favicon: None,
                    });
                    // Ответ сервера — только текст запроса, даже если похож на адрес.
                    answer.targets.push(Target::Url(engine.search_url(title)));
                }
            }
            if debug_tabs() {
                eprintln!(
                    "[encrypt] suggestions: {} of {} pages and {} tabs in {:.1} ms",
                    answer.items.len(),
                    pages.len(),
                    query.tabs.len(),
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            let mut task = AnswerTask::new(session, RefCell::new(Some(answer)));
            post_task(ThreadId::UI, Some(&mut task));
        }
    }
}

/// Приводим тексты один раз: на каждую букву это было бы дольше самого отбора.
fn fold(page: Page) -> (Page, Folded) {
    let folded = Folded::new(&page.url, &page.title);
    (page, folded)
}

fn answer(
    query: &Query,
    pages: &[(Page, Folded)],
    bookmarks: &[(String, String, Folded)],
    now: SystemTime,
) -> Answer {
    let tabs: Vec<_> = query
        .tabs
        .iter()
        .map(|tab| Folded::new(&tab.url, &tab.title))
        .collect();
    let mut candidates = Vec::with_capacity(query.tabs.len() + pages.len() + bookmarks.len());
    candidates.extend(query.tabs.iter().zip(&tabs).map(|(tab, folded)| {
        let tab = Candidate {
            url: &tab.url,
            title: &tab.title,
            source: Source::OpenTab,
            visits: 0,
            last_visit: None,
        };
        (tab, folded)
    }));
    candidates.extend(bookmarks.iter().map(|(url, title, folded)| {
        (
            Candidate {
                url,
                title,
                source: Source::Bookmark,
                visits: 0,
                last_visit: None,
            },
            folded,
        )
    }));
    candidates.extend(pages.iter().map(|(page, folded)| {
        let page = Candidate {
            url: &page.url,
            title: &page.title,
            source: Source::History,
            visits: page.visits,
            last_visit: Some(page.last_visit),
        };
        (page, folded)
    }));
    let found = suggest_folded(&query.text, &candidates, now, MAX_ROWS);
    let (items, targets) = found
        .into_iter()
        .map(|found| {
            let tab = query.tabs.get(found.index);
            let item = SuggestionItem {
                kind: match found.source {
                    Source::History => SuggestionKind::History,
                    Source::Bookmark => SuggestionKind::Bookmark,
                    Source::OpenTab => SuggestionKind::Tab,
                },
                title: found.title.to_owned(),
                url: found.url.to_owned(),
                favicon: tab.and_then(|tab| tab.favicon.clone()),
            };
            let url = found.url.to_owned();
            let target = match tab {
                Some(tab) => Target::Tab(tab.id, url),
                None => Target::Url(url),
            };
            (item, target)
        })
        .unzip();
    Answer {
        request: query.request,
        items,
        targets,
    }
}

wrap_task! {
    struct AnswerTask {
        session: u64,
        answer: RefCell<Option<Answer>>,
    }

    impl Task {
        fn execute(&self) {
            let Some(answer) = self.answer.take() else {
                return;
            };
            let (window, event) = {
                let mut state = state();
                let Some(session) = state
                    .suggestions
                    .as_mut()
                    .filter(|session| session.id == self.session && session.current == Some(answer.request))
                else {
                    return;
                };
                session.batch += 1;
                session.shown = answer.targets;
                let event = Event::Suggestions {
                    request: answer.request,
                    batch: session.batch,
                    items: answer.items,
                };
                (session.window, event)
            };
            send_to_ui(window, &event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, title: &str) -> Page {
        Page {
            url: url.to_owned(),
            title: title.to_owned(),
            visits: 1,
            last_visit: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn open_tabs_and_history_are_offered_together() {
        let tab = |id, url: &str| TabPage {
            id: TabId(id),
            url: url.to_owned(),
            title: "Рецепты".to_owned(),
            favicon: Some("https://a.example/i.png".to_owned()),
        };
        let query = Query {
            request: 7,
            text: "рецепты".to_owned(),
            tabs: vec![tab(3, "encrypt://newtab/"), tab(5, "https://a.example/")],
        };
        let pages = [
            page("https://a.example/", "Рецепты"),
            page("https://b.example/", "Рецепты пирогов"),
            page("https://c.example/", "Погода"),
        ]
        .map(fold);
        let answer = answer(&query, &pages, &[], SystemTime::UNIX_EPOCH);
        assert_eq!(answer.request, 7);
        let mut targets = answer.targets.clone();
        targets.sort_by_key(|target| matches!(target, Target::Url(_)));
        assert_eq!(
            targets,
            [
                Target::Tab(TabId(5), "https://a.example/".to_owned()),
                Target::Url("https://b.example/".to_owned()),
            ]
        );
        for (item, target) in answer.items.iter().zip(&answer.targets) {
            let is_tab = matches!(target, Target::Tab(..));
            assert_eq!(item.kind == SuggestionKind::Tab, is_tab);
            assert_eq!(item.favicon.is_some(), is_tab);
        }
    }
}
