//! Имитация сервера на 127.0.0.1 и образцы ответов трёх протоколов.
#![allow(dead_code, clippy::unwrap_used)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use encrypt_ai_providers::{
    ApiKey, ChatRequest, ChatStream, Connector, Endpoint, Error, Event, Message, Model,
    ProviderKind, Settings, ToolSpec,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

pub const KEY: &str = "sk-test-SECRET-0123456789";
pub const KINDS: [ProviderKind; 3] = [
    ProviderKind::Anthropic,
    ProviderKind::OpenAi,
    ProviderKind::Compatible,
];

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    /// Размер куска; каждый приходит клиенту отдельно.
    pub chunk: usize,
    pub end: End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    Whole,
    /// Оборвать соединение посреди ответа.
    Cut,
    /// Замолчать, не закрывая соединение.
    Hang,
    /// Не ответить вообще.
    Silent,
}

impl Reply {
    pub fn sse(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            headers: vec![("content-type", "text/event-stream".into())],
            body: body.into(),
            chunk: usize::MAX,
            end: End::Whole,
        }
    }

    pub fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            headers: vec![("content-type", "application/json".into())],
            ..Self::sse(body.to_string())
        }
    }

    pub fn chunk(mut self, size: usize) -> Self {
        self.chunk = size;
        self
    }

    pub fn end(mut self, end: End) -> Self {
        self.end = end;
        self
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    /// Строка запроса и заголовки в нижнем регистре, кроме значений.
    pub head: String,
    pub body: Value,
}

pub struct Server {
    pub port: u16,
    requests: Arc<Mutex<Vec<Request>>>,
    /// Клиент закрыл соединение, пока сервер молчал.
    pub gone: Arc<Notify>,
}

impl Server {
    /// Отвечает по очереди; когда ответы кончились, повторяет последний.
    pub async fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let gone = Arc::new(Notify::new());
        let (log, notify) = (requests.clone(), gone.clone());
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let (replies, log, notify) = (replies.clone(), log.clone(), notify.clone());
                tokio::spawn(serve(socket, replies, log, notify));
            }
        });
        Self {
            port,
            requests,
            gone,
        }
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    pub fn endpoint(&self, kind: ProviderKind) -> Endpoint {
        let path = if kind == ProviderKind::Anthropic {
            ""
        } else {
            "/v1"
        };
        Endpoint::new(kind, &format!("http://127.0.0.1:{}{path}", self.port)).unwrap()
    }
}

async fn serve(
    mut socket: TcpStream,
    replies: Vec<Reply>,
    log: Arc<Mutex<Vec<Request>>>,
    gone: Arc<Notify>,
) {
    let mut seen = Vec::new();
    let mut buffer = [0; 8192];
    let (head, length) = loop {
        let Ok(n @ 1..) = socket.read(&mut buffer).await else {
            return;
        };
        seen.extend_from_slice(&buffer[..n]);
        if let Some(end) = seen.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8(seen.drain(..end + 4).collect()).unwrap();
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    (name.eq_ignore_ascii_case("content-length")).then(|| value.trim().parse())
                })
                .map_or(0, Result::unwrap);
            break (head, length);
        }
    };
    while seen.len() < length {
        let Ok(n @ 1..) = socket.read(&mut buffer).await else {
            return;
        };
        seen.extend_from_slice(&buffer[..n]);
    }
    let number = {
        let mut log = log.lock().unwrap();
        log.push(Request {
            head,
            body: serde_json::from_slice(&seen).unwrap_or(Value::Null),
        });
        log.len() - 1
    };
    let reply = &replies[number.min(replies.len() - 1)];
    if reply.end != End::Silent {
        let mut out = format!("HTTP/1.1 {} X\r\n", reply.status);
        for (name, value) in &reply.headers {
            out += &format!("{name}: {value}\r\n");
        }
        out += "connection: close\r\ntransfer-encoding: chunked\r\n\r\n";
        let mut out = out.into_bytes();
        for chunk in reply.body.chunks(reply.chunk) {
            out.extend(format!("{:x}\r\n", chunk.len()).bytes());
            out.extend_from_slice(chunk);
            out.extend(b"\r\n");
        }
        if reply.end == End::Whole {
            out.extend(b"0\r\n\r\n");
        }
        if socket.write_all(&out).await.is_err() {
            return;
        }
    }
    if matches!(reply.end, End::Hang | End::Silent) {
        while let Ok(1..) = socket.read(&mut buffer).await {}
        gone.notify_one();
    }
}

