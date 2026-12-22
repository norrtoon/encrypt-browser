//! Anthropic: Messages API через официальный SDK.
//!
//! SDK сам повторяет запрос до начала ответа, разбирает поток и собирает сообщение.

use std::collections::{BTreeMap, VecDeque};

use anthropic::streaming::MessageStream;
use anthropic::transport::{AttemptOptions, Body, HttpClient, TransportError};
use anthropic::types::messages::{
    CacheControl, ContentBlockDelta, ContentBlockStartEventContentBlock as StartedBlock,
    MessageCreateParams, MessageParam, MessageStreamEvent, ThinkingConfigParam, Tool,
    ToolInputSchema,
};
use anthropic::{CallError, Client, StreamError};
use http::HeaderValue;
use serde_json::{Value, json};

use crate::connector::{MAX_MODELS, MAX_RETRY_WAIT, Settings};
use crate::error::ServerError;
use crate::event::{MAX_TOOL_CALLS, RawCall, StopReason, finish_calls, push_done, truncated_call};
use crate::history::Turn;
use crate::http::Failure;
use crate::key::clean;
use crate::{
    ApiKey, AssistantMessage, ChatRequest, Endpoint, Error, ErrorKind, Event, Model, NativeBlocks,
    ThinkingSupport, Usage,
};

/// Предел ответа, если о модели ничего не известно: его принимают все нынешние.
const DEFAULT_MAX_TOKENS: u64 = 32_000;
/// Больше не просим и у моделей, которые могут: ответ в чате короче.
const USUAL_MAX_TOKENS: u64 = 64_000;
/// Токены на рассуждения для моделей, которым нужно число.
const THINKING_BUDGET: u64 = 8_000;
const MIN_THINKING_BUDGET: u64 = 1_024;

const MAX_EVENT: usize = 16 * 1024 * 1024;
const MAX_TOTAL: usize = 64 * 1024 * 1024;

/// Транспорт SDK поверх общего HTTP-клиента.
///
/// SDK ждёт перед повтором столько, сколько велит сервер, хоть час. Долгую паузу
/// запрещаем: пользователь должен увидеть ошибку сразу.
#[derive(Clone)]
struct Transport(reqwest::Client);

impl HttpClient for Transport {
    async fn send(
        &self,
        request: http::Request<Body>,
        options: AttemptOptions,
    ) -> Result<http::Response<Body>, TransportError> {
        let mut response = HttpClient::send(&self.0, request, options).await?;
        let headers = response.headers_mut();
        let long_wait = (headers.get("retry-after"))
            .and_then(|value| value.to_str().ok()?.trim().parse::<f64>().ok())
            .is_some_and(|seconds| seconds > MAX_RETRY_WAIT.as_secs_f64());
        if long_wait {
            headers.insert("x-should-retry", HeaderValue::from_static("false"));
        }
        Ok(response)
    }
}

/// Клиент на один запрос. Переменные окружения и сохранённые входы читает только
/// `from_env`, его здесь нет.
fn client(
    http: &reqwest::Client,
    settings: &Settings,
    endpoint: &Endpoint,
    key: &ApiKey,
) -> Result<Client, Error> {
    Client::builder()
        .api_key(key.expose())
        .base_url(endpoint.address())
        .http_client(Transport(http.clone()))
        .max_redirects(0)
        .max_event_bytes(MAX_EVENT)
        .max_response_bytes(MAX_EVENT)
        .timeout(settings.read_timeout)
        .read_timeout(settings.read_timeout)
        .initial_retry_delay(settings.retry_delay)
        .build()
        .map_err(|_| Error::new(ErrorKind::InvalidRequest, "could not set up the client"))
}

