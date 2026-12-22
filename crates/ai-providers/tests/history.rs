//! История: особые блоки, смена провайдера посреди диалога, восстановление.
#![allow(clippy::unwrap_used)]

mod support;

use encrypt_ai_providers::{
    AssistantMessage, ErrorKind, Event, Message, Model, ProviderKind, ThinkingSupport, ToolCall,
    ToolResult,
};
use serde_json::{Value, json};
use support::*;

/// Диалог с двумя вызовами, полученный от `kind`, вместе с адресом сервера.
async fn conversation(server: &Server, kind: ProviderKind) -> Vec<Message> {
    let (events, error) = collect(chat(server, kind).await).await;
    assert_eq!(error, None);
    let Some(Event::Done { message, .. }) = events.last() else {
        panic!("{events:?}");
    };
    // История хранится в базе: проверяем и этот путь.
    let saved = serde_json::to_string(&Message::Assistant(message.clone())).unwrap();
    let result = |call: &ToolCall, is_error| ToolResult {
        call_id: call.id.clone(),
        text: format!("result {}", call.name),
        is_error,
    };
    let calls = &message.tool_calls;
    vec![
        Message::user("Привет"),
        serde_json::from_str(&saved).unwrap(),
        Message::ToolResults {
            // Порядок результатов может быть любым.
            results: vec![result(&calls[1], true), result(&calls[0], false)],
        },
    ]
}

const CALLS: [(&str, &str, &str); 2] = [
    ("toolu_1", "find", r#"{"q":"a"}"#),
    ("bad id/2", "tabs", "{}"),
];

/// Id вызовов и результатов из тела запроса, в порядке появления.
fn ids(kind: ProviderKind, body: &Value) -> (Vec<String>, Vec<String>) {
    let list = |items: Vec<&Value>| items.iter().map(|id| id.as_str().unwrap().into()).collect();
    match kind {
        ProviderKind::Anthropic => {
            let blocks = |kind: &'static str, field: &'static str| {
                let messages = body["messages"].as_array().unwrap().iter();
                let blocks = messages.flat_map(|m| m["content"].as_array().unwrap());
                list(
                    blocks
                        .filter(|b| b["type"] == kind)
                        .map(|b| &b[field])
                        .collect(),
                )
            };
            (
                blocks("tool_use", "id"),
                blocks("tool_result", "tool_use_id"),
            )
        }
        ProviderKind::OpenAi => {
            let items = |kind: &'static str| {
                let input = body["input"].as_array().unwrap().iter();
                list(
                    input
                        .filter(|i| i["type"] == kind)
                        .map(|i| &i["call_id"])
                        .collect(),
                )
            };
            (items("function_call"), items("function_call_output"))
        }
        ProviderKind::Compatible => {
            let messages = || body["messages"].as_array().unwrap().iter();
            let calls = messages().flat_map(|m| m["tool_calls"].as_array().into_iter().flatten());
            let results = messages().filter(|m| m["role"] == "tool");
            (
                list(calls.map(|c| &c["id"]).collect()),
                list(results.map(|r| &r["tool_call_id"]).collect()),
            )
        }
    }
}

