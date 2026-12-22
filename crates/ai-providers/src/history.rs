//! История в виде, который примет любой провайдер.
//!
//! Правила провайдеров, общие для всех: у каждого вызова есть результат сразу после
//! него, номера вызовов не повторяются, пустых сообщений нет.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::{ChatRequest, Endpoint, Error, ErrorKind, Message, NativeBlocks};

/// Результат вызова, который так и не выполнили: приложение закрыли, пользователь
/// написал новое сообщение.
const NOT_RUN: &str = "The tool was not run.";

#[derive(Debug)]
pub(crate) enum Turn<'a> {
    User(String),
    Assistant {
        text: &'a str,
        calls: Vec<Call<'a>>,
    },
    /// Ответ этого же провайдера, в родном виде.
    Native(&'a [Value]),
    Results(Vec<CallResult>),
}

#[derive(Debug)]
pub(crate) struct Call<'a> {
    pub id: String,
    pub name: &'a str,
    pub arguments: &'a Map<String, Value>,
}

#[derive(Debug)]
pub(crate) struct CallResult {
    pub id: String,
    pub text: String,
    pub is_error: bool,
}

impl NativeBlocks {
    pub(crate) fn new(endpoint: &Endpoint, blocks: Vec<Value>) -> Self {
        Self {
            provider: endpoint.kind(),
            address: endpoint.address().to_owned(),
            blocks,
        }
    }

    fn belongs_to(&self, endpoint: &Endpoint) -> bool {
        self.provider == endpoint.kind() && self.address == endpoint.address()
    }
}

/// Готовит историю. `replay` — возвращать ли особые блоки их провайдеру.
pub(crate) fn turns<'a>(
    request: &'a ChatRequest,
    endpoint: &Endpoint,
    replay: bool,
) -> Result<Vec<Turn<'a>>, Error> {
    let invalid = |why: &str| Error::new(ErrorKind::InvalidRequest, why);
    // Модель без инструментов читает прошлые вызовы как обычный текст.
    let as_text = request.model.tools == Some(false);
    let mut turns = Vec::new();
    let mut used = HashSet::new();
    let mut messages = request.messages.iter().peekable();
    while let Some(message) = messages.next() {
        match message {
            Message::User { text } => push_user(&mut turns, text),
            Message::ToolResults { .. } => {
                return Err(invalid("tool results do not follow a tool call"));
            }
            Message::Assistant(answer) => {
                let mut results = HashMap::new();
                if !answer.tool_calls.is_empty()
                    && let Some(Message::ToolResults { results: given }) = messages.peek()
                {
                    messages.next();
                    for result in given {
                        if !answer.tool_calls.iter().any(|c| c.id == result.call_id) {
                            return Err(invalid("a tool result has no matching call"));
                        }
                        results.insert(result.call_id.as_str(), result);
                    }
                }
                if as_text && !answer.tool_calls.is_empty() {
                    push_as_text(&mut turns, answer, &results);
                    continue;
                }
                let native = answer
                    .native
                    .as_ref()
                    .filter(|native| replay && native.belongs_to(endpoint));
                let ids: Vec<String> = (answer.tool_calls.iter())
                    .map(|call| {
                        // Номер внутри родных блоков менять нельзя.
                        if native.is_some() || (is_portable(&call.id) && !used.contains(&call.id)) {
                            used.insert(call.id.clone());
                            return call.id.clone();
                        }
                        let id = (used.len()..)
                            .map(|n| format!("call_{n}"))
                            .find(|id| !used.contains(id))
                            .unwrap_or_default();
                        used.insert(id.clone());
                        id
                    })
                    .collect();
                match native {
                    Some(native) => turns.push(Turn::Native(&native.blocks)),
                    None if answer.text.trim().is_empty() && ids.is_empty() => {}
                    None => turns.push(Turn::Assistant {
                        text: &answer.text,
                        calls: (answer.tool_calls.iter().zip(&ids))
                            .map(|(call, id)| Call {
                                id: id.clone(),
                                name: &call.name,
                                arguments: &call.arguments,
                            })
                            .collect(),
                    }),
                }
                if ids.is_empty() {
                    continue;
                }
                let results = (answer.tool_calls.iter().zip(ids))
                    .map(|(call, id)| match results.get(call.id.as_str()) {
                        Some(result) => CallResult {
                            id,
                            text: result.text.clone(),
                            is_error: result.is_error,
                        },
                        None => CallResult {
                            id,
                            text: NOT_RUN.to_owned(),
                            is_error: true,
                        },
                    })
                    .collect();
                turns.push(Turn::Results(results));
            }
        }
    }
    match turns.last() {
        Some(Turn::User(_) | Turn::Results(_)) => Ok(turns),
        _ => Err(invalid("the last message must come from the user")),
    }
}

/// Соседние сообщения пользователя склеиваются: шаблоны локальных моделей требуют
/// строгого чередования.
fn push_user(turns: &mut Vec<Turn<'_>>, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    if let Some(Turn::User(last)) = turns.last_mut() {
        last.push_str("\n\n");
        last.push_str(text);
    } else {
        turns.push(Turn::User(text.to_owned()));
    }
}

fn push_as_text<'a>(
    turns: &mut Vec<Turn<'a>>,
    answer: &'a crate::AssistantMessage,
    results: &HashMap<&str, &crate::ToolResult>,
) {
    if !answer.text.trim().is_empty() {
        turns.push(Turn::Assistant {
            text: &answer.text,
            calls: Vec::new(),
        });
    }
    for call in &answer.tool_calls {
        let result = (results.get(call.id.as_str())).map_or(NOT_RUN, |result| &result.text);
        let arguments = Value::Object(call.arguments.clone());
        push_user(
            turns,
            &format!("[Result of tool {} {arguments}]\n{result}", call.name),
        );
    }
}

/// Такой номер принимают и Anthropic (`[a-zA-Z0-9_-]+`), и OpenAI (до 64 знаков).
fn is_portable(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && (id.bytes()).all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