pub fn connector() -> Connector {
    Connector::new(Settings {
        read_timeout: Duration::from_secs(5),
        retry_delay: Duration::from_millis(1),
    })
    .unwrap()
}

pub fn key() -> ApiKey {
    ApiKey::new(KEY).unwrap()
}

pub fn request() -> ChatRequest {
    let mut request = ChatRequest::new(Model::named("test-model"), vec![Message::user("Привет")]);
    request.system = "Be brief.".into();
    request.tools = vec![ToolSpec {
        name: "find".into(),
        description: "Finds".into(),
        input_schema: json!({"type": "object", "properties": {"q": {"type": "string"}}}),
    }];
    request
}

pub async fn chat(server: &Server, kind: ProviderKind) -> Result<ChatStream, Error> {
    chat_with(server, kind, &request()).await
}

pub async fn chat_with(
    server: &Server,
    kind: ProviderKind,
    request: &ChatRequest,
) -> Result<ChatStream, Error> {
    connector()
        .chat(&server.endpoint(kind), Some(&key()), request)
        .await
}

/// Все события до конца и ошибка, если была, в том числе до начала потока.
pub async fn collect(stream: Result<ChatStream, Error>) -> (Vec<Event>, Option<Error>) {
    let mut events = Vec::new();
    let mut stream = match stream {
        Ok(stream) => stream,
        Err(error) => return (events, Some(error)),
    };
    while let Some(next) = stream.next().await {
        match next {
            Ok(event) => events.push(event),
            Err(error) => {
                assert!(
                    stream.next().await.is_none(),
                    "the stream ends after an error"
                );
                return (events, Some(error));
            }
        }
    }
    (events, None)
}

/// Один запрос к серверу с одним ответом.
pub async fn ask(kind: ProviderKind, reply: Reply) -> (Vec<Event>, Option<Error>) {
    let server = Server::start(vec![reply]).await;
    collect(chat(&server, kind).await).await
}

pub fn sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|event| match event["type"].as_str() {
            Some(name) => format!("event: {name}\ndata: {event}\n\n"),
            None => format!("data: {event}\n\n"),
        })
        .collect()
}

/// Что должно быть в ответе.
pub struct Sample {
    pub text: &'static str,
    /// Id, имя и аргументы как текст.
    pub calls: Vec<(&'static str, &'static str, &'static str)>,
    pub stop: &'static str,
}

impl Sample {
    pub fn text(text: &'static str) -> Self {
        Self {
            text,
            calls: Vec::new(),
            stop: "end",
        }
    }

