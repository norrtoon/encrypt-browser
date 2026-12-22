//! Папка со списками: тексты, сроки, готовый движок.
//!
//! ```text
//! <папка>/<id>.txt      текст списка
//! <папка>/state.json    сроки и ошибки обновления
//! <папка>/engine.dat    готовый движок и отпечаток текстов, из которых он собран
//! ```
//!
//! Всё, кроме текстов, восстановимо: потеря `state.json` или `engine.dat` ведёт к
//! проверке обновлений и пересборке, а не к сбою.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::engine::{EngineError, FilterEngine};
use crate::lists::{ListError, ListSource, expires};

const ENGINE_MAGIC: &[u8; 8] = b"ENCADB\x00\x01";
const ENGINE_HEADER: usize = ENGINE_MAGIC.len() + 8;

/// Повтор после ошибки: через 10 минут, дальше вдвое дольше, но не реже раза в сутки.
const RETRY_FIRST: Duration = Duration::from_secs(10 * 60);
const RETRY_MAX: Duration = Duration::from_secs(24 * 3600);

/// Скачивает файл. Реализация следует перенаправлениям и сообщает об обрыве
/// соединения ошибкой.
pub trait Fetcher {
    fn fetch(&self, url: &str) -> Result<Response, String>;
}

/// Ответ сервера.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Тело после распаковки.
    pub body: Vec<u8>,
    /// Ожидаемый размер `body`, если известен. `Content-Length` сжатого ответа сюда
    /// не подходит.
    pub expected_len: Option<u64>,
}

/// Итог обновления.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// Списки, текст которых изменился: движок пора пересобрать.
    pub changed: Vec<String>,
    /// Списки, для которых осталась прежняя версия.
    pub failed: Vec<(String, ListError)>,
}

/// Откуда взялся движок.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineOrigin {
    /// Загружен готовым.
    Saved,
    /// Собран из текстов.
    Built,
}

#[derive(Debug)]
pub struct LoadedEngine {
    pub engine: FilterEngine,
    pub origin: EngineOrigin,
}

/// Время — секунды Unix.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ListState {
    /// Отпечаток принятого текста.
    hash: u64,
    /// Когда текст последний раз подтверждён сервером.
    fetched_at: u64,
    expires_secs: u64,
    /// Последняя попытка и число ошибок подряд.
    tried_at: u64,
    failures: u32,
    /// Отпечаток подозрительно короткого ответа, см. [`ListStore::accept`].
    suspect: Option<u64>,
}

/// Списки в папке профиля. Работать с ней должен один владелец, в фоновом потоке:
/// все операции читают и пишут файлы.
#[derive(Debug)]
pub struct ListStore {
    dir: PathBuf,
    sources: Vec<ListSource>,
    state: BTreeMap<String, ListState>,
}

impl ListStore {
    /// Открывает папку (создаёт, если её нет). Источники с непригодным `id` или
    /// повтором уже встреченного пропускаются.
    pub fn open(dir: &Path, sources: Vec<ListSource>) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let state = fs::read(dir.join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut unique: Vec<ListSource> = Vec::with_capacity(sources.len());
        for source in sources {
            if source.has_valid_id() && unique.iter().all(|s| s.id != source.id) {
                unique.push(source);
            }
        }
        Ok(Self {
            dir: dir.to_owned(),
            sources: unique,
            state,
        })
    }

    /// Движок по имеющимся спискам: готовый, если он собран из этих же текстов,
    /// иначе новый (и он сохраняется). `None`, если ни одного списка ещё нет.
    pub fn load_engine(&self) -> Result<Option<LoadedEngine>, EngineError> {
        let texts: Vec<(&str, String)> = self
            .sources
            .iter()
            .filter_map(|s| Some((s.id.as_str(), self.read_text(s)?)))
            .collect();
        if texts.is_empty() {
            return Ok(None);
        }
        let mut hash = Fnv::default();
        for (id, text) in &texts {
            hash.part(id.as_bytes());
            hash.part(text.as_bytes());
        }
        let fingerprint = hash.0.to_le_bytes();

        if let Some(engine) = self.read_saved(fingerprint) {
            return Ok(Some(LoadedEngine {
                engine,
                origin: EngineOrigin::Saved,
            }));
        }
        let engine = FilterEngine::build(texts.into_iter().map(|(_, text)| text))?;
        // Не сохранился — в следующий раз соберём снова.
        let _ = write_atomic(
            &self.engine_path(),
            &[ENGINE_MAGIC, &fingerprint, &engine.save()],
        );
        Ok(Some(LoadedEngine {
            engine,
            origin: EngineOrigin::Built,
        }))
    }

    /// Есть ли списки, которые пора обновить.
    pub fn needs_update(&self, now: SystemTime) -> bool {
        let now = unix(now);
        self.sources.iter().any(|s| self.is_due(s, now))
    }

