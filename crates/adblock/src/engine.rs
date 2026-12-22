//! Движок: разбор списков, решение по запросу, скрытие элементов, готовый вид.

use std::collections::HashSet;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;

use crate::stubs::stubs;

/// Что запрашивает страница.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceType {
    /// Сама страница во вкладке. Никогда не блокируется: иначе переход по ссылке
    /// заканчивался бы пустой вкладкой без объяснения.
    MainFrame,
    SubFrame,
    /// Новое окно или вкладка, открытые страницей: `url` — их адрес, `page_url` —
    /// страница, которая их открыла.
    Popup,
    Stylesheet,
    Script,
    Image,
    Font,
    Media,
    Object,
    /// `fetch` и `XMLHttpRequest`.
    Fetch,
    WebSocket,
    /// `sendBeacon`, `<a ping>`.
    Ping,
    CspReport,
    Other,
}

impl ResourceType {
    /// Имя типа в терминах adblock-rust.
    fn as_filter_type(self) -> &'static str {
        match self {
            Self::MainFrame => "document",
            Self::SubFrame => "subdocument",
            Self::Popup => "popup",
            Self::Stylesheet => "stylesheet",
            Self::Script => "script",
            Self::Image => "image",
            Self::Font => "font",
            Self::Media => "media",
            Self::Object => "object",
            Self::Fetch => "xmlhttprequest",
            Self::WebSocket => "websocket",
            Self::Ping => "ping",
            Self::CspReport => "csp_report",
            Self::Other => "other",
        }
    }
}

/// Запрос страницы за ресурсом. Адреса — в каноническом виде, как их отдаёт
/// Chromium (схема и имя сайта строчными буквами).
#[derive(Debug, Clone, Copy)]
pub struct RequestInfo<'a> {
    pub url: &'a str,
    /// Адрес страницы во вкладке (верхнего уровня), а не вложенного фрейма: по нему
    /// определяются «сторонние» запросы и сайт-исключение. Пустая строка, если
    /// страница неизвестна: запрос считается сторонним.
    pub page_url: &'a str,
    pub resource_type: ResourceType,
}

/// Решение по запросу.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Block,
    /// Отдать вместо ответа заглушку: адрес вида `data:<тип>;base64,…`.
    Redirect(String),
}

/// Что скрыть на странице.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cosmetics {
    /// CSS-селекторы, которым нужен `display: none !important`. По алфавиту.
    pub selectors: Vec<String>,
    /// Процедурные правила в JSON adblock-rust: для них нужен код на странице.
    pub procedural: Vec<String>,
    /// JavaScript, который список просит внедрить. Пусто, пока движку не переданы
    /// скриптлеты: в наборе по умолчанию их нет.
    pub script: Option<String>,
    /// Нужно ли запрашивать общие правила по классам и id страницы
    /// ([`FilterEngine::generic_selectors`]).
    pub generic: bool,
    exceptions: HashSet<String>,
}

/// Почему движок не собран или не загружен.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EngineError {
    /// Готовый движок повреждён или сохранён другой версией: собрать заново.
    Cache(String),
    /// Внутренняя ошибка библиотеки на этих данных.
    Internal,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cache(m) => write!(f, "cannot load the saved engine: {m}"),
            Self::Internal => f.write_str("filter engine failed on this input"),
        }
    }
}

impl std::error::Error for EngineError {}

/// Собранный движок. Не меняется, безопасен для использования из разных потоков.
pub struct FilterEngine {
    engine: adblock::Engine,
}

impl fmt::Debug for FilterEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilterEngine").finish_non_exhaustive()
    }
}