fn params(request: &ChatRequest, turns: &[Turn<'_>], thinking: bool) -> MessageCreateParams {
    let messages = turns.iter().map(|turn| {
        let (role, content) = match turn {
            Turn::User(text) => ("user", vec![json!({"type": "text", "text": text})]),
            Turn::Native(blocks) => ("assistant", blocks.to_vec()),
            Turn::Assistant { text, calls } => {
                let mut content = Vec::new();
                if !text.trim().is_empty() {
                    content.push(json!({"type": "text", "text": text}));
                }
                content.extend(calls.iter().map(|call| {
                    json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": call.arguments,
                    })
                }));
                ("assistant", content)
            }
            Turn::Results(results) => {
                let results = results.iter().map(|result| {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": result.id,
                        "content": result.text,
                        "is_error": result.is_error,
                    })
                });
                ("user", results.collect())
            }
        };
        MessageParam::from_raw(json!({"role": role, "content": content}))
    });
    let model = &request.model;
    let model_limit = model.max_output_tokens.unwrap_or(DEFAULT_MAX_TOKENS);
    let max_tokens = (request.max_output_tokens.unwrap_or(USUAL_MAX_TOKENS)).min(model_limit);
    let mut params = MessageCreateParams::new(
        model.id.as_str(),
        messages,
        i64::try_from(max_tokens).unwrap_or(i64::MAX),
    )
    .cache_control(CacheControl::ephemeral());
    if !request.system.trim().is_empty() {
        params = params.system(request.system.as_str());
    }
    if model.tools != Some(false) {
        for tool in &request.tools {
            let schema = ToolInputSchema::from_raw(tool.input_schema.clone());
            let tool = Tool::new(&tool.name, schema).description(tool.description.as_str());
            params = params.add_tool(tool);
        }
    }
    let config = match model.thinking {
        ThinkingSupport::Adaptive if thinking => {
            Some(json!({"type": "adaptive", "display": "summarized"}))
        }
        // Старые модели требуют, чтобы начатый круг с инструментами открывался их
        // собственным рассуждением. После смены провайдера его нет.
        ThinkingSupport::Budget if thinking && !ends_with_foreign_call(turns) => {
            let budget = THINKING_BUDGET.min(max_tokens / 2);
            (budget >= MIN_THINKING_BUDGET)
                .then(|| json!({"type": "enabled", "budget_tokens": budget}))
        }
        _ => None,
    };
    if let Some(config) = config {
        params = params.thinking(ThinkingConfigParam::from_raw(config));
    }
    params
}

