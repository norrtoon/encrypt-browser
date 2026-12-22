//! Chat Completions: общий язык OpenAI-совместимых серверов.
//!
//! Серверы отступают от образца, поэтому ответ разбирается терпимо. Строго
//! проверяются только вызовы инструментов.

use std::collections::VecDeque;

use serde_json::{Map, Value, json};

use crate::error::ServerError;
use crate::event::{MAX_TOOL_CALLS, RawCall, StopReason, finish_calls, push_done, truncated_call};
use crate::history::Turn;
use crate::key::clean;
use crate::{
    ApiKey, AssistantMessage, ChatRequest, Endpoint, Error, ErrorKind, Event, NativeBlocks, Usage,
};

pub(crate) fn body(request: &ChatRequest, turns: &[Turn<'_>]) -> Value {
    let mut messages = Vec::new();
    if !request.system.trim().is_empty() {
        messages.push(json!({"role": "system", "content": request.system}));
    }
    for turn in turns {
        match turn {
            Turn::User(text) => messages.push(json!({"role": "user", "content": text})),
            Turn::Native(blocks) => messages.extend_from_slice(blocks),
            Turn::Assistant { text, calls } => {
                let mut message = json!({"role": "assistant", "content": text});
                if !calls.is_empty() {
                    message["tool_calls"] = (calls.iter())
                        .map(|call| tool_call(&call.id, call.name, call.arguments))
                        .collect();
                }
                messages.push(message);
            }
            Turn::Results(results) => messages.extend(results.iter().map(|result| {
                json!({
                    "role": "tool",
                    "tool_call_id": result.id,
                    "content": error_text(&result.text, result.is_error),
                })
            })),
        }
    }
    let mut body = json!({
        "model": request.model.id,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if let Some(limit) = request.max_output_tokens {
        // Совместимые серверы знают старое имя поля, новое — не все.
        body["max_tokens"] = limit.into();
    }
    if !request.tools.is_empty() && request.model.tools != Some(false) {
        body["tools"] = (request.tools.iter())
            .map(|tool| {
                json!({"type": "function", "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                }})
            })
            .collect();
    }
    body
}

fn tool_call(id: &str, name: &str, arguments: &Map<String, Value>) -> Value {
    let arguments = Value::Object(arguments.clone()).to_string();
    json!({"id": id, "type": "function", "function": {"name": name, "arguments": arguments}})
}

/// У OpenAI нет признака ошибки в результате вызова, пишем словом.
pub(crate) fn error_text(text: &str, is_error: bool) -> String {
    if is_error {
        format!("Error: {text}")
    } else {
        text.to_owned()
    }
}

#[derive(Debug)]
pub(crate) struct ChatDialect {
    endpoint: Endpoint,
    text: String,
    refusal: String,
    calls: Vec<PartialCall>,
    /// Поля рассуждений под теми именами, под которыми прислал сервер.
    reasoning: Map<String, Value>,
    finish: Option<String>,
}

#[derive(Debug, Default)]
struct PartialCall {
    index: Option<u64>,
    raw: RawCall,
    /// Незнакомые поля вызова. Gemini кладёт сюда подпись, без которой не примет
    /// историю обратно.
    extra: Map<String, Value>,
}

impl ChatDialect {
    pub(crate) fn new(endpoint: Endpoint) -> Self {
        Self {
            endpoint,
            text: String::new(),
            refusal: String::new(),
            calls: Vec::new(),
            reasoning: Map::new(),
            finish: None,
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
            self.finish(out)?;
            return Ok(true);
        }
        let chunk: Value = serde_json::from_str(data)
            .map_err(|_| Error::protocol("a stream event is not valid JSON"))?;
        if !chunk["error"].is_null() {
            return Err(ServerError::parse(None, &chunk).into_error(key));
        }
        if let Some(usage) = usage(&chunk["usage"], "prompt_tokens", "completion_tokens") {
            out.push_back(Event::Usage(usage));
        }
        let choice = &chunk["choices"][0];
        let delta = &choice["delta"];
        self.reasoning(delta, out);
        self.content(&delta["content"], out);
        if let Some(text) = delta["refusal"].as_str() {
            self.refusal.push_str(text);
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            self.call(call, out)?;
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish = Some(reason.to_owned());
            if !self.refusal.is_empty() {
                let text = clean(&self.refusal, key);
                return Err(Error::new(ErrorKind::Refused, text));
            }
        }
        Ok(false)
    }

    /// Соединение закрылось. Если причина остановки уже пришла, ответ целый.
    pub(crate) fn closed(&mut self, out: &mut VecDeque<Event>) -> Result<(), Error> {
        if self.finish.is_none() {
            return Err(Error::interrupted());
        }
        self.finish(out)
    }

    fn content(&mut self, content: &Value, out: &mut VecDeque<Event>) {
        match content {
            Value::String(text) if !text.is_empty() => {
                self.text.push_str(text);
                out.push_back(Event::Text(text.clone()));
            }
            // Mistral присылает части с типом, рассуждения среди них.
            Value::Array(parts) => {
                for part in parts {
                    self.content(&part["text"], out);
                    for thought in part["thinking"].as_array().into_iter().flatten() {
                        push_thinking(&thought["text"], out);
                    }
                }
            }
            _ => {}
        }
    }

    fn reasoning(&mut self, delta: &Value, out: &mut VecDeque<Event>) {
        // Имена полей: DeepSeek и vLLM, затем OpenRouter, Groq и Ollama. Некоторые
        // шлют оба сразу — показываем одно, возвращаем оба.
        let mut shown = false;
        for field in ["reasoning_content", "reasoning"] {
            let Some(text) = delta[field].as_str().filter(|text| !text.is_empty()) else {
                continue;
            };
            if !std::mem::replace(&mut shown, true) {
                push_thinking(&delta[field], out);
            }
            append(&mut self.reasoning, field, text);
        }
        let Some(details) = delta["reasoning_details"].as_array() else {
            return;
        };
        let saved = (self.reasoning.entry("reasoning_details")).or_insert_with(|| json!([]));
        for detail in details {
            merge_detail(saved, detail);
        }
    }

    fn call(&mut self, delta: &Value, out: &mut VecDeque<Event>) -> Result<(), Error> {
        let index = delta["index"].as_u64();
        let id = delta["id"].as_str().unwrap_or_default();
        // Продолжение вызова узнаём по номеру, а без него — по id. Другой id при том
        // же номере — новый вызов: так делают серверы, у которых номер всегда 0.
        let found = self.calls.iter().rposition(|call| {
            let same_id = id.is_empty() || call.raw.id.is_empty() || call.raw.id == id;
            same_id && (index.is_none() || call.index == index)
        });
        let position = match found {
            Some(position) => position,
            None if self.calls.len() == MAX_TOOL_CALLS => {
                return Err(Error::protocol("too many tool calls"));
            }
            None => {
                self.calls.push(PartialCall {
                    index,
                    ..PartialCall::default()
                });
                self.calls.len() - 1
            }
        };
        let call = &mut self.calls[position];
        if call.raw.id.is_empty() {
            id.clone_into(&mut call.raw.id);
        }
        let function = &delta["function"];
        if call.raw.name.is_empty()
            && let Some(name) = function["name"].as_str().filter(|name| !name.is_empty())
        {
            name.clone_into(&mut call.raw.name);
            out.push_back(Event::ToolCallStarted {
                name: name.to_owned(),
            });
        }
        match &function["arguments"] {
            Value::String(part) => call.raw.arguments.push_str(part),
            // Некоторые локальные серверы присылают готовый объект.
            whole @ Value::Object(_) => call.raw.arguments.push_str(&whole.to_string()),
            _ => {}
        }
        for (name, value) in delta.as_object().into_iter().flatten() {
            if !matches!(name.as_str(), "index" | "id" | "type" | "function") && !value.is_null() {
                call.extra.insert(name.clone(), value.clone());
            }
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut VecDeque<Event>) -> Result<(), Error> {
        let stop = match (self.finish.as_deref(), self.calls.is_empty()) {
            (Some("content_filter"), _) => {
                return Err(Error::new(
                    ErrorKind::Refused,
                    "stopped by a content filter",
                ));
            }
            (Some("error"), _) => {
                return Err(Error::new(ErrorKind::Unavailable, "the model failed"));
            }
            (Some("length"), true) => StopReason::MaxTokens,
            (Some("length") | None, false) => return Err(truncated_call()),
            (Some("tool_calls" | "function_call"), true) => {
                return Err(Error::new(
                    ErrorKind::InvalidToolCall,
                    "the server announced a tool call but sent none",
                ));
            }
            // Часть серверов пишет `stop` и при вызове инструмента.
            (Some(_), false) => StopReason::ToolUse,
            (_, true) => StopReason::EndTurn,
        };
        for index in 0..self.calls.len() {
            // Сервер без id: связать вызов с результатом всё равно нужно.
            if self.calls[index].raw.id.is_empty() {
                let id = (index..)
                    .map(|n| format!("call_{n}"))
                    .find(|id| self.calls.iter().all(|call| call.raw.id != *id));
                self.calls[index].raw.id = id.unwrap_or_default();
            }
        }
        let tool_calls = finish_calls(self.calls.iter().map(|call| &call.raw))?;
        let has_extra = self.calls.iter().any(|call| !call.extra.is_empty());
        let native = (!self.reasoning.is_empty() || has_extra).then(|| {
            let mut message = json!({"role": "assistant", "content": self.text});
            if !tool_calls.is_empty() {
                message["tool_calls"] = (tool_calls.iter().zip(&self.calls))
                    .map(|(call, partial)| {
                        let mut value = tool_call(&call.id, &call.name, &call.arguments);
                        for (name, extra) in &partial.extra {
                            value[name] = extra.clone();
                        }
                        value
                    })
                    .collect();
            }
            for (name, value) in std::mem::take(&mut self.reasoning) {
                message[name] = value;
            }
            NativeBlocks::new(&self.endpoint, vec![message])
        });
        let message = AssistantMessage {
            text: std::mem::take(&mut self.text),
            tool_calls,
            native,
        };
        push_done(out, stop, message);
        Ok(())
    }
}

fn push_thinking(text: &Value, out: &mut VecDeque<Event>) {
    if let Some(text) = text.as_str().filter(|text| !text.is_empty()) {
        out.push_back(Event::Thinking(text.to_owned()));
    }
}

fn append(object: &mut Map<String, Value>, field: &str, text: &str) {
    match object.get_mut(field) {
        Some(Value::String(saved)) => saved.push_str(text),
        _ => {
            object.insert(field.to_owned(), text.into());
        }
    }
}

/// Куски одного блока `reasoning_details` (один `index` и `type`) склеиваются.
fn merge_detail(saved: &mut Value, detail: &Value) {
    let Value::Array(saved) = saved else { return };
    let same = saved.last_mut().filter(|last| {
        !detail["index"].is_null()
            && last["index"] == detail["index"]
            && last["type"] == detail["type"]
    });
    let (Some(Value::Object(last)), Value::Object(detail)) = (same, detail) else {
        saved.push(detail.clone());
        return;
    };
    for (name, value) in detail {
        match value {
            Value::Null => {}
            Value::String(text) if matches!(name.as_str(), "text" | "summary" | "data") => {
                append(last, name, text);
            }
            _ => {
                last.insert(name.clone(), value.clone());
            }
        }
    }
}

/// Расход в форме OpenAI: у двух API разные имена полей.
pub(crate) fn usage(usage: &Value, input: &str, output: &str) -> Option<Usage> {
    usage.as_object()?;
    Some(Usage {
        input_tokens: usage[input].as_u64().unwrap_or(0),
        cached_tokens: usage[format!("{input}_details")]["cached_tokens"]
            .as_u64()
            .unwrap_or(0),
        output_tokens: usage[output].as_u64().unwrap_or(0),
    })
}
