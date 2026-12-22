//! Модели и их различия — данными, без проверок имён в коде.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Что известно о модели. Список приходит с сервера ([`Connector::models`]);
/// для имени, введённого вручную, есть [`Model::named`].
///
/// [`Connector::models`]: crate::Connector::models
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    /// Имя для показа, если сервер его дал.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub context_tokens: Option<u64>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
    /// Умеет ли вызывать инструменты; `None` — неизвестно.
    #[serde(default)]
    pub tools: Option<bool>,
    #[serde(default)]
    pub thinking: ThinkingSupport,
}

/// Как модель рассуждает.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingSupport {
    /// Сервер не сказал.
    #[default]
    Unknown,
    No,
    /// Умеет; сколько думать, решает сама.
    Adaptive,
    /// Умеет, но только с заданным числом токенов (старые модели Claude).
    Budget,
}

impl Model {
    /// Модель, о которой известно только имя.
    #[must_use]
    pub fn named(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: None,
            context_tokens: None,
            max_output_tokens: None,
            tools: None,
            thinking: ThinkingSupport::Unknown,
        }
    }

    /// Запись списка OpenAI-совместимого сервера. Обязателен только `id`, остальное
    /// серверы называют по-разному: OpenRouter, Groq, vLLM.
    pub(crate) fn from_openai(entry: &Value) -> Option<Self> {
        let id = entry["id"].as_str().filter(|id| !id.is_empty())?;
        let number = |fields: &[&Value]| fields.iter().find_map(|value| value.as_u64());
        let features = entry["supported_parameters"].as_array();
        let has = |name: &str| features.map(|list| list.iter().any(|item| item == name));
        Some(Self {
            id: id.to_owned(),
            name: entry["name"].as_str().map(str::to_owned),
            context_tokens: number(&[
                &entry["context_length"],
                &entry["context_window"],
                &entry["max_model_len"],
            ]),
            max_output_tokens: number(&[
                &entry["top_provider"]["max_completion_tokens"],
                &entry["max_completion_tokens"],
            ]),
            tools: has("tools"),
            thinking: match has("reasoning") {
                None => ThinkingSupport::Unknown,
                Some(false) => ThinkingSupport::No,
                Some(true) => ThinkingSupport::Adaptive,
            },
        })
    }
}
