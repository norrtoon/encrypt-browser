//! История (docs/storage.md): какие переходы вкладок считаются посещениями и команды страницы
//! `encrypt://history` (docs/ipc.md).

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, SystemTime};

use encrypt_core::theme::ThemeSettings;
use encrypt_ipc::history::{
    HistoryCommand, HistoryEntry, HistoryEvent, LibrarySection, Place, Removed, TimeRange,
};
use encrypt_storage::NotErased;
use encrypt_storage::history::{Cursor, Filter, Found, History, Period, Visit, is_recorded};

use super::*;

/// Сколько после посещения верим новым заголовкам. Дальше это счётчики сообщений и бегущие
/// строки, писать их на диск незачем.
const TITLE_TIME: Duration = Duration::from_secs(10);

/// Chromium помнит столько записей вкладки: дальше номер последней не растёт.
const MAX_ENTRIES: i32 = 50;

/// Последнее записанное посещение вкладки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LastVisit {
    url: String,
    at: SystemTime,
    /// Номер записи в списке переходов вкладки.
    entry: i32,
}

/// Переход, о котором сообщил Chromium.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Navigation {
    url: String,
    title: String,
    /// `cef_transition_type_t`: вид перехода и флаги.
    transition: u32,
    /// HTTP-код; 0 — ответа не было.
    status: i32,
    entry: i32,
}

/// Виды перехода и флаги `cef_transition_type_t` (include/internal/cef_types.h).
const TRANSITION_KIND: u32 = 0xFF;
const RELOAD: u32 = 8;
const FORWARD_BACK: u32 = 0x0100_0000;
const CLIENT_REDIRECT: u32 = 0x4000_0000;

/// Что записать о переходе. `None` — это не новое посещение.
fn visit(navigation: &Navigation, last: Option<&LastVisit>, now: SystemTime) -> Option<Visit> {
    let Navigation {
        url,
        title,
        transition,
        status,
        entry,
    } = navigation;
    let is_page = (200..400).contains(status) && is_recorded(url);
    let is_return = transition & TRANSITION_KIND == RELOAD || transition & FORWARD_BACK != 0;
    if !is_page || is_return || last.is_some_and(|last| last.url == *url) {
        return None;
    }
    // Страница сменила свой адрес (`history.replaceState`) или сама увела дальше.
    let same_entry = |last: &&LastVisit| last.entry == *entry && entry + 1 < MAX_ENTRIES;
    let is_redirect = transition & CLIENT_REDIRECT != 0;
    let replaces = last.filter(|last| is_redirect || same_entry(last));
    Some(Visit {
        url: url.clone(),
        title: title.clone(),
        at: now,
        replaces: replaces.map(|last| (last.url.clone(), last.at)),
    })
}

/// История, если окно вкладки не приватное, и последнее посещение вкладки.
fn history_of(id: TabId) -> Option<(History, Option<LastVisit>)> {
    let state = state();
    let window = state.window_of(id).filter(|window| !window.strip.private)?;
    let view = window.tabs.iter().find(|view| view.id == id)?;
    Some((state.storage.as_ref()?.history(), view.last_visit.clone()))
}

/// Во вкладке `id` сменился адрес страницы.
pub(super) fn address_changed(id: TabId, browser: Option<&mut Browser>) {
    let Some((history, last)) = history_of(id) else {
        return;
    };
    let Some(navigation) = browser
        .and_then(|browser| browser.host())
        .and_then(|host| navigation(&host))
    else {
        return;
    };
    let restored = with_view(id, |view| std::mem::take(&mut view.restored)) == Some(true);
    let visit = visit(&navigation, last.as_ref(), SystemTime::now()).filter(|_| !restored);
    if debug_tabs() {
        eprintln!(
            "[encrypt] tabs: tab {} navigation: transition {:#x}, HTTP {}, entry {}, {}",
            id.0,
            navigation.transition,
            navigation.status,
            navigation.entry,
            match &visit {
                None => "not a visit",
                Some(visit) if visit.replaces.is_some() => "replaces the previous visit",
                Some(_) => "a visit",
            }
        );
    }
    let last = match visit {
        Some(visit) => {
            let last = LastVisit {
                url: visit.url.clone(),
                at: visit.at,
                entry: navigation.entry,
            };
            history.add(visit);
            Some(last)
        }
        // Обновили страницу или сменили якорь туда и обратно.
        None => last.filter(|last| last.url == navigation.url),
    };
    with_view(id, |view| view.last_visit = last);
}