    /// Скачивает списки, которым пора. Непригодный ответ не заменяет рабочий список.
    pub fn update(&mut self, fetcher: &dyn Fetcher, now: SystemTime) -> UpdateReport {
        let now = unix(now);
        let mut report = UpdateReport::default();
        let due: Vec<ListSource> = self
            .sources
            .iter()
            .filter(|s| self.is_due(s, now))
            .cloned()
            .collect();
        if due.is_empty() {
            return report;
        }
        for source in due {
            let result = fetcher
                .fetch(&source.url)
                .map_err(ListError::Transport)
                .and_then(|response| self.accept(&source, response, now));
            let state = self.state.entry(source.id.clone()).or_default();
            state.tried_at = now;
            match result {
                Ok(changed) => {
                    state.failures = 0;
                    if changed {
                        report.changed.push(source.id);
                    }
                }
                Err(e) => {
                    state.failures = state.failures.saturating_add(1);
                    report.failed.push((source.id, e));
                }
            }
        }
        // Не сохранилось — списки проверятся раньше срока.
        if let Ok(json) = serde_json::to_vec_pretty(&self.state) {
            let _ = write_atomic(&self.dir.join("state.json"), &[&json]);
        }
        report
    }

    fn is_due(&self, source: &ListSource, now: u64) -> bool {
        let Some(state) = self.state.get(&source.id) else {
            return true;
        };
        // Часы перевели назад: прежним отметкам верить нельзя.
        if state.tried_at > now {
            return true;
        }
        if state.failures > 0 {
            let factor = 1_u32 << (state.failures - 1).min(16);
            let wait = RETRY_FIRST.saturating_mul(factor).min(RETRY_MAX);
            return now - state.tried_at >= wait.as_secs();
        }
        now.saturating_sub(state.fetched_at) >= state.expires_secs
            || !self.text_path(source).is_file()
    }

    /// Проверяет ответ и сохраняет список. Возвращает, изменился ли текст.
    ///
    /// Ответ заметно короче прежнего (меньше 80 %) похож на обрезанный. Он
    /// принимается, только если следующая попытка принесла ровно то же самое:
    /// значит, список действительно сократили.
    fn accept(
        &mut self,
        source: &ListSource,
        response: Response,
        now: u64,
    ) -> Result<bool, ListError> {
        if response.status != 200 {
            return Err(ListError::Status(response.status));
        }
        let len = response.body.len();
        if response.expected_len.is_some_and(|e| e != len as u64) {
            return Err(ListError::Truncated);
        }
        let text = source.validate(response.body)?;
        let hash = fnv(text.as_bytes());

        let old = self.read_text(source);
        let state = self.state.entry(source.id.clone()).or_default();
        let shrunk = old.as_ref().is_some_and(|o| len < o.len() / 5 * 4);
        if shrunk && state.suspect != Some(hash) {
            state.suspect = Some(hash);
            return Err(ListError::Truncated);
        }

        let changed = old.as_deref() != Some(text.as_str());
        let path = self.dir.join(format!("{}.txt", source.id));
        if changed {
            write_atomic(&path, &[text.as_bytes()])
                .map_err(|e| ListError::Transport(e.to_string()))?;
        }
        *state = ListState {
            hash,
            fetched_at: now,
            expires_secs: expires(&text).as_secs(),
            ..ListState::default()
        };
        Ok(changed)
    }

    /// Текст списка с диска. Изменённый мимо нас проверяется заново.
    fn read_text(&self, source: &ListSource) -> Option<String> {
        let body = fs::read(self.text_path(source)).ok()?;
        let known = self
            .state
            .get(&source.id)
            .is_some_and(|s| s.hash == fnv(&body));
        if known {
            String::from_utf8(body).ok()
        } else {
            source.validate(body).ok()
        }
    }

    fn read_saved(&self, fingerprint: [u8; 8]) -> Option<FilterEngine> {
        let data = fs::read(self.engine_path()).ok()?;
        let (header, engine) = data.split_at_checked(ENGINE_HEADER)?;
        let (magic, saved_fingerprint) = header.split_at(ENGINE_MAGIC.len());
        if magic != ENGINE_MAGIC || saved_fingerprint != fingerprint {
            return None;
        }
        FilterEngine::from_saved(engine).ok()
    }

    fn text_path(&self, source: &ListSource) -> PathBuf {
        self.dir.join(format!("{}.txt", source.id))
    }

    fn engine_path(&self) -> PathBuf {
        self.dir.join("engine.dat")
    }
}

/// Записывает рядом и переименовывает: читатель видит старый файл или новый целиком.
fn write_atomic(path: &Path, parts: &[&[u8]]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    for part in parts {
        file.write_all(part)?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

fn unix(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn fnv(data: &[u8]) -> u64 {
    let mut h = Fnv::default();
    h.part(data);
    h.0
}

/// FNV-1a, 64 бита. Отпечатки лежат на диске, поэтому нужен алгоритм, который не
/// меняется с версией Rust. Ловит случайные изменения, не подделку.
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn part(&mut self, data: &[u8]) {
        for byte in data.iter().chain(&(data.len() as u64).to_le_bytes()) {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
