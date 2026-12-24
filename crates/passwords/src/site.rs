//! Сайт, к которому относится пароль, и правило «какой пароль какому сайту».

use std::fmt;

use url::{Host, Url};

/// Адрес сайта без пути: схема, хост и порт. Только `http` и `https`.
///
/// Хост хранится так, как его видит сеть: строчными буквами и в punycode. Поэтому
/// `аpple.com` с кириллической «а» — другой сайт, а не похожая строка.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Site {
    origin: String,
    host: String,
    https: bool,
    /// Часть, которой владеет один хозяин: `example.co.uk`, `user.github.io`.
    /// Нет у IP-адресов, `localhost`, внутренних имён и самих общих суффиксов.
    domain: Option<String>,
}

/// Насколько сайт пароля совпал с открытым. Порядок — от точного к общему.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    /// Тот же сайт: схема, хост и порт.
    Exact,
    /// Тот же хост, но другой порт, или пароль сохранён ещё на `http`.
    SameHost,
    /// Другой адрес того же домена. Перед заполнением покажи, откуда пароль.
    SameDomain,
}

impl Site {
    /// Разбирает адрес страницы. `None` — не сайт: другая схема или нет хоста.
    #[must_use]
    pub fn parse(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let https = match url.scheme() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let host = url.host()?;
        let domain = match host {
            Host::Domain(name) => psl::domain(name.as_bytes())
                // Незнакомый суффикс — внутреннее имя сети, хозяев там не различить.
                .filter(|domain| domain.suffix().is_known())
                .and_then(|domain| std::str::from_utf8(domain.as_bytes()).ok())
                .map(str::to_owned),
            Host::Ipv4(_) | Host::Ipv6(_) => None,
        };
        Some(Self {
            origin: url.origin().ascii_serialization(),
            host: host.to_string(),
            https,
            domain,
        })
    }

    /// Адрес вида `https://example.com:8443`, всегда латиницей. Личные данные: не
    /// пиши его в логи.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.origin
    }

    /// Хост без схемы и порта.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Подходит ли пароль этого сайта странице `page`.
    ///
    /// На `http` подходит только пароль, сохранённый там же: такую страницу может
    /// подменить любой в той же сети.
    #[must_use]
    pub fn match_page(&self, page: &Self) -> Option<Match> {
        if self.origin == page.origin {
            return Some(Match::Exact);
        }
        if !page.https {
            return None;
        }
        // Без домена (IP, localhost) порты — это разные программы.
        let domain = self.domain.as_ref()?;
        if page.domain.as_ref() != Some(domain) {
            None
        } else if self.host == page.host {
            Some(Match::SameHost)
        } else {
            Some(Match::SameDomain)
        }
    }
}

/// Сайты — личные данные, в отладочный вывод они не попадают.
impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Site(…)")
    }
}
