//! Общий вход: запрос к любому провайдеру и список моделей.

use std::time::Duration;

use reqwest::redirect::Policy;
use serde_json::Value;

use crate::error::Remedy;
use crate::event::Source;
use crate::history::{Turn, turns};
use crate::http::{Dialect, Failure, HttpStream, read_body, send};
use crate::openai_chat::ChatDialect;
use crate::openai_responses::ResponsesDialect;
use crate::{
    ApiKey, ChatRequest, ChatStream, Endpoint, Error, ErrorKind, Model, ProviderKind,
    anthropic_api, openai_chat, openai_responses,
};

/// Дольше перед повтором не ждём: лучше сразу показать ошибку и срок.
pub(crate) const MAX_RETRY_WAIT: Duration = Duration::from_secs(10);
/// Предел списка моделей: у OpenRouter их сотни.
pub(crate) const MAX_MODELS: usize = 5_000;
const MAX_MODELS_BODY: usize = 16 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Времена ожидания.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    /// Сколько ждать очередных данных. Локальный сервер может долго загружать
    /// модель, а большая модель — долго думать.
    pub read_timeout: Duration,
    /// Пауза перед первым повтором, если сервер не назвал свою; вторая вдвое дольше.
    pub retry_delay: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            read_timeout: Duration::from_secs(300),
            retry_delay: Duration::from_millis(500),
        }
    }
}

/// Держит соединения с провайдерами. Ключей не хранит. Клонировать дёшево.
#[derive(Debug, Clone)]
pub struct Connector {
    /// Для серверов на этом компьютере: мимо прокси.
    local: reqwest::Client,
    /// Для остальных: только https.
    remote: reqwest::Client,
    settings: Settings,
}

impl Connector {
    /// # Errors
    /// Система не дала настроить TLS.
    pub fn new(settings: Settings) -> Result<Self, Error> {
        let builder = || {
            reqwest::Client::builder()
                .user_agent(concat!("Encrypt/", env!("CARGO_PKG_VERSION")))
                // Перенаправление — ошибка: ключ не уйдёт на другой адрес.
                .redirect(Policy::none())
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(settings.read_timeout)
                // Сжатие задерживает поток.
                .no_gzip()
        };
        let failed = |_| Error::new(ErrorKind::Unavailable, "could not set up TLS");
        // `localhost` не спрашиваем у DNS. Порт 0 — взять порт из адреса.
        let loopback = [
            ([127, 0, 0, 1], 0).into(),
            ([0, 0, 0, 0, 0, 0, 0, 1], 0).into(),
        ];
        Ok(Self {
            local: builder()
                .no_proxy()
                .resolve_to_addrs("localhost", &loopback)
                .build()
                .map_err(failed)?,
            remote: builder().https_only(true).build().map_err(failed)?,
            settings,
        })
    }

    fn http(&self, endpoint: &Endpoint) -> &reqwest::Client {
        if endpoint.is_local() {
            &self.local
        } else {
            &self.remote
        }
    }

    /// Отправляет запрос и ждёт начала ответа.
    ///
    /// Временные сбои до начала ответа повторяются не больше двух раз. Если сервер не
    /// принял старые рассуждения или просьбу показать новые, запрос уходит ещё раз без
    /// них.
    ///
    /// # Errors
    /// Ошибка до начала ответа. Остальные приходят из [`ChatStream::next`].
    pub async fn chat(
        &self,
        endpoint: &Endpoint,
        key: Option<&ApiKey>,
        request: &ChatRequest,
    ) -> Result<ChatStream, Error> {
        check(request)?;
        let mut replay = true;
        let mut thinking = request.show_thinking;
        loop {
            let turns = turns(request, endpoint, replay)?;
            let failure = match self.open(endpoint, key, request, &turns, thinking).await {
                Ok(source) => return Ok(ChatStream::new(source)),
                Err(failure) => failure,
            };
            let has_native = turns.iter().any(|turn| matches!(turn, Turn::Native(_)));
            match failure.remedy {
                Some(Remedy::DropNative) if replay && has_native => replay = false,
                Some(Remedy::DropThinking) if thinking => thinking = false,
                _ => return Err(failure.error),
            }
        }
    }

