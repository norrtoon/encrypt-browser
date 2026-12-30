//! Служебный интерфейс получает только имена и идентификаторы, без путей и URL.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Pause,
    Resume,
    Cancel,
    Retry,
    Keep,
    Discard,
    Open,
    Reveal,
    Forget,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Paused,
    Cancelled,
    Failed,
    Dangerous,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    pub id: String,
    pub name: String,
    pub host: String,
    pub received: i64,
    pub total: Option<i64>,
    pub speed: Option<i64>,
    pub state: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub gone: bool,
    pub retryable: bool,
}