/// Страница вкладки `id` сменила заголовок.
pub(super) fn title_changed(id: TabId, title: &str) {
    let Some((history, Some(last))) = history_of(id) else {
        return;
    };
    let is_same_page = state()
        .window_of(id)
        .and_then(|window| window.strip.tab(id))
        .is_some_and(|tab| tab.url == last.url);
    // Пока у страницы нет заголовка, CEF присылает вместо него адрес.
    let is_address = last.url.ends_with(title);
    let is_fresh = last.at.elapsed().is_ok_and(|age| age < TITLE_TIME);
    if is_same_page && is_fresh && !is_address {
        history.set_title(last.url, title.to_owned());
    }
}

/// Текущая запись списка переходов вкладки.
fn navigation(host: &BrowserHost) -> Option<Navigation> {
    let entry = host.visible_navigation_entry()?;
    if entry.is_valid() == 0 {
        return None;
    }
    let index = Arc::new(AtomicI32::new(-1));
    let mut visitor = CurrentEntryVisitor::new(index.clone());
    // В UI-потоке список обходится сразу, до возврата.
    host.navigation_entries(Some(&mut visitor), 1);
    Some(Navigation {
        url: CefString::from(&entry.url()).to_string(),
        title: CefString::from(&entry.title()).to_string(),
        transition: transition(&entry),
        status: entry.http_status_code(),
        entry: index.load(Ordering::Relaxed),
    })
}

/// Вид перехода с флагами. В привязках это enum, а Chromium возвращает вид и флаги вместе:
/// такого значения у enum нет, и получить его из Rust — неопределённое поведение. Поэтому
/// вызываем функцию C сами, как возвращающую число.
fn transition(entry: &NavigationEntry) -> u32 {
    type AsNumber = unsafe extern "C" fn(*mut sys::_cef_navigation_entry_t) -> u32;
    let raw = entry.get_raw();
    // SAFETY: `raw` живо, пока жив `entry`; enum объявлен `repr(u32)`, поэтому ABI тот же.
    unsafe {
        (*raw).get_transition_type.map_or(0, |get| {
            std::mem::transmute::<*const (), AsNumber>(get as *const ())(raw)
        })
    }
}

wrap_navigation_entry_visitor! {
    struct CurrentEntryVisitor {
        index: Arc<AtomicI32>,
    }

    impl NavigationEntryVisitor {
        fn visit(
            &self,
            _entry: Option<&mut NavigationEntry>,
            current: i32,
            index: i32,
            _total: i32,
        ) -> i32 {
            if current != 0 {
                self.index.store(index, Ordering::Relaxed);
            }
            1
        }
    }
}

// ---------------------------------------------------------------------------
// Страница истории

/// Сколько строк списка присылаем за раз.
const PAGE: usize = 200;

