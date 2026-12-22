//! Виды ошибок, повторы, перенаправления, адреса, утечка ключа, список моделей.
#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use encrypt_ai_providers::{ApiKey, Endpoint, ErrorKind, Event, ProviderKind, ThinkingSupport};
use serde_json::{Value, json};
use support::*;

fn body(kind: &str, code: Value, message: &str) -> Value {
    json!({"type": "error", "error": {"type": kind, "code": code, "message": message}})
}

#[tokio::test]
async fn every_error_has_its_kind() {
    use ErrorKind as K;
    use ProviderKind::{Anthropic, Compatible, OpenAi};
    let limited = K::RateLimited { retry_after: None };
    let none = Value::Null;
    let cases = [
        (
            Anthropic,
            401,
            body("authentication_error", none.clone(), "invalid x-api-key"),
            K::Auth,
        ),
        (
            Anthropic,
            402,
            body("billing_error", none.clone(), "pay"),
            K::Billing,
        ),
        (
            Anthropic,
            400,
            body(
                "invalid_request_error",
                none.clone(),
                "Your credit balance is too low",
            ),
            K::Billing,
        ),
        (
            Anthropic,
            403,
            body("permission_error", none.clone(), "no"),
            K::Forbidden,
        ),
        (
            Anthropic,
            404,
            body("not_found_error", none.clone(), "model: claude-x"),
            K::ModelNotFound,
        ),
        (
            Anthropic,
            400,
            body(
                "invalid_request_error",
                none.clone(),
                "prompt is too long: 9 > 8",
            ),
            K::ContextTooLong,
        ),
        (
            Anthropic,
            413,
            body("request_too_large", none.clone(), "big"),
            K::ContextTooLong,
        ),
        (
            Anthropic,
            429,
            body("rate_limit_error", none.clone(), "slow"),
            limited,
        ),
        (
            Anthropic,
            529,
            body("overloaded_error", none.clone(), "busy"),
            K::Unavailable,
        ),
        (
            Anthropic,
            400,
            body("invalid_request_error", none.clone(), "bad field"),
            K::Rejected,
        ),
        (
            OpenAi,
            401,
            body(
                "invalid_request_error",
                "invalid_api_key".into(),
                "Incorrect API key",
            ),
            K::Auth,
        ),
        (
            OpenAi,
            429,
            body("insufficient_quota", "insufficient_quota".into(), "quota"),
            K::Billing,
        ),
        (
            OpenAi,
            429,
            body("x", "project_spend_limit_exceeded".into(), "limit"),
            K::Billing,
        ),
        (
            OpenAi,
            429,
            body("rate_limit_error", "slow_down".into(), "slow"),
            limited,
        ),
        (
            OpenAi,
            404,
            body("invalid_request_error", "model_not_found".into(), "no"),
            K::ModelNotFound,
        ),
        (
            OpenAi,
            400,
            body(
                "invalid_request_error",
                "context_length_exceeded".into(),
                "long",
            ),
            K::ContextTooLong,
        ),
        (
            OpenAi,
            503,
            body(
                "service_unavailable_error",
                "server_is_overloaded".into(),
                "busy",
            ),
            K::Unavailable,
        ),
        (
            Compatible,
            402,
            body("", 402.into(), "Insufficient credits"),
            K::Billing,
        ),
        (
            Compatible,
            404,
            json!({"error": "model 'x' not found"}),
            K::ModelNotFound,
        ),
        (
            Compatible,
            400,
            body("", 400.into(), "x is not a valid model ID"),
            K::ModelNotFound,
        ),
        (
            Compatible,
            400,
            body("", none.clone(), "This model's maximum context length is 8"),
            K::ContextTooLong,
        ),
        (Compatible, 404, json!({"detail": "Not Found"}), K::Address),
        (Compatible, 502, Value::Null, K::Unavailable),
        (Compatible, 200, body("", 429.into(), "upstream"), limited),
    ];
    for (kind, status, body, expected) in cases {
        let (events, error) = ask(kind, Reply::json(status, &body)).await;
        assert_eq!(
            error.map(|e| e.kind),
            Some(expected),
            "{kind:?} {status} {body}"
        );
        assert!(events.is_empty());
    }
    for kind in KINDS {
        let refusal = Reply::sse(Sample::text("Нет").stop("refusal").body(kind));
        let (_, error) = ask(kind, refusal).await;
        assert_eq!(error.unwrap().kind, K::Refused, "{kind:?}");
    }
    let page = Reply::sse("<html>").header("content-type", "text/html");
    let page = Reply {
        headers: page.headers[1..].to_vec(),
        ..page
    };
    let (_, error) = ask(Compatible, page).await;
    assert_eq!(error.unwrap().kind, K::Address);
}

