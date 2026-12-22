//! Адрес провайдера.

use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::{Error, ErrorKind};

/// Вид провайдера: от него зависит протокол.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    /// Любой сервер с OpenAI-совместимым Chat Completions.
    Compatible,
}

/// Проверенный адрес провайдера.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    kind: ProviderKind,
    base: Url,
}

impl Endpoint {
    /// Официальный адрес Anthropic.
    ///
    /// # Errors
    /// Не бывает: адрес постоянный.
    pub fn anthropic() -> Result<Self, Error> {
        Self::new(ProviderKind::Anthropic, "https://api.anthropic.com")
    }

    /// Официальный адрес OpenAI.
    ///
    /// # Errors
    /// Не бывает: адрес постоянный.
    pub fn openai() -> Result<Self, Error> {
        Self::new(ProviderKind::OpenAi, "https://api.openai.com/v1")
    }

    /// Проверяет адрес. Для OpenAI и совместимых он включает версию
    /// (`http://localhost:11434/v1`), для Anthropic — нет.
    ///
    /// # Errors
    /// [`ErrorKind::Address`]: не `https` (а `http` — только для `localhost`,
    /// `127.0.0.1` и `[::1]`), есть логин, пароль, параметры или якорь.
    pub fn new(kind: ProviderKind, address: &str) -> Result<Self, Error> {
        let bad = |why: &str| Error::new(ErrorKind::Address, why);
        // Сам адрес в ошибку не попадает: в нём может быть пароль.
        let base = Url::parse(address.trim()).map_err(|_| bad("not a valid URL"))?;
        if !base.username().is_empty() || base.password().is_some() {
            return Err(bad("the address must not contain a login or password"));
        }
        if base.query().is_some() || base.fragment().is_some() {
            return Err(bad("the address must not contain a query or fragment"));
        }
        let endpoint = Self { kind, base };
        match endpoint.base.scheme() {
            "https" => Ok(endpoint),
            "http" if endpoint.is_local() => Ok(endpoint),
            "http" => Err(bad("http is allowed only for this computer")),
            _ => Err(bad("the address must start with https")),
        }
    }

    #[must_use]
    pub fn kind(&self) -> ProviderKind {
        self.kind
    }

    /// Адрес без косой черты в конце.
    #[must_use]
    pub fn address(&self) -> &str {
        self.base.as_str().trim_end_matches('/')
    }

    /// Сервер на этом компьютере.
    #[must_use]
    pub fn is_local(&self) -> bool {
        match self.base.host() {
            Some(Host::Domain(name)) => name == "localhost",
            Some(Host::Ipv4(ip)) => ip == std::net::Ipv4Addr::LOCALHOST,
            Some(Host::Ipv6(ip)) => ip == std::net::Ipv6Addr::LOCALHOST,
            None => false,
        }
    }
}
