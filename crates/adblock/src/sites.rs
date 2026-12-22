//! Сайты, на которых блокировщик выключен.
//!
//! # Как считаются поддомены
//!
//! - `example.com` выключает блокировку на `example.com` и всех его поддоменах
//!   (`www.example.com`, `a.b.example.com`), но не на `notexample.com`.
//! - `news.example.com` действует на него и его поддомены, но не на `example.com`
//!   и не на соседние поддомены.
//! - Начальный `www.` при добавлении отбрасывается: выключив на
//!   `www.example.com`, человек имеет в виду весь сайт.
//! - Общий суффикс (`com`, `co.uk`, `github.io`), IP-адрес и имя без точки
//!   (`localhost`) действуют только на точно такой же адрес: `github.io` не
//!   выключает блокировку на чужих `*.github.io`.
//!
//! Схема, порт и путь не важны, регистр тоже. Имена на национальных языках
//! приводятся к punycode. Учитывается адрес страницы во вкладке, а не фрейма.

use std::collections::BTreeMap;

use adblock::url_parser::parse_url;

/// Набор сайтов-исключений. Хранит его вызывающий код: [`SiteExceptions::iter`]
/// отдаёт имена, из которых набор собирается обратно.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteExceptions {
    /// Имя → действует ли на поддомены.
    hosts: BTreeMap<String, bool>,
}

impl SiteExceptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Добавляет сайт по имени (`example.com`) или адресу страницы. `false`, если
    /// имя сайта определить нельзя.
    pub fn add(&mut self, site: &str) -> bool {
        let Some(host) = site_host(site) else {
            return false;
        };
        let with_subdomains = has_own_subdomains(&host);
        self.hosts.insert(host, with_subdomains);
        true
    }

    /// Снова включает блокировку на странице: убирает все записи, которые на неё
    /// действуют. `false`, если таких не было.
    pub fn remove(&mut self, site: &str) -> bool {
        let Some(host) = site_host(site) else {
            return false;
        };
        let before = self.hosts.len();
        self.hosts
            .retain(|entry, subdomains| !covers(entry, *subdomains, &host));
        self.hosts.len() != before
    }

    /// Выключена ли блокировка на странице с этим адресом.
    pub fn contains(&self, page_url: &str) -> bool {
        // Пустой набор — обычный случай, адрес тогда не разбирается.
        !self.hosts.is_empty()
            && site_host(page_url).is_some_and(|host| {
                suffixes(&host).any(|(suffix, exact)| {
                    self.hosts
                        .get(suffix)
                        .is_some_and(|subdomains| exact || *subdomains)
                })
            })
    }

    /// Имена сайтов по алфавиту.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.hosts.keys().map(String::as_str)
    }
}

impl<S: AsRef<str>> FromIterator<S> for SiteExceptions {
    fn from_iter<I: IntoIterator<Item = S>>(iter: I) -> Self {
        let mut out = Self::new();
        for site in iter {
            out.add(site.as_ref());
        }
        out
    }
}

fn covers(entry: &str, subdomains: bool, host: &str) -> bool {
    suffixes(host).any(|(s, exact)| s == entry && (exact || subdomains))
}

/// `a.b.c` → (`a.b.c`, true), (`b.c`, false), (`c`, false).
fn suffixes(host: &str) -> impl Iterator<Item = (&str, bool)> {
    std::iter::once((host, true)).chain(
        host.match_indices('.')
            .map(|(dot, _)| (&host[dot + 1..], false)),
    )
}

/// Имя сайта в нижнем регистре и punycode, без `www.` и точки в конце.
fn site_host(site: &str) -> Option<String> {
    let site = site.trim();
    let parsed = if site.contains("://") {
        parse_url(site)?
    } else {
        parse_url(&format!("https://{site}/"))?
    };
    let host = parsed.hostname().trim_end_matches('.').to_ascii_lowercase();
    let host = match host.strip_prefix("www.") {
        Some(rest) if rest.contains('.') => rest.to_owned(),
        _ => host,
    };
    (!host.is_empty()).then_some(host)
}

/// Принадлежат ли поддомены имени тому же владельцу. Для общего суффикса,
/// IP-адреса и `localhost` — нет.
fn has_own_subdomains(host: &str) -> bool {
    if host.starts_with('[') || host.parse::<std::net::Ipv4Addr>().is_ok() {
        return false;
    }
    // Если регистрируемый домен `x.<host>` — он сам целиком, то `host` — суффикс.
    parse_url(&format!("https://x.{host}/")).is_some_and(|u| u.domain() != u.hostname())
}