impl FilterEngine {
    /// Собирает движок из текстов списков (формат ABP). Непонятные строки
    /// пропускаются. Долгая операция: вызывать в фоновом потоке.
    pub fn build(lists: impl IntoIterator<Item = String>) -> Result<Self, EngineError> {
        let mut set = FilterSet::new(false);
        for text in lists {
            set.add_filter_list(text, ParseOptions::default());
        }
        let engine =
            guard(|| adblock::Engine::new_with_filter_set(set)).ok_or(EngineError::Internal)?;
        Ok(Self::with_stubs(engine))
    }

    /// Готовый вид для быстрой загрузки через [`FilterEngine::from_saved`].
    pub fn save(&self) -> Vec<u8> {
        self.engine.serialize()
    }

    /// Загружает движок, сохранённый через [`FilterEngine::save`].
    ///
    /// Случайное повреждение ловит контрольная сумма. От намеренной подделки файла
    /// она не защищает: файл должен лежать в профиле пользователя.
    pub fn from_saved(data: &[u8]) -> Result<Self, EngineError> {
        let mut engine = adblock::Engine::default();
        guard(|| engine.deserialize(data))
            .ok_or(EngineError::Internal)?
            .map_err(|e| EngineError::Cache(e.to_string()))?;
        Ok(Self::with_stubs(engine))
    }

    fn with_stubs(mut engine: adblock::Engine) -> Self {
        engine.use_resources(stubs());
        Self { engine }
    }

    /// Решение по запросу. Проверяются только `http(s)` и `ws(s)`.
    pub fn check(&self, request: &RequestInfo<'_>) -> Result<Decision, EngineError> {
        if request.resource_type == ResourceType::MainFrame
            || !has_scheme(request.url, &["http", "https", "ws", "wss"])
            || !(request.page_url.is_empty() || is_web_page(request.page_url))
        {
            return Ok(Decision::Allow);
        }
        guard(|| {
            let Ok(request) = Request::new(
                request.url,
                request.page_url,
                request.resource_type.as_filter_type(),
                "",
            ) else {
                return Decision::Allow;
            };
            let result = self.engine.check_network_request(&request);
            if !result.should_block() {
                return Decision::Allow;
            }
            result.redirect.map_or(Decision::Block, Decision::Redirect)
        })
        .ok_or(EngineError::Internal)
    }

    /// Что скрыть на странице с этим адресом.
    pub fn cosmetics(&self, page_url: &str) -> Result<Cosmetics, EngineError> {
        if !is_web_page(page_url) {
            return Ok(Cosmetics::default());
        }
        let found =
            guard(|| self.engine.url_cosmetic_resources(page_url)).ok_or(EngineError::Internal)?;
        Ok(Cosmetics {
            selectors: sorted(found.hide_selectors),
            procedural: sorted(found.procedural_actions),
            script: Some(found.injected_script).filter(|s| !s.is_empty()),
            generic: !found.generichide,
            exceptions: found.exceptions,
        })
    }

    /// Селекторы общих правил для классов и id, которые встретились на странице.
    /// `page` — результат [`FilterEngine::cosmetics`] для неё.
    pub fn generic_selectors(
        &self,
        page: &Cosmetics,
        classes: &[&str],
        ids: &[&str],
    ) -> Result<Vec<String>, EngineError> {
        if !page.generic {
            return Ok(Vec::new());
        }
        guard(|| {
            self.engine
                .hidden_class_id_selectors(classes, ids, &page.exceptions)
        })
        .ok_or(EngineError::Internal)
    }
}

/// Паника библиотеки на недоверенных данных не должна дойти до кода CEF: через
/// границу FFI она завершила бы весь браузер.
fn guard<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

fn sorted(set: HashSet<String>) -> Vec<String> {
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort_unstable();
    v
}

pub(crate) fn is_web_page(url: &str) -> bool {
    has_scheme(url, &["http", "https"])
}

/// Проверка схемы без разбора адреса: `data:` бывают на мегабайты.
fn has_scheme(url: &str, schemes: &[&str]) -> bool {
    url.split_once("://")
        .is_some_and(|(s, _)| schemes.contains(&s))
}