fn ends_with_foreign_call(turns: &[Turn<'_>]) -> bool {
    matches!(turns, [.., Turn::Assistant { .. }, Turn::Results(_)])
}

pub(crate) async fn open(
    http: &reqwest::Client,
    settings: &Settings,
    endpoint: &Endpoint,
    key: &ApiKey,
    request: &ChatRequest,
    turns: &[Turn<'_>],
    thinking: bool,
) -> Result<AnthropicStream, Failure> {
    let client = client(http, settings, endpoint, key)?;
    let params = params(request, turns, thinking);
    let stream = (client.messages().create_stream(params).accumulate())
        .await
        .map_err(|error| call_failure(&error, key))?;
    Ok(AnthropicStream {
        stream,
        endpoint: endpoint.clone(),
        key: key.clone(),
        calls: BTreeMap::new(),
        text: String::new(),
        thought: false,
        usage: Usage::default(),
        total: 0,
    })
}

pub(crate) async fn models(
    http: &reqwest::Client,
    settings: &Settings,
    endpoint: &Endpoint,
    key: &ApiKey,
) -> Result<Vec<Model>, Failure> {
    let client = client(http, settings, endpoint, key)?;
    // Читаем как обычный JSON: типы SDK требуют всех признаков у каждой модели, и одна
    // неполная запись лишила бы пользователя всего списка. 1000 — предел страницы.
    let list: Value =
        (client.get("/v1/models?limit=1000").await).map_err(|error| call_failure(&error, key))?;
    let list = (list["data"].as_array())
        .ok_or_else(|| Error::protocol("the model list has an unknown form"))?;
    Ok(list.iter().filter_map(model).take(MAX_MODELS).collect())
}

fn model(info: &Value) -> Option<Model> {
    let types = &info["capabilities"]["thinking"]["types"];
    let has = |name: &str| types[name]["supported"].as_bool();
    let thinking = match (has("adaptive"), has("enabled")) {
        (Some(true), _) => ThinkingSupport::Adaptive,
        (_, Some(true)) => ThinkingSupport::Budget,
        (None, None) => ThinkingSupport::Unknown,
        _ => ThinkingSupport::No,
    };
    Some(Model {
        id: info["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
        name: info["display_name"].as_str().map(str::to_owned),
        context_tokens: info["max_input_tokens"].as_u64().filter(|&n| n > 0),
        max_output_tokens: info["max_tokens"].as_u64().filter(|&n| n > 0),
        // Инструменты умеют все модели Claude, отдельного признака в списке нет.
        tools: Some(true),
        thinking,
    })
}

/// Текст ошибок SDK наружу не идёт: в нём бывает тело ответа с чем угодно.
fn call_failure(error: &CallError, key: &ApiKey) -> Failure {
    let plain = |kind, detail: &str| Failure::from(Error::new(kind, detail));
    match error {
        CallError::Api(api) => {
            let body = serde_json::from_str(api.raw_body()).unwrap_or(Value::Null);
            let mut error = ServerError::parse(Some(api.status().as_u16()), &body);
            error.retry_after = api.retry_after();
            Failure {
                status: error.status,
                remedy: error.remedy(),
                error: error.into_error(Some(key)),
            }
        }
        CallError::Timeout(_) => plain(ErrorKind::Unavailable, "the server did not answer in time"),
        CallError::Connection(_) => plain(ErrorKind::Unavailable, "could not reach the server"),
        CallError::Request(_) => plain(ErrorKind::InvalidRequest, "could not send the request"),
        _ => plain(ErrorKind::Protocol, "could not read the reply"),
    }
}

fn stream_error(error: &StreamError, key: &ApiKey) -> Error {
    match error {
        StreamError::Event(event) => {
            let body = serde_json::from_str(event.raw_body()).unwrap_or(Value::Null);
            ServerError::parse(None, &body).into_error(Some(key))
        }
        StreamError::Timeout(_) | StreamError::Connection(_) => Error::interrupted(),
        _ => Error::protocol("could not read the reply"),
    }
}

pub(crate) struct AnthropicStream {
    stream: MessageStream,
    endpoint: Endpoint,
    /// Нужен, только чтобы вырезать его из текста ошибок.
    key: ApiKey,
    /// Аргументы собираем сами: SDK подменяет испорченный JSON, а нам нужна ошибка.
    calls: BTreeMap<i64, RawCall>,
    text: String,
    thought: bool,
    usage: Usage,
    total: usize,
}

impl AnthropicStream {
    /// Читает следующее событие; `true` — ответ закончен.
    pub(crate) async fn advance(&mut self, out: &mut VecDeque<Event>) -> Result<bool, Error> {
        let event = (self.stream.try_next().await)
            .map_err(|error| stream_error(&error, &self.key))?
            .ok_or_else(Error::interrupted)?;
        match event {
            MessageStreamEvent::MessageStart(start) => {
                let usage = &start.message.usage;
                self.usage = Usage {
                    input_tokens: tokens(Some(usage.input_tokens))
                        + tokens(usage.cache_read_input_tokens)
                        + tokens(usage.cache_creation_input_tokens),
                    cached_tokens: tokens(usage.cache_read_input_tokens),
                    output_tokens: tokens(Some(usage.output_tokens)),
                };
                out.push_back(Event::Usage(self.usage));
            }
            MessageStreamEvent::ContentBlockStart(start) => {
                self.count(64)?;
                match start.content_block {
                    StartedBlock::ToolUse(call) => {
                        if self.calls.len() == MAX_TOOL_CALLS {
                            return Err(Error::protocol("too many tool calls"));
                        }
                        out.push_back(Event::ToolCallStarted {
                            name: call.name.clone(),
                        });
                        let raw = RawCall {
                            id: call.id,
                            name: call.name,
                            arguments: String::new(),
                        };
                        self.calls.insert(start.index, raw);
                    }
                    StartedBlock::Thinking(_) if self.thought => {
                        out.push_back(Event::Thinking("\n\n".to_owned()));
                    }
                    _ => {}
                }
            }
            MessageStreamEvent::ContentBlockDelta(event) => match event.delta {
                ContentBlockDelta::Text(delta) => {
                    self.count(delta.text.len())?;
                    if !delta.text.is_empty() {
                        self.text.push_str(&delta.text);
                        out.push_back(Event::Text(delta.text));
                    }
                }
                ContentBlockDelta::Thinking(delta) => {
                    self.count(delta.thinking.len())?;
                    if !delta.thinking.is_empty() {
                        self.thought = true;
                        out.push_back(Event::Thinking(delta.thinking));
                    }
                }
                ContentBlockDelta::InputJson(delta) => {
                    self.count(delta.partial_json.len())?;
                    if let Some(call) = self.calls.get_mut(&event.index) {
                        call.arguments.push_str(&delta.partial_json);
                    }
                }
                ContentBlockDelta::Signature(delta) => self.count(delta.signature.len())?,
                _ => self.count(1024)?,
            },
            MessageStreamEvent::MessageDelta(delta) => {
                if let Some(usage) = delta.usage {
                    self.usage.output_tokens = tokens(Some(usage.output_tokens));
                    out.push_back(Event::Usage(self.usage));
                }
            }
            MessageStreamEvent::MessageStop(_) => {
                self.finish(out)?;
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }

    fn count(&mut self, bytes: usize) -> Result<(), Error> {
        self.total = self.total.saturating_add(bytes);
        if self.total > MAX_TOTAL {
            return Err(Error::protocol("the reply is too large"));
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut VecDeque<Event>) -> Result<(), Error> {
        use anthropic::types::messages::StopReason as Stop;

        let message =
            (self.stream.message_so_far()).ok_or_else(|| Error::protocol("the reply is empty"))?;
        let no_calls = self.calls.is_empty();
        let stop = match &message.stop_reason {
            Some(Stop::EndTurn | Stop::StopSequence) if no_calls => StopReason::EndTurn,
            Some(Stop::ToolUse) if !no_calls => StopReason::ToolUse,
            Some(Stop::MaxTokens) if no_calls => StopReason::MaxTokens,
            Some(Stop::Refusal) => {
                let details = (message.stop_details.as_ref())
                    .and_then(|details| serde_json::to_value(details).ok())
                    .unwrap_or(Value::Null);
                let why = (details["explanation"].as_str())
                    .or(details["category"].as_str())
                    .unwrap_or("no reason given");
                return Err(Error::new(ErrorKind::Refused, clean(why, Some(&self.key))));
            }
            Some(Stop::ModelContextWindowExceeded) => {
                return Err(Error::new(
                    ErrorKind::ContextTooLong,
                    "the reply did not fit into the context window",
                ));
            }
            _ if !no_calls => return Err(truncated_call()),
            _ => return Err(Error::protocol("unknown stop reason")),
        };
        let blocks = serde_json::to_value(&message.content)
            .map_err(|_| Error::protocol("could not keep the reply"))?;
        let Value::Array(mut blocks) = blocks else {
            return Err(Error::protocol("could not keep the reply"));
        };
        // Пустой текст API присылает, но обратно не принимает.
        blocks.retain(|block| {
            block["type"] != "text" || block["text"].as_str().is_some_and(|t| !t.trim().is_empty())
        });
        let message = AssistantMessage {
            text: std::mem::take(&mut self.text),
            tool_calls: finish_calls(self.calls.values())?,
            native: (!blocks.is_empty()).then(|| NativeBlocks::new(&self.endpoint, blocks)),
        };
        push_done(out, stop, message);
        Ok(())
    }
}

fn tokens(value: Option<i64>) -> u64 {
    value.and_then(|n| u64::try_from(n).ok()).unwrap_or(0)
}
