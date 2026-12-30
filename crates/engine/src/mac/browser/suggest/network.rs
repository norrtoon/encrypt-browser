//! Один сетевой поток на время ввода. История и вкладки сюда не передаются.
use std::io::Read;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use encrypt_search::{BuiltinEngine, EngineId, Input, SearchSettings, parse_input};
use reqwest::blocking::Client;

use super::Job;

pub(super) struct Request {
    id: u32,
    engine: BuiltinEngine,
    text: String,
}

fn endpoint(engine: BuiltinEngine) -> Option<&'static str> {
    match engine {
        BuiltinEngine::Google => {
            Some("https://suggestqueries.google.com/complete/search?client=firefox&q=")
        }
        BuiltinEngine::DuckDuckGo => Some("https://duckduckgo.com/ac/?type=list&q="),
        BuiltinEngine::Yandex => Some("https://suggest.yandex.ru/suggest-ff.cgi?part="),
        BuiltinEngine::Brave => Some("https://search.brave.com/api/suggest?q="),
        _ => None,
    }
}

pub(super) fn request(
    settings: &SearchSettings,
    private: bool,
    id: u32,
    text: &str,
) -> Option<Request> {
    if private || !settings.network_suggestions || text.len() > 256 {
        return None;
    }
    let EngineId::Builtin(engine) = settings.selected_id() else {
        return None;
    };
    endpoint(engine)?;
    let Input::Search(text) = parse_input(text)? else {
        return None;
    };
    // Даже неполные адреса и пути не отправляем.
    if text.chars().count() < 3
        || text.contains(['.', '/', '\\', '@', ':', '?', '=', '#'])
        || text.chars().any(char::is_control)
    {
        return None;
    }
    Some(Request { id, engine, text })
}

pub(super) fn start(jobs: Sender<Job>) -> Sender<Option<Request>> {
    let (sender, queue) = channel::<Option<Request>>();
    let _ = std::thread::Builder::new()
        .name("search-suggestions".into())
        .spawn(move || {
            let mut client = None;
            while let Ok(mut pending) = queue.recv() {
                while let Some(query) = pending {
                    match queue.recv_timeout(Duration::from_millis(250)) {
                        Ok(next) => pending = next,
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {
                            let client = client.get_or_insert_with(|| {
                                Client::builder()
                                    .redirect(reqwest::redirect::Policy::none())
                                    .timeout(Duration::from_millis(1500))
                                    .build()
                                    .ok()
                            });
                            if let Some(rows) = client.as_ref().and_then(|c| fetch(c, &query))
                                && !rows.is_empty()
                            {
                                let _ = jobs.send(Job::Network(query.id, query.engine, rows));
                            }
                            break;
                        }
                    }
                }
            }
        });
    sender
}

fn fetch(client: &Client, query: &Request) -> Option<Vec<String>> {
    let mut url = reqwest::Url::parse(endpoint(query.engine)?).ok()?;
    let mut params: Vec<_> = url.query_pairs().into_owned().collect();
    params.last_mut()?.1.clone_from(&query.text);
    url.query_pairs_mut().clear().extend_pairs(params);
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    response.take(65537).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 65536 {
        return None;
    }
    parse(&bytes, &query.text)
}

fn parse(bytes: &[u8], text: &str) -> Option<Vec<String>> {
    let data: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let mut rows = Vec::new();
    for title in data
        .get(1)?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str())
        .map(str::trim)
    {
        if title.is_empty()
            || title.len() > 256
            || title == text
            || title.chars().any(char::is_control)
            || title.contains(['\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}'])
            || rows.iter().any(|row| row == title)
        {
            continue;
        }
        rows.push(title.to_owned());
        if rows.len() == 4 {
            break;
        }
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_opted_in_regular_searches() {
        let mut prefs = SearchSettings::default();
        assert!(request(&prefs, false, 1, "погода").is_none());
        prefs.network_suggestions = true;
        assert!(request(&prefs, true, 1, "погода").is_none());
        for text in [
            "go",
            "localhost",
            "https://example.org",
            "/tmp/file",
            "a@b",
            "example.",
            "token=value",
        ] {
            assert!(request(&prefs, false, 1, text).is_none(), "{text}");
        }
        assert!(request(&prefs, false, 1, "погода").is_some());
        prefs.select(EngineId::Builtin(BuiltinEngine::Bing));
        assert!(request(&prefs, false, 1, "погода").is_none());
    }

    #[test]
    fn bounded_unique_text_only() {
        assert_eq!(
            parse(br#"["a",["a",1,"","b","b","c","d","e","f"]]"#, "a").unwrap_or_default(),
            ["b", "c", "d", "e"]
        );
        assert!(parse(b"<html>", "a").is_none());
    }
}
