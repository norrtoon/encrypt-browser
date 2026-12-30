//! Общие закладки профиля. Окна узнают об изменении только после записи в SQLite.
use super::*;
use encrypt_core::bookmarks::{Bookmark, Edit};
use encrypt_ipc::history::HistoryEvent;
use encrypt_storage::history::is_recorded;

pub(super) fn send_window(window: WindowId) {
    let items = state().bookmarks.clone();
    send_to_ui(window, &Event::Bookmarks { items });
}

pub(super) fn send_page(tab: TabId) {
    let items = state().bookmarks.clone();
    history::send(tab, &HistoryEvent::Bookmarks { items }.encode());
}

pub fn star_active() {
    let id = state().recent_window().map(|w| w.id);
    if let Some(id) = id {
        star(id);
    }
}

fn active(window: WindowId) -> Option<Tab> {
    state()
        .window(window)?
        .strip
        .active()
        .filter(|t| is_recorded(&t.url))
        .cloned()
}

pub(super) fn star(window: WindowId) {
    let Some(tab) = active(window) else { return };
    let existing = state()
        .bookmarks
        .iter()
        .find(|b| b.url.as_ref() == Some(&tab.url))
        .map(|b| b.id.clone());
    if let Some(id) = existing {
        send_to_ui(window, &Event::BookmarkEditor { id, added: false });
    } else {
        let title = tab.title.chars().take(1024).collect();
        edit(
            tab.id,
            Edit::Save {
                id: None,
                parent: None,
                title,
                url: Some(tab.url.clone()),
            },
            Some(tab.url),
        );
    }
}

/// Из окошка можно изменить только название и папку текущей страницы или убрать её.
pub(super) fn edit_active(window: WindowId, change: Edit) {
    let Some(tab) = active(window) else { return };
    let id = match &change {
        Edit::Remove { id } => id,
        Edit::Save {
            id: Some(id),
            url: Some(url),
            ..
        } if *url == tab.url => id,
        _ => return,
    };
    if state()
        .bookmarks
        .iter()
        .any(|b| b.id == *id && b.url.as_ref() == Some(&tab.url))
    {
        edit(tab.id, change, None);
    }
}

/// Панель работает с существующими записями, независимо от текущего URL.
/// Допустимость адреса, родителя и глубины дерева проверяет хранилище.
pub(super) fn edit_bar(window: WindowId, change: Edit) {
    let tab = {
        let state = state();
        let found = state.bookmarks.iter().any(|item| match &change {
            Edit::Save {
                id: Some(id), url, ..
            } => item.id == *id && item.url.is_some() == url.is_some(),
            Edit::Remove { id } | Edit::Reorder { id, .. } => item.id == *id,
            _ => false,
        });
        if !found {
            return;
        }
        state.window(window).and_then(|w| w.strip.active_tab())
    };
    if let Some(tab) = tab {
        edit(tab, change, None);
    }
}

pub(super) fn edit(tab: TabId, change: Edit, show: Option<String>) {
    let Some(db) = state().storage.clone() else {
        return;
    };
    let Some(undo) = with_view(tab, |view| view.bookmark_undo.clone()) else {
        return;
    };
    db.edit_bookmarks(change, undo, move |items| {
        let mut task = Changed::new(tab.0, show, RefCell::new(items));
        post_task(ThreadId::UI, Some(&mut task));
    });
}

wrap_task! {
    struct Changed {
        tab: u64,
        show: Option<String>,
        items: RefCell<Option<Vec<Bookmark>>>,
    }

    impl Task {
        fn execute(&self) {
            changed(TabId(self.tab), self.show.as_deref(), self.items.take());
        }
    }
}

fn changed(tab: TabId, show: Option<&str>, items: Option<Vec<Bookmark>>) {
    let owner = state().window_of(tab).map(|w| w.id);
    let Some(items) = items else {
        if history::library_tabs().contains(&tab) {
            history::send(tab, &HistoryEvent::BookmarkFailed.encode());
        } else if let Some(window) = owner {
            send_to_ui(window, &Event::BookmarkFailed);
        }
        return;
    };
    let windows: Vec<_> = {
        let mut state = state();
        state.bookmarks = items;
        state.windows.iter().map(|w| w.id).collect()
    };
    for window in windows {
        send_window(window);
    }
    for page in history::library_tabs() {
        send_page(page);
    }
    suggest::bookmarks_changed();

    // Пока шла запись, пользователь мог перейти на другой сайт.
    if let (Some(window), Some(url)) = (owner, show)
        && active(window).is_some_and(|t| t.id == tab && t.url == url)
    {
        let id = state()
            .bookmarks
            .iter()
            .find(|b| b.url.as_deref() == Some(url))
            .map(|b| b.id.clone());
        if let Some(id) = id {
            send_to_ui(window, &Event::BookmarkEditor { id, added: true });
        }
    }
}
