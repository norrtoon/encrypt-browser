//! Поток событий ответа.

use std::collections::VecDeque;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::anthropic_api::AnthropicStream;
use crate::http::HttpStream;
use crate::{AssistantMessage, Error, ErrorKind, ToolCall};

/// Больше вызовов в одном ответе не бывает: предел OpenAI — 128 инструментов.
pub(crate) const MAX_TOOL_CALLS: usize = 128;

/// Событие ответа.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Event {
    /// Кусок текста.
    Text(String),
    /// Кусок хода рассуждений. Только для показа: для истории он уже в `Done`.
    Thinking(String),
    /// Модель начала составлять вызов. Выполнять ещё нечего.
    ToolCallStarted { name: String },
    /// Готовый вызов. Приходит, только когда ответ дошёл до конца целым.
    ToolCall(ToolCall),
    /// Расход с начала ответа; новое значение заменяет прежнее.
    Usage(Usage),
    /// Ответ закончен. `message` добавь в историю как есть.
    Done {
        stop: StopReason,
        message: AssistantMessage,
    },
}

/// Почему модель остановилась. Отказ и нехватка места в диалоге — ошибки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StopReason {
    EndTurn,
    /// Ждёт результаты вызовов.
    ToolUse,
    /// Упёрлась в предел длины, ответ неполный.
    MaxTokens,
}

/// Расход токенов.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// Весь вход, вместе с кешем.
    pub input_tokens: u64,
    /// Часть входа, прочитанная из кеша.
    pub cached_tokens: u64,
    /// Выход вместе с рассуждениями.
    pub output_tokens: u64,
}

/// Ответ модели по частям. Уничтожение потока закрывает соединение.
///
/// После ошибки или [`Event::Done`] поток кончается.
#[must_use = "dropping the stream cancels the request"]
pub struct ChatStream {
    source: Option<Source>,
    ready: VecDeque<Event>,
    failure: Option<Error>,
}

pub(crate) enum Source {
    Anthropic(Box<AnthropicStream>),
    Http(Box<HttpStream>),
}

impl ChatStream {
    pub(crate) fn new(source: Source) -> Self {
        Self {
            source: Some(source),
            ready: VecDeque::new(),
            failure: None,
        }
    }

    /// Следующее событие; `None` — поток кончился.
    ///
    /// Future можно бросить (например, в `select!`): события не теряются.
    pub async fn next(&mut self) -> Option<Result<Event, Error>> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Some(Ok(event));
            }
            if let Some(error) = self.failure.take() {
                return Some(Err(error));
            }
            let step = match self.source.as_mut()? {
                Source::Anthropic(stream) => stream.advance(&mut self.ready).await,
                Source::Http(stream) => stream.advance(&mut self.ready).await,
            };
            match step {
                Ok(false) => {}
                Ok(true) => self.source = None,
                Err(error) => {
                    self.source = None;
                    self.failure = Some(error);
                }
            }
        }
    }
}

impl fmt::Debug for ChatStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatStream")
            .field("open", &self.source.is_some())
            .finish_non_exhaustive()
    }
}

/// Незавершённый вызов: аргументы ещё текстом.
#[derive(Debug, Default)]
pub(crate) struct RawCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// Проверяет вызовы. Хоть один плохой — ошибка на весь ответ.
pub(crate) fn finish_calls<'a>(
    raw: impl IntoIterator<Item = &'a RawCall>,
) -> Result<Vec<ToolCall>, Error> {
    let bad = |why: &str| Error::new(ErrorKind::InvalidToolCall, why);
    let mut calls: Vec<ToolCall> = Vec::new();
    for call in raw {
        if call.name.is_empty() {
            return Err(bad("the call has no tool name"));
        }
        if call.id.is_empty() || calls.iter().any(|other| other.id == call.id) {
            return Err(bad("the call has no id of its own"));
        }
        // Без аргументов провайдеры присылают пустую строку.
        let arguments: Map<String, Value> = match call.arguments.trim() {
            "" => Map::new(),
            text => serde_json::from_str(text)
                .map_err(|_| bad("the arguments are not a complete JSON object"))?,
        };
        calls.push(ToolCall {
            id: call.id.clone(),
            name: call.name.clone(),
            arguments,
        });
    }
    Ok(calls)
}

/// Кладёт в очередь вызовы и конец ответа.
pub(crate) fn push_done(out: &mut VecDeque<Event>, stop: StopReason, message: AssistantMessage) {
    out.extend(message.tool_calls.iter().cloned().map(Event::ToolCall));
    out.push_back(Event::Done { stop, message });
}

pub(crate) fn truncated_call() -> Error {
    Error::new(
        ErrorKind::InvalidToolCall,
        "the reply ended before the tool call was complete",
    )
}