#[tokio::test]
async fn history_survives_any_switch() {
    // Следы родных блоков каждого провайдера.
    let marks = ["c2ln", "ZW5j", "reasoning_content"];
    for (from, mark) in KINDS.into_iter().zip(marks) {
        let source = Server::start(vec![Reply::sse(Sample::calls(&CALLS).body(from))]).await;
        let messages = conversation(&source, from).await;
        for to in KINDS {
            let target = Server::start(vec![Reply::sse(Sample::text("Да").body(to))]).await;
            // Тот же провайдер — значит тот же адрес.
            let server = if from == to { &source } else { &target };
            let mut request = request();
            request.messages.clone_from(&messages);
            let (_, error) = collect(chat_with(server, to, &request).await).await;
            assert_eq!(error, None, "{from:?} -> {to:?}");
            let body = server.requests().last().unwrap().body.clone();
            let text = body.to_string();
            assert_eq!(
                text.contains(mark),
                from == to,
                "{from:?} -> {to:?}: {text}"
            );
            assert!(!text.contains("\"native\""));
            assert!(text.contains("Ищу 👋") && text.contains("result tabs"));
            let (calls, results) = ids(to, &body);
            assert_eq!(calls, results, "{from:?} -> {to:?}");
            assert_eq!(calls.len(), 2);
            if from != to {
                assert!(calls.iter().all(|id| !id.contains([' ', '/'])), "{calls:?}");
            }
        }
        // Тот же вид, но другой адрес: чужой сервер подписей не получает.
        let other = Server::start(vec![Reply::sse(Sample::text("Да").body(from))]).await;
        let mut request = request();
        request.messages = messages;
        let (_, error) = collect(chat_with(&other, from, &request).await).await;
        assert_eq!(error, None);
        assert!(
            !other.requests()[0].body.to_string().contains(mark),
            "{from:?}"
        );
    }
}

#[tokio::test]
async fn native_blocks_go_back_unchanged() {
    let kind = ProviderKind::Anthropic;
    let server = Server::start(vec![Reply::sse(Sample::calls(&CALLS).body(kind))]).await;
    let mut request = request();
    request.messages = conversation(&server, kind).await;
    let _ = chat_with(&server, kind, &request).await.unwrap();
    let body = &server.requests()[1].body;
    let content = &body["messages"][1]["content"];
    assert_eq!(
        content[0],
        json!({"type": "thinking", "thinking": "Думаю", "signature": "c2ln"})
    );
    assert_eq!(content[1]["text"], "Ищу 👋");
    assert_eq!(content[2]["input"], json!({"q": "a"}));
    // Начало диалога не меняется от запроса к запросу.
    let first = &server.requests()[0].body;
    for field in ["system", "tools"] {
        assert_eq!(first[field], body[field]);
    }
    assert_eq!(first["messages"][0], body["messages"][0]);
}

#[tokio::test]
async fn rejected_native_blocks_are_dropped_once() {
    let signature = json!({"error": {"type": "invalid_request_error",
        "message": "messages.1.content.0: Invalid `signature` in `thinking` block"}});
    let encrypted = json!({"error": {"code": "invalid_encrypted_content", "message": "no"}});
    for (kind, error, mark) in [
        (ProviderKind::Anthropic, signature, "c2ln"),
        (ProviderKind::OpenAi, encrypted, "ZW5j"),
    ] {
        let second = Reply::sse(Sample::calls(&CALLS).body(kind));
        let bad = Reply::json(400, &error);
        let good = Reply::sse(Sample::text("Да").body(kind));
        let server = Server::start(vec![second.clone(), bad.clone(), good]).await;
        let mut request = request();
        request.messages = conversation(&server, kind).await;
        let (_, error) = collect(chat_with(&server, kind, &request).await).await;
        assert_eq!(error, None);
        let requests = server.requests();
        assert_eq!(requests.len(), 3);
        assert!(requests[1].body.to_string().contains(mark));
        assert!(!requests[2].body.to_string().contains(mark));

        let server = Server::start(vec![second, bad]).await;
        request.messages = conversation(&server, kind).await;
        let error = chat_with(&server, kind, &request).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Rejected);
        assert_eq!(server.requests().len(), 3, "no endless loop");
    }
}