    async fn open(
        &self,
        endpoint: &Endpoint,
        key: Option<&ApiKey>,
        request: &ChatRequest,
        turns: &[Turn<'_>],
        thinking: bool,
    ) -> Result<Source, Failure> {
        let http = self.http(endpoint);
        let settings = &self.settings;
        let (path, body, dialect) = match endpoint.kind() {
            ProviderKind::Anthropic => {
                let key = required(key)?;
                let stream =
                    anthropic_api::open(http, settings, endpoint, key, request, turns, thinking)
                        .await?;
                return Ok(Source::Anthropic(Box::new(stream)));
            }
            ProviderKind::OpenAi => {
                required(key)?;
                (
                    "/responses",
                    openai_responses::body(request, turns, thinking),
                    Dialect::Responses(ResponsesDialect::new(endpoint.clone())),
                )
            }
            ProviderKind::Compatible => (
                "/chat/completions",
                openai_chat::body(request, turns),
                Dialect::Chat(ChatDialect::new(endpoint.clone())),
            ),
        };
        let response = send(http, settings, endpoint, key, path, Some(&body)).await?;
        let stream = HttpStream::open(response, dialect, key.cloned()).await?;
        Ok(Source::Http(Box::new(stream)))
    }

    /// Список моделей. `None` — сервер его не даёт, имя нужно ввести вручную.
    ///
    /// Подходит и для проверки ключа: лишних денег не стоит.
    ///
    /// # Errors
    /// Те же, что у [`chat`](Self::chat) до начала ответа.
    pub async fn models(
        &self,
        endpoint: &Endpoint,
        key: Option<&ApiKey>,
    ) -> Result<Option<Vec<Model>>, Error> {
        let http = self.http(endpoint);
        let settings = &self.settings;
        if endpoint.kind() == ProviderKind::Anthropic {
            let models = anthropic_api::models(http, settings, endpoint, required(key)?).await;
            return models.map_or_else(without_list, |models| Ok(Some(models)));
        }
        if endpoint.kind() == ProviderKind::OpenAi {
            required(key)?;
        }
        let response = match send(http, settings, endpoint, key, "/models", None).await {
            Ok(response) => response,
            Err(failure) => return without_list(failure),
        };
        let body = read_body(response, MAX_MODELS_BODY).await?;
        let body: Value = serde_json::from_slice(&body)
            .map_err(|_| Error::new(ErrorKind::Address, "the model list is not JSON"))?;
        // Together отдаёт просто массив.
        let list = (body["data"].as_array())
            .or(body.as_array())
            .ok_or_else(|| Error::protocol("the model list has an unknown form"))?;
        let models = list.iter().filter_map(Model::from_openai);
        Ok(Some(models.take(MAX_MODELS).collect()))
    }
}

/// Нет такого адреса — значит, нет и списка.
fn without_list(failure: Failure) -> Result<Option<Vec<Model>>, Error> {
    match failure.status {
        Some(404 | 405 | 501) => Ok(None),
        _ => Err(failure.error),
    }
}

fn required(key: Option<&ApiKey>) -> Result<&ApiKey, Error> {
    key.ok_or_else(|| Error::new(ErrorKind::Auth, "this provider needs a key"))
}

fn check(request: &ChatRequest) -> Result<(), Error> {
    let invalid = |why: &str| Err(Error::new(ErrorKind::InvalidRequest, why));
    if request.model.id.trim().is_empty() {
        return invalid("no model is chosen");
    }
    if request
        .tools
        .iter()
        .any(|t| t.name.is_empty() || !t.input_schema.is_object())
    {
        return invalid("a tool needs a name and an object schema");
    }
    Ok(())
}
