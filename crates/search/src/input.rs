//! Разбор ввода адресной строки: открыть адрес или искать.

use std::net::{Ipv4Addr, Ipv6Addr};

use encrypt_core::normalize_user_url;
use url::Url;

use crate::SearchEngine;

/// Что ввёл пользователь.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Адрес в нормальной форме: `http(s)://…` или `about:blank`.
    Url(String),
    /// Поисковый запрос без пробелов по краям.
    Search(String),
}

/// Решает, адрес перед нами или запрос. `None` — ввод пустой.
///
/// Адрес — это `http(s)://…`, `about:blank` или хост без схемы: домен с точкой
/// (в том числе кириллический), `localhost`, IPv4, IPv6 в скобках; возможны порт
/// и путь. Всё остальное — запрос, в том числе `javascript:`, `data:`, `file:`
/// и другие схемы: из адресной строки они не открываются никогда.
pub fn parse_input(input: &str) -> Option<Input> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    Some(match web_address(text) {
        Some(url) => Input::Url(url),
        None => Input::Search(text.to_owned()),
    })
}

/// Куда перейти по вводу: сам адрес или страница поиска. `None` — ввод пустой.
pub fn destination(input: &str, engine: &SearchEngine) -> Option<String> {
    parse_input(input).map(|parsed| match parsed {
        Input::Url(url) => url,
        Input::Search(query) => engine.search_url(&query),
    })
}

fn web_address(text: &str) -> Option<String> {
    if text.contains(char::is_whitespace) {
        return None;
    }
    let normalized = if starts_with_host(text) {
        // core выбирает схему только по хосту с портом: в остатке он принимает
        // `://` и `:` за схему (`example.com/?next=https://…`, `example.com:8080?x`).
        let end = text.find(['/', '?', '#']).unwrap_or(text.len());
        let (host, rest) = text.split_at(end);
        normalize_user_url(host)? + rest
    } else if text.contains("://") || text.eq_ignore_ascii_case("about:blank") {
        // Явная схема: разрешённые отбирает core.
        normalize_user_url(text)?
    } else {
        return None;
    };
    let url = Url::parse(&normalized).ok()?;
    let allowed = match url.scheme() {
        "http" | "https" => url.has_host(),
        _ => url.as_str() == "about:blank",
    };
    allowed.then(|| url.into())
}

/// Начинается ли текст с хоста (без схемы): до первого `/`, `?` или `#`.
fn starts_with_host(text: &str) -> bool {
    let authority = text.split(['/', '?', '#']).next().unwrap_or("");
    if let Some(rest) = authority.strip_prefix('[') {
        return rest.split_once(']').is_some_and(|(ip, port)| {
            ip.parse::<Ipv6Addr>().is_ok()
                && (port.is_empty() || port.strip_prefix(':').is_some_and(is_port))
        });
    }
    let host = match authority.split_once(':') {
        Some((host, port)) if is_port(port) => host,
        Some(_) => return false,
        None => authority,
    };
    host.eq_ignore_ascii_case("localhost") || host.parse::<Ipv4Addr>().is_ok() || is_domain(host)
}

fn is_port(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_digit()) && text.parse::<u16>().is_ok()
}

/// Домен с точкой, у которого последняя часть похожа на зону: буквы или `xn--`.
fn is_domain(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    let Some((_, zone)) = host.rsplit_once('.') else {
        return false;
    };
    let is_label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    };
    let is_punycode = zone
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("xn--"));
    let is_zone =
        is_punycode || (zone.chars().all(char::is_alphabetic) && zone.chars().nth(1).is_some());
    is_zone && host.split('.').all(is_label)
}
