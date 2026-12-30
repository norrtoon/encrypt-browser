//! Разрешения основного фрейма. CEF вызывает все обработчики на UI-потоке.
use super::*;
use encrypt_ipc::permissions::{Capture, Decision, Kind, Request, Rule, Sites};
use std::{cell::RefCell, collections::BTreeMap};

const KEY: &str = "sitePermissions";

enum Reply {
    Devices(MediaAccessCallback, u32),
    Prompt(PermissionPromptCallback, u64),
}

impl Reply {
    fn finish(self, allow: Option<bool>) {
        match self {
            Self::Devices(cb, mask) => {
                if allow == Some(true) {
                    cb.cont(mask)
                } else {
                    cb.cancel()
                }
            }
            Self::Prompt(cb, _) => cb.cont(match allow {
                Some(true) => PermissionRequestResult::ACCEPT,
                Some(false) => PermissionRequestResult::DENY,
                None => PermissionRequestResult::DISMISS,
            }),
        }
    }
}

struct Pending {
    window: WindowId,
    browser: Browser,
    request: Request,
    reply: Reply,
}

#[derive(Default)]
struct Permissions {
    next: u64,
    saved: Sites,
    temporary: BTreeMap<TabId, (String, Vec<Kind>)>,
    pending: BTreeMap<TabId, Pending>,
    captures: BTreeMap<TabId, Capture>,
}

thread_local! {
    static DATA: RefCell<Permissions> = RefCell::default();
}

pub(super) fn load(store: &Settings) {
    DATA.with_borrow_mut(|data| data.saved = store.get(KEY).unwrap_or_default());
}

pub(super) fn shutdown() {
    drop(DATA.take());
}

pub(super) fn sites() -> Sites {
    DATA.with_borrow(|data| data.saved.clone())
}

fn save() {
    let saved = sites();
    if let Some(store) = state().prefs.store.as_mut()
        && let Err(err) = store.set(KEY, &saved)
    {
        eprintln!("[encrypt] permissions: {err}");
    }
    settings::push_sites();
}

// Chromium запоминает решения собственных диалогов. При сбросе снимаем и его правило.
fn reset_native(host: &str, kind: Kind) {
    let ty = match kind {
        Kind::Location => ContentSettingTypes::GEOLOCATION,
        Kind::Notifications => ContentSettingTypes::NOTIFICATIONS,
        _ => return,
    };
    if let Some(context) = request_context_get_global_context() {
        let url = CefString::from(host);
        context.set_content_setting(Some(&url), Some(&url), ty, ContentSettingValues::DEFAULT);
        if kind == Kind::Location {
            context.set_website_setting(
                Some(&url),
                Some(&url),
                ContentSettingTypes::GEOLOCATION_WITH_OPTIONS,
                None,
            );
        }
    }
}

pub(super) fn set_rule(host: String, kind: Kind, value: Rule) {
    let changed = DATA.with_borrow_mut(|data| {
        let Some(rules) = data.saved.get_mut(&host) else {
            return false;
        };
        if !rules.contains_key(&kind) {
            return false;
        }
        if value == Rule::Ask {
            rules.remove(&kind);
            if rules.is_empty() {
                data.saved.remove(&host);
            }
        } else {
            rules.insert(kind, value);
        }
        true
    });
    if changed {
        invalidate(&host, &[kind]);
        reset_native(&host, kind);
        save();
    }
}

pub(super) fn forget(host: &str) {
    if let Some(rules) = DATA.with_borrow_mut(|data| data.saved.remove(host)) {
        invalidate(host, &[]);
        for kind in rules.keys() {
            reset_native(host, *kind);
        }
        save();
    }
}

fn invalidate(host: &str, kinds: &[Kind]) {
    let tabs = DATA.with_borrow_mut(|data| {
        data.temporary.retain(|_, (h, granted)| {
            if h != host {
                return true;
            }
            granted.retain(|kind| !kinds.is_empty() && !kinds.contains(kind));
            !granted.is_empty()
        });
        data.pending
            .iter()
            .filter_map(|(tab, p)| (p.request.host == host).then_some(*tab))
            .collect::<Vec<_>>()
    });
    for tab in tabs {
        cancel(tab);
    }
}

fn devices(mask: u32) -> Option<Vec<Kind>> {
    let audio = MediaAccessPermissionTypes::DEVICE_AUDIO_CAPTURE.get_raw();
    let video = MediaAccessPermissionTypes::DEVICE_VIDEO_CAPTURE.get_raw();
    if mask == video {
        Some(vec![Kind::Camera])
    } else if mask == audio {
        Some(vec![Kind::Microphone])
    } else if mask == audio | video {
        Some(vec![Kind::Camera, Kind::Microphone])
    } else {
        None
    }
}

fn site(url: &str) -> Option<String> {
    let origin = origin_of(url)?;
    let local = origin
        .strip_prefix("http://")
        .is_some_and(|host| matches!(host.split(':').next(), Some("localhost" | "127.0.0.1")));
    (origin.is_ascii() && !origin.contains('@') && (origin.starts_with("https://") || local))
        .then_some(origin)
}

