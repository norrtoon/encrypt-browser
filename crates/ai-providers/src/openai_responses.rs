//! Responses API: основной протокол OpenAI.
//!
//! Диалог на сервере не хранится (`store: false`): вся история уходит с запросом, а
//! рассуждения возвращаются зашифрованными блоками.

use std::collections::VecDeque;

use serde_json::{Value, json};

use crate::error::ServerError;
use crate::event::{MAX_TOOL_CALLS, RawCall, StopReason, finish_calls, push_done, truncated_call};
use crate::history::Turn;
use crate::key::clean;
use crate::openai_chat::{error_text, usage};
use crate::{
    ApiKey, AssistantMessage, ChatRequest, Endpoint, Error, ErrorKind, Event, NativeBlocks,
    ThinkingSupport,
};

pub(crate) fn body(request: &ChatRequest, turns: &[Turn<'_>], thinking: bool) -> Value {
    let mut input = Vec::new();
    for turn in turns {
        match turn {
            Turn::User(text) => input.push(json!({"role": "user", "content": text})),
            Turn::Native(blocks) => input.extend_from_slice(blocks),
            Turn::Assistant { text, calls } => {
                if !text.trim().is_empty() {
                    input.push(json!({"role": "assistant", "content": text}));
                }
                input.extend(calls.iter().map(|call| {
                    json!({
                        "type": "function_call",
                        "call_id": call.id,
                        "name": call.name,
                        "arguments": Value::Object(call.arguments.clone()).to_string(),
                    })
                }));
            }
            Turn::Results(results) => input.extend(results.iter().map(|result| {
                json!({
                    "type": "function_call_output",
                    "call_id": result.id,
                    "output": error_text(&result.text, result.is_error),
                })
            })),
        }
    }
    let mut body = json!({
        "model": request.model.id,
        "input": input,
        "stream": true,
        "store": false,
    });
    if !request.system.trim().is_empty() {
        body["instructions"] = request.system.as_str().into();
    }
    if let Some(limit) = request.max_output_tokens {
        body["max_output_tokens"] = limit.into();
    }
    // Умеет ли модель рассуждать, список OpenAI не говорит. Пробуем: если сервер
    // откажет именно из-за этого поля, запрос уйдёт ещё раз без него.
    if thinking && request.model.thinking != ThinkingSupport::No {
        body["reasoning"] = json!({"summary": "auto"});
    }
    if !request.tools.is_empty() && request.model.tools != Some(false) {
        body["tools"] = (request.tools.iter())
            .map(|tool| {
                json!({
                    "type": "function",
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                    // По умолчанию строгий режим, а он отвергает обычные схемы.
                    "strict": false,
                })
            })
            .collect();
    }
    body
}

#[derive(Debug)]
pub(crate) struct ResponsesDialect {
    endpoint: Endpoint,
    text: String,
    /// Готовые элементы ответа, если сервер не повторит их в конце.
    items: Vec<Value>,
    thought: bool,
}

impl ResponsesDialect {
    pub(crate) fn new(endpoint: Endpoint) -> Self {
        Self {
            endpoint,
            text: String::new(),
            items: Vec::new(),
            thought: false,
        }
    }

    /// `true` — ответ закончен.
    pub(crate) fn event(
        &mut self,
        data: &str,
        key: Option<&ApiKey>,
        out: &mut VecDeque<Event>,
    ) -> Result<bool, Error> {
        if data.trim() == "[DONE]" {
            return Err(Error::interrupted());
        }
        let mut event: Value = serde_json::from_str(data)
            .map_err(|_| Error::protocol("a stream event is not valid JSON"))?;
        let delta = event["delta"].as_str().filter(|delta| !delta.is_empty());
        match event["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" => {
                if let Some(text) = delta {
                    self.text.push_str(text);
                    out.push_back(Event::Text(text.to_owned()));
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(text) = delta {
                    self.thought = true;
                    out.push_back(Event::Thinking(text.to_owned()));
                }
            }
            "response.reasoning_summary_part.added" if self.thought => {
                out.push_back(Event::Thinking("\n\n".to_owned()));
            }
            "response.output_item.added" if event["item"]["type"] == "function_call" => {
                if let Some(name) = event["item"]["name"].as_str() {
                    out.push_back(Event::ToolCallStarted {
                        name: name.to_owned(),
                    });
                }
            }
            "response.output_item.done" => self.items.push(event["item"].take()),
            "response.completed" | "response.incomplete" => {
                self.finish(event["response"].take(), key, out)?;
                return Ok(true);
            }
            "response.failed" => {
                return Err(ServerError::parse(None, &event["response"]).into_error(key));
            }
            "error" => return Err(ServerError::parse(None, &event).into_error(key)),
            _ => {}
        }
        Ok(false)
    }

    fn finish(
        &mut self,
        mut response: Value,
        key: Option<&ApiKey>,
        out: &mut VecDeque<Event>,
    ) -> Result<(), Error> {
        if let Some(usage) = usage(&response["usage"], "input_tokens", "output_tokens") {
            out.push_back(Event::Usage(usage));
        }
        let output = match response["output"].take() {
            Value::Array(output) if !output.is_empty() => output,
            _ => std::mem::take(&mut self.items),
        };
        let refusal = (output.iter())
            .flat_map(|item| item["content"].as_array().into_iter().flatten())
            .find_map(|part| part["refusal"].as_str());
        if let Some(refusal) = refusal {
            return Err(Error::new(ErrorKind::Refused, clean(refusal, key)));
        }
        let mut raw = Vec::new();
        let mut whole = true;
        for item in output.iter().filter(|i| i["type"] == "function_call") {
            whole &= matches!(item["status"].as_str(), None | Some("completed"));
            let text = |field: &str| item[field].as_str().unwrap_or_default().to_owned();
            raw.push(RawCall {
                id: text("call_id"),
                name: text("name"),
                arguments: text("arguments"),
            });
        }
        if raw.len() > MAX_TOOL_CALLS {
            return Err(Error::protocol("too many tool calls"));
        }
        let stop = if response["status"] == "incomplete" {
            let reason = response["incomplete_details"]["reason"].as_str();
            if reason == Some("content_filter") {
                return Err(Error::new(
                    ErrorKind::Refused,
                    "stopped by a content filter",
                ));
            }
            whole &= raw.is_empty();
            StopReason::MaxTokens
        } else if raw.is_empty() {
            StopReason::EndTurn
        } else {
            StopReason::ToolUse
        };
        if !whole {
            return Err(truncated_call());
        }
        let message = AssistantMessage {
            text: std::mem::take(&mut self.text),
            tool_calls: finish_calls(&raw)?,
            native: (!output.is_empty()).then(|| NativeBlocks::new(&self.endpoint, output)),
        };
        push_done(out, stop, message);
        Ok(())
    }
}