    pub fn calls(calls: &[(&'static str, &'static str, &'static str)]) -> Self {
        Self {
            text: "Ищу 👋",
            calls: calls.to_vec(),
            stop: "tool",
        }
    }

    pub fn stop(mut self, stop: &'static str) -> Self {
        self.stop = stop;
        self
    }

    pub fn body(&self, kind: ProviderKind) -> String {
        match kind {
            ProviderKind::Anthropic => self.anthropic(),
            ProviderKind::OpenAi => self.responses(),
            ProviderKind::Compatible => self.chat(),
        }
    }

    fn anthropic(&self) -> String {
        let mut events = vec![
            json!({"type": "message_start", "message": {
                "id": "msg_1", "type": "message", "role": "assistant", "model": "test-model",
                "content": [], "stop_reason": null, "stop_sequence": null,
                "usage": {"input_tokens": 3, "cache_read_input_tokens": 7,
                          "cache_creation_input_tokens": 0, "output_tokens": 1}}}),
            json!({"type": "content_block_start", "index": 0,
                   "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
            json!({"type": "ping"}),
            json!({"type": "content_block_delta", "index": 0,
                   "delta": {"type": "thinking_delta", "thinking": "Думаю"}}),
            json!({"type": "content_block_delta", "index": 0,
                   "delta": {"type": "signature_delta", "signature": "c2ln"}}),
            json!({"type": "content_block_stop", "index": 0}),
            json!({"type": "content_block_start", "index": 1,
                   "content_block": {"type": "text", "text": ""}}),
        ];
        for part in halves(self.text) {
            events.push(json!({"type": "content_block_delta", "index": 1,
                               "delta": {"type": "text_delta", "text": part}}));
        }
        events.push(json!({"type": "content_block_stop", "index": 1}));
        for (index, (id, name, arguments)) in self.calls.iter().enumerate() {
            let index = index + 2;
            events.push(
                json!({"type": "content_block_start", "index": index, "content_block":
                               {"type": "tool_use", "id": id, "name": name, "input": {}}}),
            );
            for part in halves(arguments) {
                events.push(json!({"type": "content_block_delta", "index": index,
                    "delta": {"type": "input_json_delta", "partial_json": part}}));
            }
            events.push(json!({"type": "content_block_stop", "index": index}));
        }
        let stop = match self.stop {
            "end" => "end_turn",
            "tool" => "tool_use",
            "length" => "max_tokens",
            "refusal" => "refusal",
            other => other,
        };
        events.push(json!({"type": "message_delta",
            "delta": {"stop_reason": stop, "stop_sequence": null},
            "usage": {"output_tokens": 20}}));
        events.push(json!({"type": "message_stop"}));
        sse(&events)
    }

    fn responses(&self) -> String {
        let reasoning = json!({"type": "reasoning", "id": "rs_1", "encrypted_content": "ZW5j",
                               "summary": [{"type": "summary_text", "text": "Думаю"}]});
        let part = if self.stop == "refusal" {
            json!({"type": "refusal", "refusal": "I can't help with that."})
        } else {
            json!({"type": "output_text", "text": self.text, "annotations": []})
        };
        let mut output = vec![
            reasoning.clone(),
            json!({"type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
                   "content": [part]}),
        ];
        let mut events = vec![
            json!({"type": "response.created", "response": {"id": "resp_1", "status": "in_progress"}}),
            json!({"type": "response.reasoning_summary_text.delta", "output_index": 0,
                   "delta": "Думаю"}),
            json!({"type": "response.output_item.done", "output_index": 0, "item": reasoning}),
        ];
        for part in halves(self.text) {
            events.push(
                json!({"type": "response.output_text.delta", "output_index": 1, "delta": part}),
            );
        }
        for (id, name, arguments) in &self.calls {
            let item = |status: &str, arguments: &str| {
                json!({"type": "function_call", "id": format!("fc_{id}"), "call_id": id,
                       "name": name, "arguments": arguments, "status": status})
            };
            events.push(json!({"type": "response.output_item.added",
                               "item": item("in_progress", "")}));
            for part in halves(arguments) {
                events
                    .push(json!({"type": "response.function_call_arguments.delta", "delta": part}));
            }
            let status = if self.stop == "length" {
                "incomplete"
            } else {
                "completed"
            };
            output.push(item(status, arguments));
        }
        let mut response = json!({"id": "resp_1", "status": "completed", "output": output,
            "usage": {"input_tokens": 10, "input_tokens_details": {"cached_tokens": 7},
                      "output_tokens": 20}});
        let mut last = "response.completed";
        if self.stop == "length" {
            last = "response.incomplete";
            response["status"] = "incomplete".into();
            response["incomplete_details"] = json!({"reason": "max_output_tokens"});
        }
        events.push(json!({"type": last, "response": response}));
        sse(&events)
    }

    fn chat(&self) -> String {
        let chunk = |delta: Value| json!({"choices": [{"index": 0, "delta": delta, "finish_reason": null}], "usage": null});
        let mut events = vec![
            chunk(json!({"role": "assistant", "content": ""})),
            chunk(json!({"reasoning_content": "Думаю"})),
        ];
        for part in halves(self.text) {
            events.push(chunk(json!({"content": part})));
        }
        for (index, (id, name, arguments)) in self.calls.iter().enumerate() {
            events.push(chunk(json!({"tool_calls": [{"index": index, "id": id,
                "type": "function", "function": {"name": name, "arguments": ""}}]})));
            for part in halves(arguments) {
                events.push(chunk(
                    json!({"tool_calls": [{"index": index, "function": {"arguments": part}}]}),
                ));
            }
        }
        let stop = match self.stop {
            "end" => "stop",
            "tool" => "tool_calls",
            "refusal" => "content_filter",
            other => other,
        };
        events.push(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": stop}]}));
        events.push(
            json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 20,
            "prompt_tokens_details": {"cached_tokens": 7}}}),
        );
        sse(&events) + "data: [DONE]\n\n"
    }
}

fn halves(text: &str) -> Vec<&str> {
    let middle = text.char_indices().nth(text.chars().count() / 2);
    let (a, b) = text.split_at(middle.map_or(0, |(at, _)| at));
    [a, b].into_iter().filter(|part| !part.is_empty()).collect()
}
