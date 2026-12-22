//! HTTP для OpenAI и совместимых серверов: отправка, повторы, чтение потока.

use std::collections::VecDeque;
use std::time::Duration;

use reqwest::header::{CONTENT_TYPE, HeaderMap};
use reqwest::{Method, Response};
use serde_json::Value;

use crate::connector::{MAX_RETRY_WAIT, Settings};
use crate::error::{Remedy, ServerError};
use crate::openai_chat::ChatDialect;
use crate::openai_responses::ResponsesDialect;
use crate::sse::SseDecoder;
use crate::{ApiKey, Endpoint, Error, ErrorKind, Event};

const MAX_RETRIES: u32 = 2;
const MAX_ERROR_BODY: usize = 256 * 1024;

/// Неудача до начала ответа.
#[derive(Debug)]
pub(crate) struct Failure {
    pub error: Error,
    /// HTTP-статус, если сервер ответил.
    pub status: Option<u16>,
    pub remedy: Option<Remedy>,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self {
            error,
            status: None,
            remedy: None,
        }
    }
}

/// Отправляет запрос и ждёт заголовки. Повторы — только здесь, до первого события.
pub(crate) async fn send(
    client: &reqwest::Client,
    settings: &Settings,
    endpoint: &Endpoint,
    key: Option<&ApiKey>,
    path: &str,
    body: Option<&Value>,
) -> Result<Response, Failure> {
    let method = if body.is_some() {
        Method::POST
    } else {
        Method::GET
    };
    let url = format!("{}{path}", endpoint.address());
    let mut retries = 0;
    loop {
        let mut request = client.request(method.clone(), &url);
        if let Some(key) = key {
            // Помечает заголовок секретным: в `Debug` его не видно.
            request = request.bearer_auth(key.expose());
        }
        if let Some(body) = body {
            request = (request.header(CONTENT_TYPE, "application/json")).body(body.to_string());
        }
        let (failure, may_retry, wait) = match request.send().await {
            Ok(response) if response.status().is_success() => return Ok(response),
            Ok(response) => {
                let wait = retry_after(response.headers());
                let allowed = header(response.headers(), "x-should-retry") != Some("false");
                let mut error = read_error(response).await;
                error.retry_after = wait;
                let (status, remedy) = (error.status, error.remedy());
                let error = error.into_error(key);
                let temporary = matches!(
                    error.kind,
                    ErrorKind::RateLimited { .. } | ErrorKind::Unavailable
                );
                (
                    Failure {
                        error,
                        status,
                        remedy,
                    },
                    temporary && allowed,
                    wait,
                )
            }
            Err(error) => {
                let detail = if error.is_timeout() {
                    "the server did not answer in time"
                } else {
                    "could not reach the server"
                };
                // Запрос, ушедший на сервер, не повторяем: за него могли взять деньги.
                // Локальный сервер, который не отвечает, просто не запущен.
                let retry = error.is_connect() && !endpoint.is_local();
                let error = Error::new(ErrorKind::Unavailable, detail);
                (error.into(), retry, None)
            }
        };
        let wait = wait.unwrap_or(settings.retry_delay * 2_u32.pow(retries));
        if !may_retry || retries == MAX_RETRIES || wait > MAX_RETRY_WAIT {
            return Err(failure);
        }
        tokio::time::sleep(wait).await;
        retries += 1;
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Пауза, которую просит сервер. Дату вместо секунд OpenAI-серверы не присылают.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let number = |name| header(headers, name)?.trim().parse::<f64>().ok();
    let seconds = number("retry-after-ms")
        .map(|ms| ms / 1000.0)
        .or_else(|| number("retry-after"))?;
    Duration::try_from_secs_f64(seconds).ok()
}

async fn read_error(response: Response) -> ServerError {
    let status = Some(response.status().as_u16());
    let body = read_body(response, MAX_ERROR_BODY)
        .await
        .unwrap_or_default();
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    ServerError::parse(status, &body)
}

/// Читает тело не длиннее `limit`.
pub(crate) async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    while let Some(chunk) = (response.chunk().await).map_err(|_| Error::interrupted())? {
        if body.len() + chunk.len() > limit {
            return Err(Error::protocol("the reply is too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Протокол поверх SSE.
#[derive(Debug)]
pub(crate) enum Dialect {
    Chat(ChatDialect),
    Responses(ResponsesDialect),
}

/// Поток SSE от сервера.
pub(crate) struct HttpStream {
    response: Response,
    decoder: SseDecoder,
    dialect: Dialect,
    /// Нужен, только чтобы вырезать его из текста ошибок.
    key: Option<ApiKey>,
}

impl HttpStream {
    pub(crate) async fn open(
        response: Response,
        dialect: Dialect,
        key: Option<ApiKey>,
    ) -> Result<Self, Error> {
        let kind = header(response.headers(), CONTENT_TYPE.as_str()).unwrap_or_default();
        if kind.contains("html") {
            return Err(Error::new(ErrorKind::Address, "this is a web page"));
        }
        if kind.contains("json") && !kind.contains("event-stream") {
            // Ошибка со статусом 200 или сервер, который не умеет поток.
            let body = read_body(response, MAX_ERROR_BODY).await?;
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            return Err(if body["error"].is_null() {
                Error::protocol("the server does not stream replies")
            } else {
                ServerError::parse(None, &body).into_error(key.as_ref())
            });
        }
        Ok(Self {
            response,
            decoder: SseDecoder::default(),
            dialect,
            key,
        })
    }

    /// Читает следующий кусок; `true` — ответ закончен.
    pub(crate) async fn advance(&mut self, out: &mut VecDeque<Event>) -> Result<bool, Error> {
        let chunk = match self.response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) | Err(_) => {
                return match &mut self.dialect {
                    Dialect::Chat(chat) => chat.closed(out).map(|()| true),
                    Dialect::Responses(_) => Err(Error::interrupted()),
                };
            }
        };
        let mut events = Vec::new();
        // Готовые события отдаём, даже если дальше в этом же куске ошибка.
        let decoded = self.decoder.push(&chunk, &mut events);
        for data in events {
            let key = self.key.as_ref();
            let done = match &mut self.dialect {
                Dialect::Chat(chat) => chat.event(&data, key, out)?,
                Dialect::Responses(responses) => responses.event(&data, key, out)?,
            };
            if done {
                return Ok(true);
            }
        }
        decoded.map(|()| false)
    }
}
