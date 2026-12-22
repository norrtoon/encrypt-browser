//! Запрос и история диалога. Историю можно хранить: все типы сериализуются.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Model, ProviderKind};

/// Запрос к модели.
///
/// Систему, инструменты и прошлые сообщения не меняй внутри одного диалога, только
/// дописывай в конец: рассуждения Claude привязаны к началу диалога, и кеш тоже.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub model: Model,
    /// Системный текст; пустой не отправляется.
    pub system: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    /// Предел ответа в токенах; `None` — разумное значение для модели.
    pub max_output_tokens: Option<u64>,
    /// Просить у модели ход рассуждений, если она его отдаёт.
    pub show_thinking: bool,
}

impl ChatRequest {
    /// Запрос без системного текста и инструментов.
    #[must_use]
    pub fn new(model: Model, messages: Vec<Message>) -> Self {
        Self {
            model,
            system: String::new(),
            messages,
            tools: Vec::new(),
            max_output_tokens: None,
            show_thinking: true,
        }
    }
}

/// Описание инструмента.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema аргументов, объект.
    pub input_schema: Value,
}

/// Сообщение истории.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Message {
    User {
        text: String,
    },
    Assistant(AssistantMessage),
    /// Все результаты вызовов предыдущего ответа, одним сообщением.
    ToolResults {
        results: Vec<ToolResult>,
    },
}

impl Message {
    #[must_use]
    pub fn user(text: impl Into<String>) -> Self {
        Self::User { text: text.into() }
    }
}

/// Ответ модели: приходит в [`Event::Done`](crate::Event::Done).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AssistantMessage {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// Особые блоки провайдера (рассуждения с подписью и т. п.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<NativeBlocks>,
}

/// Ответ в родном виде провайдера. Хранится как есть и возвращается только туда же;
/// другой провайдер получит `text` и `tool_calls`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeBlocks {
    pub(crate) provider: ProviderKind,
    pub(crate) address: String,
    pub(crate) blocks: Vec<Value>,
}

/// Вызов инструмента с проверенными аргументами: это полный JSON-объект.
/// Соответствие схеме инструмента проверяет тот, кто его выполняет.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Map<String, Value>,
}

/// Результат вызова инструмента.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolResult {
    /// [`ToolCall::id`].
    pub call_id: String,
    pub text: String,
    #[serde(default)]
    pub is_error: bool,
}
