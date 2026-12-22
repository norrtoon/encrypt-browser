//! Общий для потоков вход: текущий движок и сайты-исключения.

use std::sync::{Arc, PoisonError, RwLock};

use crate::engine::{Cosmetics, Decision, EngineError, FilterEngine, RequestInfo};
use crate::sites::SiteExceptions;

/// Блокировщик, который можно держать в `Arc` и вызывать из любого потока.
///
/// Движок и исключения подменяются целиком. Замок держится только на время
/// копирования указателя, поэтому проверки не ждут сборки и загрузки списков.
/// Пока движка нет, всё пропускается. Если на запросе случилась внутренняя ошибка
/// библиотеки, он пропускается, а движок отключается до следующей замены.
#[derive(Debug, Default)]
pub struct AdBlocker {
    engine: RwLock<Option<Arc<FilterEngine>>>,
    exceptions: RwLock<Arc<SiteExceptions>>,
}

impl AdBlocker {
    /// Без движка: пропускает всё.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ставит новый движок. Начатые проверки закончатся на прежнем.
    pub fn set_engine(&self, engine: FilterEngine) {
        let old = self.swap_engine(Some(Arc::new(engine)));
        drop(old); // Уже без замка: освобождение памяти не задерживает проверки.
    }

    pub fn has_engine(&self) -> bool {
        self.engine().is_some()
    }

    pub fn set_exceptions(&self, exceptions: SiteExceptions) {
        *self
            .exceptions
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(exceptions);
    }

    pub fn exceptions(&self) -> Arc<SiteExceptions> {
        Arc::clone(
            &self
                .exceptions
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Решение по запросу.
    pub fn check(&self, request: &RequestInfo<'_>) -> Decision {
        self.with_engine(request.page_url, |e| e.check(request))
            .unwrap_or(Decision::Allow)
    }

    /// Что скрыть на странице. Для сайта-исключения — ничего.
    pub fn cosmetics(&self, page_url: &str) -> Cosmetics {
        self.with_engine(page_url, |e| e.cosmetics(page_url))
            .unwrap_or_default()
    }

    /// Селекторы общих правил для классов и id страницы, см.
    /// [`FilterEngine::generic_selectors`].
    pub fn generic_selectors(
        &self,
        page_url: &str,
        page: &Cosmetics,
        classes: &[&str],
        ids: &[&str],
    ) -> Vec<String> {
        self.with_engine(page_url, |e| e.generic_selectors(page, classes, ids))
            .unwrap_or_default()
    }

    fn with_engine<T>(
        &self,
        page_url: &str,
        f: impl FnOnce(&FilterEngine) -> Result<T, EngineError>,
    ) -> Option<T> {
        let engine = self.engine()?;
        if self.exceptions().contains(page_url) {
            return None;
        }
        match f(&engine) {
            Ok(value) => Some(value),
            Err(_) => {
                self.disable(&engine);
                None
            }
        }
    }

    fn engine(&self) -> Option<Arc<FilterEngine>> {
        self.engine
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn swap_engine(&self, new: Option<Arc<FilterEngine>>) -> Option<Arc<FilterEngine>> {
        std::mem::replace(
            &mut *self.engine.write().unwrap_or_else(PoisonError::into_inner),
            new,
        )
    }

    /// После паники внутренний замок библиотеки «отравлен», и каждая следующая
    /// проверка паниковала бы снова.
    fn disable(&self, broken: &Arc<FilterEngine>) {
        let mut current = self.engine.write().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_some_and(|e| Arc::ptr_eq(e, broken)) {
            *current = None;
        }
    }
}
