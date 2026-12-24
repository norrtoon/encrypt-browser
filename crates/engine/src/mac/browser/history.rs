//! Запись истории (docs/storage.md): какие переходы вкладок считаются посещениями.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, SystemTime};

use encrypt_storage::history::{History, Visit, is_recorded};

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
