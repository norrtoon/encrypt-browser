//! Поток, вызовы инструментов, отмена, обрывы, пределы.
#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use encrypt_ai_providers::{ErrorKind, Event, ProviderKind, StopReason, Usage};
use serde_json::{Value, json};
use support::*;

fn text(events: &[Event]) -> String {
    let parts = events.iter().filter_map(|event| match event {
        Event::Text(text) => Some(text.as_str()),
        _ => None,
    });
    parts.collect()
}

fn has_call(events: &[Event]) -> bool {
    (events.iter()).any(|event| matches!(event, Event::ToolCall(_) | Event::Done { .. }))
}

#[tokio::test]
async fn split_anywhere_gives_the_same_reply() {
    let sample = Sample::calls(&[
        ("call_a", "find", r#"{"q":"кот 🐈"}"#),
        ("call_b", "find", r#"{"q":"b","n":[1,2]}"#),
        ("call_c", "tabs", ""),
    ]);
    for kind in KINDS {
        for size in [1, 2, 3, 5, 64, usize::MAX] {
            let reply = Reply::sse(sample.body(kind)).chunk(size);
            let (events, error) = ask(kind, reply).await;
            assert_eq!(error, None, "{kind:?} {size}");
            assert_eq!(text(&events), "Ищу 👋");
            let thinking = Event::Thinking("Думаю".into());
            assert_eq!(events.iter().filter(|e| **e == thinking).count(), 1);
            let started = |e: &&Event| matches!(e, Event::ToolCallStarted { .. });
            assert_eq!(events.iter().filter(started).count(), 3);
            let usage = events.iter().rev().find_map(|event| match event {
                Event::Usage(usage) => Some(*usage),
                _ => None,
            });
            let expected = Usage {
                input_tokens: 10,
                cached_tokens: 7,
                output_tokens: 20,
            };
            assert_eq!(usage, Some(expected), "{kind:?}");

            let Some(Event::Done { stop, message }) = events.last() else {
                panic!("no end: {events:?}");
            };
            assert_eq!(*stop, StopReason::ToolUse);
            assert_eq!(message.text, "Ищу 👋");
            assert!(message.native.is_some());
            let calls: Vec<Value> = (message.tool_calls.iter())
                .map(|call| json!([call.id, call.name, call.arguments]))
                .collect();
            let expected = [
                json!(["call_a", "find", {"q": "кот 🐈"}]),
                json!(["call_b", "find", {"q": "b", "n": [1, 2]}]),
                json!(["call_c", "tabs", {}]),
            ];
            assert_eq!(calls, expected);
            let events: Vec<_> = (events.iter())
                .filter_map(|event| match event {
                    Event::ToolCall(call) => Some(call),
                    _ => None,
                })
                .collect();
            assert_eq!(events, message.tool_calls.iter().collect::<Vec<_>>());
        }
    }
}

#[tokio::test]
async fn request_has_the_expected_form() {
    for (kind, path) in [
        (ProviderKind::Anthropic, "/v1/messages"),
        (ProviderKind::OpenAi, "/v1/responses"),
        (ProviderKind::Compatible, "/v1/chat/completions"),
    ] {
        let server = Server::start(vec![Reply::sse(Sample::text("Да").body(kind))]).await;
        let (events, error) = collect(chat(&server, kind).await).await;
        assert_eq!(error, None);
        let last = events.last();
        assert!(matches!(
            last,
            Some(Event::Done {
                stop: StopReason::EndTurn,
                ..
            })
        ));
        let request = &server.requests()[0];
        assert!(request.head.starts_with(&format!("POST {path} ")));
        assert!(
            request
                .head
                .contains(&format!("authorization: Bearer {KEY}")),
            "{}",
            request.head
        );
        assert_eq!(request.body["model"], "test-model");
        assert_eq!(request.body["stream"], true);
        assert_eq!(request.body["tools"].as_array().unwrap().len(), 1);
        assert!(!request.body.to_string().contains(KEY));
        let all = request.body.to_string();
        assert!(all.contains("Be brief.") && all.contains("Привет"));
        if kind == ProviderKind::OpenAi {
            assert_eq!(request.body["store"], false);
        }
    }
}

#[tokio::test]
async fn truncated_or_invalid_calls_are_errors() {
    let bad = [
        Sample::calls(&[("a", "find", r#"{"q":"x"}"#), ("b", "find", r#"{"q":"уда"#)]),
        Sample::calls(&[("a", "find", r#"{"q":"x"}"#)]).stop("length"),
        Sample::calls(&[("a", "find", r#"{"q":"уда"#)]).stop("length"),
        Sample::calls(&[("a", "find", "[1]")]),
        Sample::calls(&[("a", "find", r#"{"q":1}{"q":2}"#)]),
        Sample::calls(&[("a", "", "{}")]),
    ];
    for kind in KINDS {
        for (number, sample) in bad.iter().enumerate() {
            let (events, error) = ask(kind, Reply::sse(sample.body(kind))).await;
            let error = error.map(|error| error.kind);
            assert_eq!(error, Some(ErrorKind::InvalidToolCall), "{kind:?} {number}");
            assert!(!has_call(&events), "{kind:?} {number}");
            assert_eq!(text(&events), "Ищу 👋", "the text is kept");
        }
        let sample = Sample::text("Длинно").stop("length");
        let (events, error) = ask(kind, Reply::sse(sample.body(kind))).await;
        assert_eq!(error, None);
        let last = events.last();
        assert!(matches!(
            last,
            Some(Event::Done {
                stop: StopReason::MaxTokens,
                ..
            })
        ));
    }
}

#[tokio::test]
async fn cancel_closes_the_connection() {
    let soon = Duration::from_secs(2);
    for kind in KINDS {
        // Во время ответа.
        let body = Sample::text("Привет, мир").body(kind);
        let part = &body.as_bytes()[..body.len() / 2];
        let server = Server::start(vec![Reply::sse(part).end(End::Hang)]).await;
        let mut stream = chat(&server, kind).await.unwrap();
        assert!(stream.next().await.unwrap().is_ok());
        drop(stream);
        let gone = tokio::time::timeout(soon, server.gone.notified()).await;
        assert!(gone.is_ok(), "{kind:?}");

        // До заголовков ответа.
        let server = Server::start(vec![Reply::sse("").end(End::Silent)]).await;
        let wait = tokio::time::timeout(Duration::from_millis(200), chat(&server, kind));
        assert!(wait.await.is_err());
        let gone = tokio::time::timeout(soon, server.gone.notified()).await;
        assert!(gone.is_ok(), "{kind:?}");
        assert_eq!(server.requests().len(), 1);
    }
}

#[tokio::test]
async fn broken_stream_is_an_error_and_is_not_repeated() {
    for kind in KINDS {
        let body = Sample::calls(&[("a", "find", r#"{"q":"x"}"#)]).body(kind);
        let end = body
            .find("tool_use\",\"stop_seq")
            .or(body.find("response.completed"));
        let end = end
            .or(body.find("\"finish_reason\":\"tool_calls\""))
            .unwrap();
        for cut in [0, 1, end / 3, end / 2, end] {
            for finish in [End::Cut, End::Whole] {
                let reply = Reply::sse(&body.as_bytes()[..cut]).end(finish);
                let server = Server::start(vec![reply]).await;
                let (events, error) = collect(chat(&server, kind).await).await;
                let kind_of = error.map(|error| error.kind);
                assert_eq!(kind_of, Some(ErrorKind::Interrupted), "{kind:?} {cut}");
                assert!(!has_call(&events));
                assert_eq!(server.requests().len(), 1, "{kind:?} {cut}");
            }
        }
    }
}

#[tokio::test]
async fn silent_server_times_out() {
    for kind in KINDS {
        let server = Server::start(vec![Reply::sse("").end(End::Silent)]).await;
        let settings = encrypt_ai_providers::Settings {
            read_timeout: Duration::from_millis(100),
            retry_delay: Duration::from_millis(1),
        };
        let connector = encrypt_ai_providers::Connector::new(settings).unwrap();
        let endpoint = server.endpoint(kind);
        let result = connector.chat(&endpoint, Some(&key()), &request()).await;
        assert_eq!(result.unwrap_err().kind, ErrorKind::Unavailable, "{kind:?}");
    }
}

#[tokio::test]
async fn compatible_servers_may_deviate() {
    let kind = ProviderKind::Compatible;
    let chunk = |delta: Value, finish: Value| json!({"choices": [{"delta": delta, "finish_reason": finish}]});
    // Номера и id нет, аргументы объектом, причина `stop`, нет `[DONE]`.
    let body = sse(&[
        chunk(
            json!({"tool_calls": [{"function": {"name": "find", "arguments": {"q": "a"}}}]}),
            Value::Null,
        ),
        chunk(json!({}), "stop".into()),
    ]);
    let (events, error) = ask(kind, Reply::sse(body)).await;
    assert_eq!(error, None);
    let Some(Event::Done { stop, message }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(*stop, StopReason::ToolUse);
    assert_eq!(message.tool_calls[0].id, "call_0");
    assert_eq!(message.tool_calls[0].arguments["q"], "a");

    // Номер у всех вызовов 0, различаются id. Подпись Gemini сохраняется.
    let call = |id: &str| {
        json!({"tool_calls": [{"index": 0, "id": id, "extra_content": {"s": id},
               "function": {"name": "find", "arguments": "{}"}}]})
    };
    let body = sse(&[
        chunk(call("x"), Value::Null),
        chunk(call("y"), Value::Null),
        chunk(json!({}), "tool_calls".into()),
    ]);
    let (events, error) = ask(kind, Reply::sse(body)).await;
    assert_eq!(error, None);
    let Some(Event::Done { message, .. }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(message.tool_calls.len(), 2);
    let native = serde_json::to_value(&message.native).unwrap();
    assert_eq!(
        native["blocks"][0]["tool_calls"][1]["extra_content"]["s"],
        "y"
    );

    // Обрыв после причины остановки: ответ уже целый.
    let body = sse(&[chunk(json!({"content": "Да"}), "stop".into())]);
    let (events, error) = ask(kind, Reply::sse(body).end(End::Cut)).await;
    assert_eq!(error, None);
    assert!(matches!(events.last(), Some(Event::Done { .. })));

    // Куски reasoning_details склеиваются.
    let detail = |text: &str| json!({"reasoning": text, "reasoning_details": [{"type": "reasoning.text", "index": 0, "text": text}]});
    let body = sse(&[
        chunk(detail("a"), Value::Null),
        chunk(detail("b"), Value::Null),
        chunk(json!({"content": "Да"}), "stop".into()),
    ]);
    let (events, _) = ask(kind, Reply::sse(body)).await;
    let Some(Event::Done { message, .. }) = events.last() else {
        panic!("{events:?}");
    };
    let native = serde_json::to_value(&message.native).unwrap();
    let message = &native["blocks"][0];
    assert_eq!(message["reasoning"], "ab");
    assert_eq!(
        message["reasoning_details"],
        json!([{"type": "reasoning.text", "index": 0, "text": "ab"}])
    );
}

#[tokio::test]
async fn endless_replies_are_stopped() {
    for kind in KINDS {
        let huge = format!("data: {}", "x".repeat(17 * 1024 * 1024));
        let (events, error) = ask(kind, Reply::sse(huge).end(End::Hang)).await;
        assert_eq!(error.map(|e| e.kind), Some(ErrorKind::Protocol), "{kind:?}");
        assert!(events.is_empty());

        let calls: Vec<_> = (0..200).map(|_| ("same", "find", "{}")).collect();
        let (events, error) = ask(kind, Reply::sse(Sample::calls(&calls).body(kind))).await;
        assert!(error.is_some() && !has_call(&events), "{kind:?}");
    }
}

/// Испорченный ответ не роняет модуль, а готовые вызовы приходят только вместе с концом.
#[tokio::test]
async fn damaged_streams_never_panic() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % limit as u64).unwrap()
    };
    for kind in KINDS {
        let body =
            Sample::calls(&[("a", "find", r#"{"q":"кот"}"#), ("b", "find", "{}")]).body(kind);
        for round in 0..300 {
            let mut bytes = body.clone().into_bytes();
            for _ in 0..=random(4) {
                let at = random(bytes.len());
                match random(4) {
                    0 => bytes[at] = u8::try_from(random(256)).unwrap(),
                    1 => drop(bytes.drain(at..(at + 1 + random(40)).min(bytes.len()))),
                    2 => bytes.insert(at, b"\n\r\"{}[]0,:"[random(10)]),
                    _ => {
                        let part = bytes[at..(at + random(200)).min(bytes.len())].to_vec();
                        bytes.splice(at..at, part);
                    }
                }
            }
            let (events, error) = ask(kind, Reply::sse(bytes)).await;
            let done = matches!(events.last(), Some(Event::Done { .. }));
            assert_eq!(done, error.is_none(), "{kind:?} {round}: {error:?}");
            assert!(done || !has_call(&events), "{kind:?} {round}");
        }
    }
}
