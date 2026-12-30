//! Две вкладки одного окна. Для сравнения читаем только текст открытых страниц.
use super::*;
use encrypt_storage::history::is_recorded;

pub(super) fn pair_tabs(window: WindowId, partner: Option<TabId>) {
    let Some(left) = state().window(window).and_then(|w| w.strip.active_tab()) else {
        return;
    };
    let right = match partner {
        Some(id) if id != left => id,
        Some(_) => return,
        None => {
            let Some(id) = insert_tab(window, tab_to_open(None), Insert::End, false) else {
                return;
            };
            id
        }
    };
    load_tab(right, partner.is_some());
    set_pair(window, Some([left, right]));
    if partner.is_none() {
        activate_tab(right, true);
    }
}

pub(super) fn set_pair(window: WindowId, pair: Option<[TabId; 2]>) {
    let update = {
        let mut state = state();
        let Some(w) = state.window_mut(window) else {
            return;
        };
        if w.content_fullscreen {
            return;
        }
        let mut order = Vec::new();
        if let Some(ids) = pair {
            for id in ids {
                let Some(tab) = w.tabs.iter().find(|t| t.id == id) else {
                    return;
                };
                order.push(tab.view.clone());
            }
        }
        w.pair = pair;
        (w.content.clone(), order)
    };
    if let (Some(panel), order) = update {
        for (index, view) in order.iter().enumerate() {
            panel.reorder_child_view(Some(&mut View::from(view)), index as i32);
        }
    }
    push_tabs(window);
    show_active_tab(window, true);
}

fn source(window: WindowId, id: TabId, pair: [TabId; 2]) -> Option<Frame> {
    let browser = {
        let state = state();
        let w = state.window(window)?;
        if w.visible_pair()? != pair || w.content_fullscreen {
            return None;
        }
        w.browser(id)?
    };
    let frame = browser.main_frame()?;
    let url = CefString::from(&frame.url()).to_string();
    is_recorded(&url).then_some(frame)
}

pub(super) fn compare(window: WindowId, request: u32) {
    let Some(pair) = state().window(window).and_then(WindowState::visible_pair) else {
        return;
    };
    for id in pair {
        let Some(frame) = source(window, id, pair) else {
            continue;
        };
        let url = CefString::from(&frame.url()).to_string();
        let mut visitor = PageText::new(window, id, pair, request, url);
        frame.text(Some(&mut visitor));
    }
}

wrap_string_visitor! {
    struct PageText {
        window: WindowId,
        id: TabId,
        pair: [TabId; 2],
        request: u32,
        url: String,
    }

    impl CefStringVisitor {
        fn visit(&self, string: Option<&CefString>) {
            let Some(frame) = source(self.window, self.id, self.pair) else { return };
            if CefString::from(&frame.url()).to_string() != self.url { return; }
            // Не сохраняем текст в истории и не передаём его страницам или поисковику.
            let text = string.map(|s| s.to_string().chars().take(24000).collect()).unwrap_or_default();
            send_to_ui(self.window, &Event::ComparisonText {request: self.request, id: self.id, text});
        }
    }
}