fn current(tab: TabId, browser: &Browser, host: &str) -> Option<WindowId> {
    let (id, window, active) = {
        let state = state();
        let w = state.active_window()?;
        if w.closing || w.content_fullscreen || w.strip.active_tab() != Some(tab) {
            return None;
        }
        (w.id, w.window.clone()?, w.active_browser())
    };
    let frame = browser.main_frame()?;
    (same(browser, active.as_ref())
        && window.is_active() != 0
        && frame.is_valid() != 0
        && site(&CefString::from(&frame.url()).to_string()).as_deref() == Some(host))
    .then_some(id)
}

impl Permissions {
    // При совместном запросе не меняем ранее выданное разрешение второго устройства.
    fn missing(&self, tab: TabId, host: &str, kinds: Vec<Kind>) -> Option<Vec<Kind>> {
        let mut missing = Vec::new();
        for kind in kinds {
            match self.saved.get(host).and_then(|map| map.get(&kind)) {
                Some(Rule::Deny) => return None,
                Some(Rule::Allow) => (),
                _ if self
                    .temporary
                    .get(&tab)
                    .is_some_and(|(h, k)| h == host && k.contains(&kind)) => {}
                _ => missing.push(kind),
            }
        }
        Some(missing)
    }
}

fn ask(tab: TabId, browser: &Browser, host: String, kinds: Vec<Kind>, reply: Reply) {
    let Some(window) = current(tab, browser, &host) else {
        return reply.finish(None);
    };
    let location = kinds == [Kind::Location];
    let Some(kinds) = DATA.with_borrow(|d| d.missing(tab, &host, kinds)) else {
        return reply.finish(Some(false));
    };
    if kinds.is_empty() {
        let temporary_location = location
            && DATA.with_borrow(|d| {
                d.temporary
                    .get(&tab)
                    .is_some_and(|(origin, k)| origin == &host && k.contains(&Kind::Location))
            });
        reply.finish(Some(true));
        if temporary_location {
            reset_native(&host, Kind::Location);
        }
        return;
    }
    if DATA.with_borrow(|d| d.pending.contains_key(&tab)) {
        return reply.finish(None);
    }
    DATA.with_borrow_mut(|d| {
        d.next += 1;
        let request = Request {
            id: d.next.to_string(),
            host,
            kinds,
        };
        d.pending.insert(
            tab,
            Pending {
                window,
                browser: browser.clone(),
                reply,
                request,
            },
        );
    });
    popup::dismiss(window);
    sync(window);
}

pub(super) fn sync(window: WindowId) {
    let (active, tabs) = {
        let state = state();
        let Some(w) = state.window(window) else {
            return;
        };
        (
            w.strip.active_tab(),
            w.strip.tabs().iter().map(|t| t.id).collect::<Vec<_>>(),
        )
    };
    let stale = DATA.with_borrow(|d| {
        d.pending
            .iter()
            .find_map(|(id, p)| (p.window == window && Some(*id) != active).then_some(*id))
    });
    if let Some(tab) = stale {
        cancel(tab);
    }
    let event = DATA.with_borrow(|d| Event::Permissions {
        request: active
            .and_then(|id| d.pending.get(&id))
            .filter(|p| p.window == window)
            .map(|p| p.request.clone()),
        captures: tabs
            .iter()
            .filter_map(|id| d.captures.get(id).cloned())
            .collect(),
    });
    send_to_ui(window, &event);
}

pub(super) fn decide(window: WindowId, id: &str, decision: Decision) {
    let Some((tab, p)) = DATA.with_borrow_mut(|d| {
        let tab = *d
            .pending
            .iter()
            .find(|(_, p)| p.window == window && p.request.id == id)?
            .0;
        Some((tab, d.pending.remove(&tab)?))
    }) else {
        return;
    };
    sync(window);
    let Request { host, kinds, .. } = p.request;
    if current(tab, &p.browser, &host) != Some(window)
        || (decision == Decision::Once && kinds.contains(&Kind::Notifications))
    {
        return p.reply.finish(None);
    }
    let allow = decision != Decision::Deny;
    if decision == Decision::Once {
        DATA.with_borrow_mut(|d| {
            d.temporary
                .entry(tab)
                .or_insert_with(|| (host.clone(), Vec::new()))
                .1
                .extend(&kinds)
        });
    } else {
        invalidate(&host, &kinds);
        DATA.with_borrow_mut(|d| {
            let rules = d.saved.entry(host.clone()).or_default();
            for kind in &kinds {
                rules.insert(*kind, if allow { Rule::Allow } else { Rule::Deny });
            }
        });
        save();
    }
    p.reply.finish(Some(allow));
    if decision == Decision::Once && kinds.contains(&Kind::Location) {
        reset_native(&host, Kind::Location);
    }
}

pub(super) fn cancel(tab: TabId) {
    if let Some(p) = DATA.with_borrow_mut(|d| d.pending.remove(&tab)) {
        sync(p.window);
        p.reply.finish(None);
    }
}

pub(super) fn navigated(tab: TabId, url: &str) {
    let host = site(url);
    DATA.with_borrow_mut(|d| {
        if d.temporary
            .get(&tab)
            .is_some_and(|(h, _)| Some(h) != host.as_ref())
        {
            d.temporary.remove(&tab);
        }
    });
    cancel(tab);
}

