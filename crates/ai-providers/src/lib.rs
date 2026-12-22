//! Провайдеры моделей: Anthropic, OpenAI и любой OpenAI-совместимый адрес.
//!
//! Общий вход — [`Connector`]: по адресу, ключу и [`ChatRequest`] он отдаёт
//! [`ChatStream`], поток событий ответа. Модуль ничего не хранит, не выполняет
//! инструменты и не показывает интерфейс.
//!
//! - **Протоколы.** Anthropic — Messages API через официальный SDK; OpenAI —
//!   Responses API (новые модели не вызывают функции через Chat Completions);
//!   остальные — Chat Completions, его понимают все совместимые серверы.
//! - **Ключ** приходит с каждым вызовом и живёт, пока жив запрос. Перенаправления
//!   не выполняются, поэтому ключ не уходит на чужой адрес.
//! - **Отмена** — уничтожить [`ChatStream`] или future: соединение закрывается.
//! - **Среда.** Нужен tokio с включёнными таймерами и вводом-выводом.

#![forbid(unsafe_code)]

mod anthropic_api;
mod connector;
mod endpoint;
mod error;
mod event;
mod history;
mod http;
mod key;
mod message;
mod model;
mod openai_chat;
mod openai_responses;
mod sse;

pub use connector::{Connector, Settings};
pub use endpoint::{Endpoint, ProviderKind};
pub use error::{Error, ErrorKind};
pub use event::{ChatStream, Event, StopReason, Usage};
pub use key::ApiKey;
pub use message::{
    AssistantMessage, ChatRequest, Message, NativeBlocks, ToolCall, ToolResult, ToolSpec,
};
pub use model::{Model, ThinkingSupport};

// Связь задана заранее по SPEC §4; уберётся, когда понадобятся общие типы.
use encrypt_core as _;
