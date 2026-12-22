//! Ошибки, понятные интерфейсу.

use std::fmt;
use std::time::Duration;

use serde_json::Value;

use crate::ApiKey;
use crate::key::clean;

/// Ошибка запроса или потока.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    /// Подробность на английском, часто слова сервера: недоверенный текст без ключа,
    /// не длиннее 500 символов.
    pub detail: String,
}

/// Вид ошибки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Адрес не подходит, по нему нет API или он перенаправляет в другое место.
    Address,
    /// Ключа нет, или сервер его не принял.
    Auth,
    /// Ключ верный, но доступа нет: регион, права, модель закрыта.
    Forbidden,
    /// Кончились деньги или месячный предел расходов.
    Billing,
    /// Слишком много запросов.
    RateLimited {
        retry_after: Option<Duration>,
    },
    ModelNotFound,
    /// Диалог не помещается в модель.
    ContextTooLong,
    /// Модель или фильтр провайдера отказались отвечать.
    Refused,
    /// Нет связи, или сервер не справляется.
    Unavailable,
    /// Ответ оборвался на середине.
    Interrupted,
    /// Вызов инструмента обрезан или испорчен. Ничего выполнять нельзя.
    InvalidToolCall,
    /// Сервер отверг запрос по другой причине.
    Rejected,
    /// Запрос собран неверно, он не отправлялся.
    InvalidRequest,
    /// Ответ непонятен или превысил пределы.
    Protocol,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub(crate) fn protocol(detail: &str) -> Self {
        Self::new(ErrorKind::Protocol, detail)
    }

    pub(crate) fn interrupted() -> Self {
        Self::new(ErrorKind::Interrupted, "the connection closed too early")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            ErrorKind::Address => "bad provider address",
            ErrorKind::Auth => "the key was not accepted",
            ErrorKind::Forbidden => "access denied",
            ErrorKind::Billing => "out of credit",
            ErrorKind::RateLimited { .. } => "too many requests",
            ErrorKind::ModelNotFound => "model not found",
            ErrorKind::ContextTooLong => "the conversation is too long",
            ErrorKind::Refused => "the model declined to answer",
            ErrorKind::Unavailable => "the server is unavailable",
            ErrorKind::Interrupted => "the reply was cut off",
            ErrorKind::InvalidToolCall => "invalid tool call",
            ErrorKind::Rejected => "the server rejected the request",
            ErrorKind::InvalidRequest => "invalid request",
            ErrorKind::Protocol => "unexpected reply from the server",
        };
        write!(f, "{kind}: {}", self.detail)
    }
}

impl std::error::Error for Error {}

/// Что исправить в запросе, чтобы сервер его принял.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Remedy {
    /// Убрать особые блоки: сервер не принял подписанные рассуждения (сменился
    /// ключ, модель или начало диалога).
    DropNative,
    /// Не просить рассуждения: модель их не умеет или аккаунт не подтверждён.
    DropThinking,
}

/// Ошибка, пришедшая от сервера, в разобранном виде.
#[derive(Debug, Default)]
pub(crate) struct ServerError {
    pub status: Option<u16>,
    pub retry_after: Option<Duration>,
    kind: String,
    code: String,
    param: String,
    message: String,
}

impl ServerError {
    /// Разбирает тело ошибки. Формы: `{"error":{…}}`, `{"error":"…"}`, то же в
    /// массиве, `{"message":"…"}`, событие Responses `{"type":"error","code":…}`.
    /// Нераспознанное тело в текст ошибки не попадает.
    pub(crate) fn parse(status: Option<u16>, body: &Value) -> Self {
        let body = body.get(0).unwrap_or(body);
        let error = match &body["error"] {
            Value::Null => body,
            error => error,
        };
        let text = |value: &Value| match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => String::new(),
        };
        let code = match &error["details"]["error_code"] {
            Value::Null => text(&error["code"]),
            code => text(code),
        };
        Self {
            // OpenRouter присылает HTTP-статус числом в `code` посреди потока.
            status: status.or_else(|| code.parse().ok().filter(|c| (400..600).contains(c))),
            retry_after: None,
            kind: text(&error["type"]),
            message: match error {
                Value::String(message) => message.clone(),
                _ => text(&error["message"]),
            },
            param: text(&error["param"]),
            code,
        }
    }

    pub(crate) fn remedy(&self) -> Option<Remedy> {
        if !matches!(self.status, Some(400 | 403 | 422)) {
            return None;
        }
        let message = self.message.to_lowercase();
        if self.code == "invalid_encrypted_content"
            || (message.contains("signature") && message.contains("thinking"))
        {
            Some(Remedy::DropNative)
        } else if self.param.starts_with("reasoning") {
            Some(Remedy::DropThinking)
        } else {
            None
        }
    }

    pub(crate) fn into_error(self, key: Option<&ApiKey>) -> Error {
        let detail = match (clean(&self.message, key), self.status) {
            (message, _) if !message.is_empty() => message,
            (_, Some(status)) => format!("HTTP {status}"),
            _ => "the server reported an error".to_owned(),
        };
        Error::new(self.classify(), detail)
    }

    fn classify(&self) -> ErrorKind {
        let message = self.message.to_lowercase();
        let named = |names: &[&str]| {
            names
                .iter()
                .any(|name| self.code == *name || self.kind == *name)
        };
        let says = |phrases: &[&str]| phrases.iter().any(|phrase| message.contains(phrase));
        let status = self.status.unwrap_or(0);
        // Сначала точные коды: один статус (429, 400) бывает у разных причин.
        if status == 402
            || named(&[
                "insufficient_quota",
                "credit_balance_exhausted",
                "organization_spend_limit_exceeded",
                "project_spend_limit_exceeded",
                "api_key_spend_limit_exceeded",
                "organization_usage_limit_exceeded",
                "billing_error",
            ])
            || says(&["credit balance is too low", "insufficient balance"])
        {
            return ErrorKind::Billing;
        }
        if status == 401 || named(&["invalid_api_key", "authentication_error"]) {
            return ErrorKind::Auth;
        }
        if status == 413
            || named(&["context_length_exceeded", "request_too_large"])
            || (matches!(status, 0 | 400 | 422)
                && says(&[
                    "prompt is too long",
                    "maximum context length",
                    "context length",
                    "context window",
                ]))
        {
            return ErrorKind::ContextTooLong;
        }
        if named(&[
            "content_filter",
            "content_policy_violation",
            "misalignment_policy_violation",
        ]) {
            return ErrorKind::Refused;
        }
        if named(&["model_not_found"])
            || (status == 404 || self.kind == "not_found_error") && says(&["model"])
            || status == 400 && says(&["not a valid model", "model not exist"])
        {
            return ErrorKind::ModelNotFound;
        }
        if status == 429 || named(&["rate_limit_error", "rate_limit_exceeded", "slow_down"]) {
            return ErrorKind::RateLimited {
                retry_after: self.retry_after,
            };
        }
        if status == 403 || named(&["permission_error"]) {
            return ErrorKind::Forbidden;
        }
        if matches!(status, 408 | 409 | 500..)
            || named(&[
                "overloaded_error",
                "api_error",
                "timeout_error",
                "server_error",
                "server_is_overloaded",
                "service_unavailable_error",
            ])
        {
            return ErrorKind::Unavailable;
        }
        match status {
            300..400 | 404 | 405 => ErrorKind::Address,
            0 => ErrorKind::Interrupted,
            _ => ErrorKind::Rejected,
        }
    }
}