pub(super) fn closed(tab: TabId) {
    DATA.with_borrow_mut(|d| {
        d.temporary.remove(&tab);
        d.captures.remove(&tab);
    });
    cancel(tab);
}

pub(super) fn capture(tab: TabId, camera: bool, microphone: bool) {
    DATA.with_borrow_mut(|d| {
        if camera || microphone {
            d.captures.insert(
                tab,
                Capture {
                    tab,
                    camera,
                    microphone,
                },
            );
        } else {
            d.captures.remove(&tab);
        }
    });
    let window = state().window_of(tab).map(|w| w.id);
    if let Some(window) = window {
        sync(window);
    }
}

wrap_permission_handler! {
    pub(super) struct SitePermissions { tab: u64, }
    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            origin: Option<&CefString>,
            mask: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> i32 {
            let Some(cb) = callback else { return 0 };
            if let (Some(tab), Some(browser), Some(frame), Some(host), Some(kinds)) = (
                tab_id(self.tab),
                browser,
                frame,
                origin.and_then(|s| site(&s.to_string())),
                devices(mask),
            ) && frame.is_valid() != 0
                && frame.is_main() != 0
            {
                ask(tab, browser, host, kinds, Reply::Devices(cb.clone(), mask));
            } else {
                cb.cancel();
            }
            1
        }
        fn on_show_permission_prompt(
            &self,
            browser: Option<&mut Browser>,
            prompt_id: u64,
            origin: Option<&CefString>,
            mask: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> i32 {
            let Some(cb) = callback else { return 0 };
            let kind = if mask == PermissionRequestTypes::GEOLOCATION.get_raw() {
                Some(Kind::Location)
            } else if mask == PermissionRequestTypes::NOTIFICATIONS.get_raw() {
                Some(Kind::Notifications)
            } else {
                None
            };
            if let (Some(tab), Some(browser), Some(host), Some(kind)) = (
                tab_id(self.tab),
                browser,
                origin.and_then(|s| site(&s.to_string())),
                kind,
            ) {
                ask(
                    tab,
                    browser,
                    host,
                    vec![kind],
                    Reply::Prompt(cb.clone(), prompt_id),
                );
            } else {
                cb.cont(PermissionRequestResult::DISMISS);
            }
            1
        }
        fn on_dismiss_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            _result: PermissionRequestResult,
        ) {
            let Some(tab) = tab_id(self.tab) else { return };
            let removed = DATA.with_borrow_mut(|data| {
                let pending = data.pending.get(&tab)?;
                if matches!(&pending.reply, Reply::Prompt(_, id) if *id == prompt_id) {
                    data.pending.remove(&tab)
                } else {
                    None
                }
            });
            if let Some(p) = removed {
                sync(p.window);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_access_is_scoped_to_tab_and_origin() {
        let host = "https://example.org";
        let mut data = Permissions::default();
        data.temporary
            .insert(TabId(1), (host.into(), vec![Kind::Camera]));
        for (tab, origin) in [(TabId(2), host), (TabId(1), "https://example.org:8443")] {
            assert_eq!(
                data.missing(tab, origin, vec![Kind::Camera]),
                Some(vec![Kind::Camera])
            );
        }
        let both = vec![Kind::Camera, Kind::Microphone];
        assert_eq!(
            data.missing(TabId(1), host, both.clone()),
            Some(vec![Kind::Microphone])
        );
        data.saved
            .entry(host.into())
            .or_default()
            .insert(Kind::Microphone, Rule::Deny);
        assert_eq!(data.missing(TabId(1), host, both), None);
    }

    #[test]
    fn unrelated_answer_preserves_temporary_grant() {
        let host = "https://example.org";
        DATA.with_borrow_mut(|d| {
            d.temporary
                .insert(TabId(1), (host.into(), vec![Kind::Camera, Kind::Location]));
        });
        invalidate(host, &[Kind::Location]);
        assert_eq!(
            DATA.with_borrow(|d| d.temporary[&TabId(1)].1.clone()),
            vec![Kind::Camera]
        );
        navigated(TabId(1), "https://other.org");
        assert!(DATA.with_borrow(|d| d.temporary.is_empty()));
    }

    #[test]
    fn requests_only_named_devices() {
        assert_eq!(devices(1), Some(vec![Kind::Microphone]));
        assert_eq!(devices(2), Some(vec![Kind::Camera]));
        assert_eq!(devices(3), Some(vec![Kind::Camera, Kind::Microphone]));
        for mask in [0, 4, 8, 9, 15, u32::MAX] {
            assert_eq!(devices(mask), None);
        }
    }

    #[test]
    fn identifies_site_without_path_or_credentials() {
        assert_eq!(
            site("https://example.org:8443/chat?private").as_deref(),
            Some("https://example.org:8443")
        );
        for url in [
            "http://example.org",
            "http://localhost.example.org",
            "file:///x",
            "https://a@b",
            "null",
        ] {
            assert_eq!(site(url), None);
        }
    }
}
