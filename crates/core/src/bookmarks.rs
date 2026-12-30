//! Дерево закладок. Идентификаторы SQLite передаём строками без потери точности в JS.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub parent: Option<String>,
    pub title: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Edit {
    Save {
        id: Option<String>,
        parent: Option<String>,
        title: String,
        url: Option<String>,
    },
    Remove {
        id: String,
    },
    Reorder {
        id: String,
        delta: i8,
    },
    Undo,
}
