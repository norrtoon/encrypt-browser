//! Выбор поисковика в том виде, в каком он хранится в настройках.

use serde::{Deserialize, Serialize};

use crate::{BuiltinEngine, CustomEngine, SearchEngine};

/// Выбранный поисковик и свой, если он задан: свой не пропадает, когда выбран встроенный.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSettings {
    selected: SearchEngine,
    #[serde(default)]
    custom: Option<CustomEngine>,
}

impl SearchSettings {
    /// Ключ в хранилище настроек.
    pub const KEY: &'static str = "search";

    pub fn selected(&self) -> &SearchEngine {
        &self.selected
    }

    /// Выбирает поисковик. Свой заменяет прежний свой.
    pub fn select(&mut self, engine: SearchEngine) {
        if let SearchEngine::Custom(custom) = &engine {
            self.custom = Some(custom.clone());
        }
        self.selected = engine;
    }

    /// Все поисковики для выбора: встроенные и свой в конце.
    pub fn options(&self) -> Vec<SearchEngine> {
        BuiltinEngine::ALL
            .into_iter()
            .map(SearchEngine::Builtin)
            .chain(self.custom.clone().map(SearchEngine::Custom))
            .collect()
    }
}