#[tokio::test]
async fn thinking_follows_the_model_data() {
    // OpenAI: сервер отказал из-за рассуждений — запрос повторяется без них.
    let kind = ProviderKind::OpenAi;
    let bad = json!({"error": {"code": "unsupported_parameter", "param": "reasoning.summary", "message": "no"}});
    let good = Reply::sse(Sample::text("Да").body(kind));
    let server = Server::start(vec![Reply::json(400, &bad), good]).await;
    assert_eq!(collect(chat(&server, kind).await).await.1, None);
    let requests = server.requests();
    assert_eq!(requests[0].body["reasoning"], json!({"summary": "auto"}));
    assert_eq!(requests[1].body["reasoning"], Value::Null);

    let kind = ProviderKind::Anthropic;
    let server = Server::start(vec![Reply::sse(Sample::text("Да").body(kind))]).await;
    let adaptive = json!({"type": "adaptive", "display": "summarized"});
    let budget = json!({"type": "enabled", "budget_tokens": 8000});
    for (thinking, show, expected) in [
        (ThinkingSupport::Adaptive, true, adaptive),
        (ThinkingSupport::Adaptive, false, Value::Null),
        (ThinkingSupport::Budget, true, budget),
        (ThinkingSupport::No, true, Value::Null),
        (ThinkingSupport::Unknown, true, Value::Null),
    ] {
        let mut request = request();
        request.model.thinking = thinking;
        request.show_thinking = show;
        let _ = chat_with(&server, kind, &request).await.unwrap();
        let body = server.requests().last().unwrap().body.clone();
        assert_eq!(body["thinking"], expected, "{thinking:?}");
    }
    // Предел ответа не больше, чем может модель.
    let mut request = request();
    request.model.max_output_tokens = Some(8_192);
    let _ = chat_with(&server, kind, &request).await.unwrap();
    assert_eq!(server.requests().last().unwrap().body["max_tokens"], 8_192);
}

#[tokio::test]
async fn gaps_in_the_history_are_filled() {
    let call = |id: &str| ToolCall {
        id: id.into(),
        name: "find".into(),
        arguments: serde_json::Map::new(),
    };
    let answer = |text: &str, tool_calls| {
        Message::Assistant(AssistantMessage {
            text: text.into(),
            tool_calls,
            native: None,
        })
    };
    let mut request = request();
    request.messages = vec![
        Message::user("a"),
        // Вызов не выполнен, id повторяется в следующем ответе.
        answer("", vec![call("same")]),
        Message::user("b"),
        answer("", vec![call("same")]),
        Message::ToolResults {
            results: vec![ToolResult {
                call_id: "same".into(),
                text: "ok".into(),
                is_error: false,
            }],
        },
        answer("", vec![]),
        Message::user("c"),
        Message::user("d"),
    ];
    for kind in KINDS {
        let server = Server::start(vec![Reply::sse(Sample::text("Да").body(kind))]).await;
        let (_, error) = collect(chat_with(&server, kind, &request).await).await;
        assert_eq!(error, None);
        let body = &server.requests()[0].body;
        let (calls, results) = ids(kind, body);
        assert_eq!(calls, results);
        assert_ne!(calls[0], calls[1]);
        let text = body.to_string();
        assert!(text.contains("The tool was not run.") && text.contains(r"c\n\nd"));

        // Модель без инструментов читает вызовы как текст.
        let mut plain = request.clone();
        plain.model = Model {
            tools: Some(false),
            ..Model::named("small")
        };
        let _ = chat_with(&server, kind, &plain).await.unwrap();
        let body = &server.requests()[1].body;
        assert!(body["tools"].is_null() && ids(kind, body).0.is_empty());
        assert!(body.to_string().contains("[Result of tool find {}]"));
    }

    // Ошибки вызывающего кода не доходят до сервера.
    let stray = Message::ToolResults { results: vec![] };
    for messages in [
        vec![],
        vec![answer("x", vec![])],
        vec![Message::user("a"), stray],
    ] {
        request.messages = messages;
        let server = Server::start(vec![Reply::json(500, &Value::Null)]).await;
        let error = chat_with(&server, ProviderKind::Compatible, &request).await;
        assert_eq!(error.unwrap_err().kind, ErrorKind::InvalidRequest);
        assert!(server.requests().is_empty());
    }
}