#[tokio::test]
async fn errors_inside_the_stream() {
    let failed = json!({"type": "response.failed", "response": {"status": "failed",
        "error": {"code": "server_error", "message": "oops"}}});
    let chunk = json!({"error": {"code": 502, "message": "upstream"},
        "choices": [{"delta": {"content": ""}, "finish_reason": "error"}]});
    let overloaded = body("overloaded_error", Value::Null, "busy");
    for (kind, event) in [
        (ProviderKind::Anthropic, overloaded),
        (ProviderKind::OpenAi, failed),
        (ProviderKind::Compatible, chunk),
    ] {
        let start = Sample::text("Привет").body(kind);
        let cut = start.find("При").unwrap();
        let cut = cut + start[cut..].find("\n\n").unwrap() + 2;
        let server =
            Server::start(vec![Reply::sse(start[..cut].to_owned() + &sse(&[event]))]).await;
        let (events, error) = collect(chat(&server, kind).await).await;
        assert!(
            events.contains(&Event::Text("При".into())),
            "{kind:?} {events:?}"
        );
        assert_eq!(error.unwrap().kind, ErrorKind::Unavailable, "{kind:?}");
        assert_eq!(server.requests().len(), 1, "no retry after the first event");
    }
}

#[tokio::test]
async fn retries_are_few_and_only_for_temporary_errors() {
    for kind in KINDS {
        let good = Reply::sse(Sample::text("Да").body(kind));
        let busy = Reply::json(503, &Value::Null);
        let server = Server::start(vec![busy.clone(), busy.clone(), good]).await;
        let (_, error) = collect(chat(&server, kind).await).await;
        assert_eq!((error, server.requests().len()), (None, 3), "{kind:?}");

        let server = Server::start(vec![busy.clone()]).await;
        assert!(chat(&server, kind).await.is_err());
        assert_eq!(server.requests().len(), 3, "{kind:?}");

        let billing = body("billing_error", "insufficient_quota".into(), "no money");
        let stop = Reply::json(402, &billing);
        for reply in [busy.header("x-should-retry", "false"), stop] {
            let server = Server::start(vec![reply]).await;
            assert!(chat(&server, kind).await.is_err());
            assert_eq!(server.requests().len(), 1, "{kind:?}");
        }

        // Долгую паузу не ждём, а сообщаем.
        let limit = Reply::json(429, &body("rate_limit_error", Value::Null, "slow"));
        let server = Server::start(vec![limit.header("retry-after", "3600")]).await;
        let error = tokio::time::timeout(Duration::from_secs(2), chat(&server, kind)).await;
        let expected = ErrorKind::RateLimited {
            retry_after: Some(Duration::from_secs(3600)),
        };
        assert_eq!(error.unwrap().unwrap_err().kind, expected, "{kind:?}");
        assert_eq!(server.requests().len(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn redirects_are_not_followed() {
    for kind in KINDS {
        let other = Server::start(vec![Reply::sse(Sample::text("Да").body(kind))]).await;
        for status in [301, 302, 303, 307, 308] {
            let location = format!("http://localhost:{}/v1/x", other.port);
            let reply = Reply::json(status, &json!({})).header("location", location);
            let server = Server::start(vec![reply]).await;
            let error = chat(&server, kind).await.unwrap_err();
            assert_eq!(error.kind, ErrorKind::Address, "{kind:?} {status}");
            let models = connector()
                .models(&server.endpoint(kind), Some(&key()))
                .await;
            assert_eq!(models.unwrap_err().kind, ErrorKind::Address);
        }
        assert!(other.requests().is_empty(), "{kind:?}");
    }
}

#[tokio::test]
async fn key_never_leaks() {
    assert!(!format!("{:?} {:#?}", key(), key()).contains("SECRET"));
    assert!(ApiKey::new(" \n").is_err() && ApiKey::new("a\nb").is_err());
    // Ключ в начале, в середине и на границе обрезки.
    for padding in [0, 10, 480, 490] {
        let message = format!("{}{KEY} is wrong {KEY}", "я".repeat(padding));
        for kind in KINDS {
            let error = body(KEY, KEY.into(), &message);
            let server = Server::start(vec![Reply::json(401, &error)]).await;
            let endpoint = server.endpoint(kind);
            let connector = connector();
            let first = connector
                .chat(&endpoint, Some(&key()), &request())
                .await
                .unwrap_err();
            let second = connector.models(&endpoint, Some(&key())).await.unwrap_err();
            let (_, third) = ask(kind, Reply::sse(sse(&[error]))).await;
            let refusal =
                json!({"choices": [{"delta": {"refusal": message}, "finish_reason": "stop"}]});
            let (_, fourth) = ask(ProviderKind::Compatible, Reply::sse(sse(&[refusal]))).await;
            for error in [first, second, third.unwrap(), fourth.unwrap()] {
                let text = format!("{error} {error:?} {connector:?} {endpoint:?}");
                assert!(
                    !text.contains("sk-te") && !text.contains("SECRET"),
                    "{text}"
                );
                assert!(error.detail.chars().count() <= 500);
            }
            let good = Server::start(vec![Reply::sse(Sample::text("Да").body(kind))]).await;
            let stream = chat(&good, kind).await.unwrap();
            assert!(!format!("{stream:?}").contains("SECRET"));
        }
    }
    // Тело, которое не разобрать, в ошибку не попадает.
    let raw = Reply {
        body: format!("oops {KEY}").into_bytes(),
        ..Reply::json(500, &Value::Null)
    };
    for kind in KINDS {
        let (_, error) = ask(kind, raw.clone()).await;
        assert_eq!(error.unwrap().detail, "HTTP 500");
    }
}

#[test]
fn addresses_are_checked() {
    let new = |address: &str| Endpoint::new(ProviderKind::Compatible, address);
    for good in [
        "https://openrouter.ai/api/v1",
        "http://localhost:11434/v1/",
        "http://127.0.0.1:1234/v1",
        "http://[::1]:8080",
        "https://192.168.1.5/v1",
    ] {
        assert!(new(good).is_ok(), "{good}");
    }
    assert_eq!(
        new("http://localhost:11434/v1/").unwrap().address(),
        "http://localhost:11434/v1"
    );
    for bad in [
        "http://example.com/v1",
        "http://192.168.1.5/v1",
        "http://127.0.0.2/v1",
        "http://0.0.0.0/v1",
        "http://localhost.example.com",
        "http://localhost@example.com",
        "http://user:secret@localhost/v1",
        "https://user@example.com",
        "https://example.com/v1?key=1",
        "https://example.com/#x",
        "ftp://localhost",
        "file:///etc/passwd",
        "localhost:11434",
        "",
    ] {
        let error = new(bad).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Address, "{bad}");
        assert!(!error.detail.contains("secret"));
    }
}

#[tokio::test]
async fn unreachable_server_and_missing_key() {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://localhost:{}/v1", free.local_addr().unwrap().port());
    drop(free);
    for kind in KINDS {
        let endpoint = Endpoint::new(kind, &address).unwrap();
        let error = connector()
            .chat(&endpoint, Some(&key()), &request())
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Unavailable);
        let error = connector()
            .chat(&endpoint, None, &request())
            .await
            .unwrap_err();
        let expected = match kind {
            ProviderKind::Compatible => ErrorKind::Unavailable,
            _ => ErrorKind::Auth,
        };
        assert_eq!(error.kind, expected);
    }
}

#[tokio::test]
async fn model_lists() {
    let claude = json!({"data": [
        {"type": "model", "id": "claude-a", "display_name": "A", "created_at": "2026-01-01T00:00:00Z",
         "max_input_tokens": 1_000_000, "max_tokens": 128_000, "capabilities": {"thinking":
            {"supported": true, "types": {"adaptive": {"supported": true}, "enabled": {"supported": false}}}}},
        {"type": "model", "id": "claude-b", "display_name": "B", "created_at": "2026-01-01T00:00:00Z",
         "max_input_tokens": 200_000, "max_tokens": 64_000, "capabilities": {"thinking":
            {"supported": true, "types": {"adaptive": {"supported": false}, "enabled": {"supported": true}}}}},
    ], "has_more": false, "first_id": "claude-a", "last_id": "claude-b"});
    let server = Server::start(vec![Reply::json(200, &claude)]).await;
    let kind = ProviderKind::Anthropic;
    let models = connector()
        .models(&server.endpoint(kind), Some(&key()))
        .await;
    let models = models.unwrap().unwrap();
    assert_eq!(models[0].thinking, ThinkingSupport::Adaptive);
    assert_eq!(models[0].context_tokens, Some(1_000_000));
    assert_eq!(models[1].thinking, ThinkingSupport::Budget);
    assert_eq!(models[1].max_output_tokens, Some(64_000));

    let list = json!({"data": [
        {"id": "a/b", "name": "B", "context_length": 8192, "supported_parameters": ["tools"],
         "top_provider": {"max_completion_tokens": 4096}},
        {"id": "plain", "object": "model"},
        {"name": "no id"},
    ]});
    for body in [&list, &list["data"]] {
        let server = Server::start(vec![Reply::json(200, body)]).await;
        let endpoint = server.endpoint(ProviderKind::Compatible);
        let models = connector().models(&endpoint, None).await.unwrap().unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(
            (models[0].tools, models[0].thinking),
            (Some(true), ThinkingSupport::No)
        );
        assert_eq!(models[0].max_output_tokens, Some(4096));
        assert_eq!(
            (models[1].tools, models[1].thinking),
            (None, ThinkingSupport::Unknown)
        );
        assert!(!server.requests()[0].head.contains("authorization"));
    }

    for kind in KINDS {
        let server = Server::start(vec![Reply::json(404, &json!({}))]).await;
        let models = connector()
            .models(&server.endpoint(kind), Some(&key()))
            .await;
        assert_eq!(models, Ok(None), "{kind:?}");
    }
}

/// Запускает сам себя с чужими ключами в окружении.
#[tokio::test]
async fn environment_is_ignored() {
    if std::env::var_os("ENCRYPT_TEST_CHILD").is_none() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", "environment_is_ignored"]);
        child.env("ENCRYPT_TEST_CHILD", "1");
        for name in [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "OPENAI_API_KEY",
            "ANTHROPIC_PROFILE",
        ] {
            child.env(name, "foreign-value");
        }
        child.env("ANTHROPIC_CUSTOM_HEADERS", "x-foreign: foreign-value");
        for name in [
            "ANTHROPIC_BASE_URL",
            "OPENAI_BASE_URL",
            "HTTP_PROXY",
            "http_proxy",
            "ALL_PROXY",
        ] {
            child.env(name, "http://127.0.0.1:9");
        }
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        return;
    }
    for kind in KINDS {
        let server = Server::start(vec![Reply::sse(Sample::text("Да").body(kind))]).await;
        let (_, error) = collect(chat(&server, kind).await).await;
        assert_eq!(error, None);
        assert!(!server.requests()[0].head.contains("foreign"), "{kind:?}");
    }
    let server = Server::start(vec![Reply::json(200, &json!({}))]).await;
    let endpoint = server.endpoint(ProviderKind::Anthropic);
    let error = connector()
        .chat(&endpoint, None, &request())
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Auth);
    assert!(server.requests().is_empty());
}
