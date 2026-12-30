//! Поисковики в том виде, в каком они хранятся в настройках: выбранный и список своих.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{BuiltinEngine, CustomEngine, SearchEngine, TemplateError};

/// Приставка в идентификаторе своего поисковика: `own1`, `own2` …
const CUSTOM_PREFIX: &str = "own";

/// Идентификатор поисковика: встроенный (`google`) или свой (`own1`). Свой номер не
/// достаётся другому и после удаления.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum EngineId {
    Builtin(BuiltinEngine),
    Custom(u32),
}

impl Default for EngineId {
    fn default() -> Self {
        Self::Builtin(BuiltinEngine::default())
    }
}

impl EngineId {
    pub fn parse(id: &str) -> Option<Self> {
        if let Some(engine) = BuiltinEngine::from_id(id) {
            return Some(Self::Builtin(engine));
        }
        let number = id.strip_prefix(CUSTOM_PREFIX)?;
        number
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| number.parse().ok())?
            .map(Self::Custom)
    }
}

impl fmt::Display for EngineId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Builtin(engine) => f.write_str(engine.id()),
            Self::Custom(number) => write!(f, "{CUSTOM_PREFIX}{number}"),
        }
    }
}

impl From<EngineId> for String {
    fn from(id: EngineId) -> Self {
        id.to_string()
    }
}

impl TryFrom<String> for EngineId {
    type Error = &'static str;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        Self::parse(&id).ok_or("unknown search engine")
    }
}

/// Почему поисковик не сохранён. Текст показывается пользователю.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SaveError {
    Template(TemplateError),
    /// Поисковик удалили, пока его правили (например, в другом окне).
    NotFound,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Template(err) => err.fmt(f),
            Self::NotFound => f.write_str("этот поисковик уже удалён"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<TemplateError> for SaveError {
    fn from(err: TemplateError) -> Self {
        Self::Template(err)
    }
}

/// Свой поисковик с номером.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct OwnEngine {
    id: EngineId,
    #[serde(flatten)]
    engine: CustomEngine,
}

/// Выбранный поисковик и свои: они не пропадают, когда выбран встроенный.
///
/// В настройках: `{"selected":"own1","custom":[{"id":"own1","name":…,"template":…}],
/// "nextId":2}`. Читается и прежний вид с одним своим ([`Raw`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Raw", rename_all = "camelCase")]
pub struct SearchSettings {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub network_suggestions: bool,
    selected: EngineId,
    custom: Vec<OwnEngine>,
    /// Номер следующего своего поисковика.
    next_id: u32,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            network_suggestions: false,
            selected: EngineId::default(),
            custom: Vec::new(),
            next_id: 1,
        }
    }
}

impl SearchSettings {
    /// Ключ в хранилище настроек.
    pub const KEY: &'static str = "search";

    pub fn selected_id(&self) -> EngineId {
        self.selected
    }

    pub fn selected(&self) -> SearchEngine {
        self.engine(self.selected).unwrap_or_default()
    }

    pub fn engine(&self, id: EngineId) -> Option<SearchEngine> {
        match id {
            EngineId::Builtin(engine) => Some(SearchEngine::Builtin(engine)),
            EngineId::Custom(_) => self
                .custom
                .iter()
                .find(|own| own.id == id)
                .map(|own| SearchEngine::Custom(own.engine.clone())),
        }
    }

    /// Выбирает поисковик. `false` — такого нет, выбор прежний.
    pub fn select(&mut self, id: EngineId) -> bool {
        let known = self.engine(id).is_some();
        if known {
            self.selected = id;
        }
        known
    }

    /// Добавляет свой поисковик (`id` — `None`) или меняет имеющийся.
    pub fn save(
        &mut self,
        id: Option<EngineId>,
        name: &str,
        template: &str,
    ) -> Result<EngineId, SaveError> {
        let engine = CustomEngine::new(name, template)?;
        match id {
            Some(id) => {
                let own = self
                    .custom
                    .iter_mut()
                    .find(|own| own.id == id)
                    .ok_or(SaveError::NotFound)?;
                own.engine = engine;
                Ok(id)
            }
            None => {
                let id = EngineId::Custom(self.next_id);
                self.next_id = self.next_id.saturating_add(1);
                self.custom.push(OwnEngine { id, engine });
                Ok(id)
            }
        }
    }

    /// Удаляет свой поисковик. Если он был выбран, выбирается поисковик по умолчанию.
    pub fn delete(&mut self, id: EngineId) {
        self.custom.retain(|own| own.id != id);
        if self.engine(self.selected).is_none() {
            self.selected = EngineId::default();
        }
    }

    /// Свои поисковики в порядке добавления.
    pub fn custom(&self) -> impl Iterator<Item = (EngineId, &CustomEngine)> {
        self.custom.iter().map(|own| (own.id, &own.engine))
    }

    /// Все поисковики для выбора: встроенные, затем свои.
    pub fn options(&self) -> Vec<(EngineId, String)> {
        BuiltinEngine::ALL
            .into_iter()
            .map(|engine| (EngineId::Builtin(engine), engine.name().to_owned()))
            .chain(self.custom().map(|(id, own)| (id, own.name().to_owned())))
            .collect()
    }
}

/// Настройки, как они лежат в файле, до проверки.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    #[serde(default)]
    network_suggestions: bool,
    #[serde(default)]
    selected: Option<RawSelected>,
    #[serde(default)]
    custom: Option<RawCustom>,
    #[serde(default)]
    next_id: u32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawSelected {
    Id(String),
    /// До 1.5: `{"builtin":"google"}`.
    OldBuiltin {
        builtin: String,
    },
    /// До 1.5: `{"custom":{"name":…,"template":…}}`.
    OldCustom {
        custom: RawEngine,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCustom {
    List(Vec<RawEngine>),
    /// До 1.5 свой поисковик был один.
    One(RawEngine),
}

#[derive(Deserialize)]
struct RawEngine {
    #[serde(default)]
    id: String,
    name: String,
    template: String,
}

/// Негодные записи (правка файла руками) пропускаются, остальные остаются.
impl From<Raw> for SearchSettings {
    fn from(raw: Raw) -> Self {
        let mut settings = Self {
            network_suggestions: raw.network_suggestions,
            next_id: raw.next_id.max(1),
            ..Self::default()
        };
        match raw.custom {
            Some(RawCustom::List(list)) => {
                for RawEngine { id, name, template } in list {
                    let id = EngineId::parse(&id);
                    if let (Some(EngineId::Custom(number)), Ok(engine)) =
                        (id, CustomEngine::new(&name, &template))
                    {
                        let id = EngineId::Custom(number);
                        if settings.engine(id).is_none() {
                            settings.custom.push(OwnEngine { id, engine });
                            settings.next_id = settings.next_id.max(number.saturating_add(1));
                        }
                    }
                }
            }
            Some(RawCustom::One(own)) => {
                let _ = settings.save(None, &own.name, &own.template);
            }
            None => {}
        }
        let selected = match raw.selected {
            Some(RawSelected::Id(id)) => EngineId::parse(&id),
            Some(RawSelected::OldBuiltin { builtin }) => {
                BuiltinEngine::from_id(&builtin).map(EngineId::Builtin)
            }
            // Прежний выбранный свой поисковик всегда был и в поле `custom`.
            Some(RawSelected::OldCustom { custom }) => settings
                .custom
                .first()
                .map(|own| own.id)
                .or_else(|| settings.save(None, &custom.name, &custom.template).ok()),
            None => None,
        };
        if let Some(id) = selected {
            settings.select(id);
        }
        settings
    }
}