/// Команда страницы истории из вкладки `tab`. Отправителя уже проверил `PageClient`.
pub(super) fn message_received(tab: TabId, json: &str) {
    // Без подробностей: в них могут быть адрес или слова из поиска.
    let Ok(command) = HistoryCommand::decode(json) else {
        eprintln!("[encrypt] ipc: invalid history command");
        return;
    };
    let Some(history) = state().storage.as_ref().map(Storage::history) else {
        return;
    };
    match command {
        HistoryCommand::Find {
            request,
            text,
            after,
        } => {
            let filter = Filter {
                text,
                after: after.map(|Place { at, id }| Cursor { at, id }),
                limit: PAGE,
            };
            history.find(filter, move |found| {
                reply(tab, &found_event(request, found));
            });
        }
        HistoryCommand::Count { request, range } => {
            history.count(period(range), move |count| {
                reply(tab, &HistoryEvent::Counted { request, count });
            });
        }
        HistoryCommand::Remove { id } => {
            history.remove(id, move |result| {
                // `None` — записи уже нет: о ней сообщили, когда удаляли.
                let what = result.map(|row| row.map(|(url, at)| Removed::Row { url, at }));
                removed(tab, what);
            });
        }
        HistoryCommand::RemoveSite { site } => {
            history.remove_site(site.clone(), move |result| {
                removed(tab, result.map(|()| Some(Removed::Site { site })));
            });
        }
        HistoryCommand::RemoveRange { range } => {
            history.remove_period(period(range), move |result| {
                removed(tab, result.map(|()| Some(Removed::Range)));
            });
        }
        HistoryCommand::ListBookmarks => bookmarks::send_page(tab),
        HistoryCommand::EditBookmark { edit } => bookmarks::edit(tab, edit, None),
        HistoryCommand::Library { section } => {
            let page = match section {
                LibrarySection::History => OwnPage::History,
                LibrarySection::Bookmarks => OwnPage::Bookmarks,
                LibrarySection::Downloads => OwnPage::Downloads,
            };
            pages::replace(tab, &pages::themed_url(page));
        }
        HistoryCommand::Download { action, id } => {
            let owner = state()
                .window_of(tab)
                .filter(|w| {
                    w.strip.active().is_some_and(|t| {
                        t.id == tab && OwnPage::of(&t.url) == Some(OwnPage::Downloads)
                    })
                })
                .map(|w| w.id);
            if let Some(window) = owner {
                downloads::act(window, action, &id);
            }
        }
        HistoryCommand::OpenDownloadsFolder => {
            let active = state()
                .window_of(tab)
                .and_then(|w| w.strip.active())
                .is_some_and(|t| t.id == tab && OwnPage::of(&t.url) == Some(OwnPage::Downloads));
            if active {
                macos::open_downloads_folder(move || reply(tab, &HistoryEvent::FolderFailed));
            }
        }
        HistoryCommand::Open { url, new_tab } => open(tab, &url, new_tab),
    }
}

fn period(TimeRange { from, to }: TimeRange) -> Period {
    Period { from, to }
}

fn found_event(request: u32, found: Found) -> HistoryEvent {
    let entries = found.entries.into_iter().map(|entry| HistoryEntry {
        id: entry.id,
        url: entry.url,
        title: entry.title,
        site: entry.site,
        at: entry.at,
    });
    HistoryEvent::Found {
        request,
        entries: entries.collect(),
        next: found.next.map(|Cursor { at, id }| Place { at, id }),
    }
}

/// Открывает страницу из истории. Сама вкладка истории на сайт не уходит: сайт занимает её
/// место.
fn open(tab: TabId, url: &str, new_tab: bool) {
    // Адрес прислала страница: в истории только сайты, остальное не открываем.
    if !is_recorded(url) {
        eprintln!("[encrypt] history: address not opened");
        return;
    }
    if new_tab {
        open_from_page(tab.0, url, true);
    } else {
        pages::replace(tab, url);
    }
}

/// Отвечает странице истории из потока базы.
fn reply(tab: TabId, event: &HistoryEvent) {
    let mut task = SendTask::new(Some(tab.0), event.encode());
    post_task(ThreadId::UI, Some(&mut task));
}

/// Сообщает об удалении всем страницам истории: она бывает открыта в нескольких окнах. Если
/// удалить не вышло, об этом узнаёт только вкладка `tab`, где удаляли. Ответы на запросы идут
/// тем же путём, поэтому старый список после удаления не придёт.
fn removed(tab: TabId, result: Result<Option<Removed>, NotErased>) {
    let what = match result {
        Ok(Some(what)) => what,
        Ok(None) => return,
        Err(NotErased) => return reply(tab, &HistoryEvent::NotRemoved),
    };
    let mut task = SendTask::new(None, HistoryEvent::Removed { what }.encode());
    post_task(ThreadId::UI, Some(&mut task));
}

