//! Поисковики, разбор ввода адресной строки и подсказки.
//!
//! Чистая логика: без CEF, сети и базы. Кандидатов для подсказок (историю,
//! закладки, вкладки) передаёт вызывающий код. Набранный текст никуда не
//! отправляется: подсказок от поисковика здесь нет намеренно.

mod engines;
mod input;
mod settings;
mod suggest;

pub use engines::{BuiltinEngine, CustomEngine, SearchEngine, TemplateError};
pub use input::{Destination, Input, destination, parse_input};
pub use settings::{EngineId, SaveError, SearchSettings};
pub use suggest::{Candidate, Folded, Source, Suggestion, suggest, suggest_folded};