wrap_task! {
    // `tab` — кому; `None` — всем страницам истории: записи удалены.
    struct SendTask {
        tab: Option<u64>,
        event: String,
    }

    impl Task {
        fn execute(&self) {
            let tabs = match self.tab {
                Some(tab) => vec![TabId(tab)],
                None => {
                    suggest::history_changed();
                    library_tabs()
                }
            };
            for tab in tabs {
                send(tab, &self.event);
            }
        }
    }
}

pub(super) fn library_tabs() -> Vec<TabId> {
    let mut tabs = pages::tabs(OwnPage::History);
    tabs.extend(pages::tabs(OwnPage::Bookmarks));
    tabs.extend(pages::tabs(OwnPage::Downloads));
    tabs
}

pub(super) fn send(tab: TabId, event: &str) {
    let page = state()
        .window_of(tab)
        .and_then(|w| w.strip.tab(tab))
        .and_then(|t| OwnPage::of(&t.url));
    if let Some(page @ (OwnPage::History | OwnPage::Bookmarks | OwnPage::Downloads)) = page {
        pages::send(tab, page, "__encryptHistory", event);
    }
}

/// Страница истории загрузилась. Тема в её адресе могла устареть.
pub(super) fn page_loaded(tab: TabId) {
    if pages::tabs(OwnPage::Downloads).contains(&tab) {
        downloads::send_page(tab);
    }
    let theme = settings::shown_theme();
    send(tab, &HistoryEvent::Theme { theme }.encode());
}

pub(super) fn push_theme(theme: ThemeSettings) {
    let event = HistoryEvent::Theme { theme }.encode();
    for tab in library_tabs() {
        send(tab, &event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: u32 = 0;

    fn at(url: &str, entry: i32) -> Navigation {
        Navigation {
            url: url.to_owned(),
            title: String::new(),
            transition: LINK,
            status: 200,
            entry,
        }
    }

    fn last(url: &str, entry: i32) -> LastVisit {
        LastVisit {
            url: url.to_owned(),
            at: SystemTime::UNIX_EPOCH,
            entry,
        }
    }

    /// `None` — не посещение, иначе — заменяет ли прежнее.
    fn check(navigation: &Navigation, last: Option<&LastVisit>) -> Option<bool> {
        let visit = visit(navigation, last, SystemTime::now())?;
        assert_eq!(visit.url, navigation.url);
        Some(visit.replaces.is_some())
    }

    const A: &str = "https://a.example/";
    const B: &str = "https://b.example/";

    #[test]
    fn new_pages_are_visits() {
        assert_eq!(check(&at(A, 0), None), Some(false));
        assert_eq!(check(&at(B, 1), Some(&last(A, 0))), Some(false));
        // Список переходов полон: номер больше не растёт.
        assert_eq!(check(&at(B, 49), Some(&last(A, 49))), Some(false));
    }

    #[test]
    fn returns_errors_and_internal_pages_are_not() {
        for transition in [RELOAD, FORWARD_BACK, FORWARD_BACK | CLIENT_REDIRECT] {
            let navigation = Navigation {
                transition,
                ..at(A, 0)
            };
            assert_eq!(check(&navigation, None), None);
        }
        for status in [0, 404, 500] {
            assert_eq!(check(&Navigation { status, ..at(A, 0) }, None), None);
        }
        assert_eq!(check(&at("encrypt://newtab/", 0), None), None);
        assert_eq!(check(&at("https://u:p@a.example/", 0), None), None);
        assert_eq!(check(&at(A, 1), Some(&last(A, 0))), None);
    }

    #[test]
    fn redirects_and_replaced_addresses_take_the_place_of_the_visit() {
        let redirect = Navigation {
            transition: LINK | CLIENT_REDIRECT,
            ..at(B, 1)
        };
        assert_eq!(check(&redirect, Some(&last(A, 0))), Some(true));
        assert_eq!(check(&redirect, None), Some(false));
        assert_eq!(check(&at(B, 0), Some(&last(A, 0))), Some(true));
    }
}
