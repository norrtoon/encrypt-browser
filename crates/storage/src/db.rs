//! База профиля: открытие, миграции и поток, который один с ней работает.
//!
//! Интерфейс не ждёт диск: запись — это задача для потока, задачи копятся до [`BATCH`] и
//! ложатся одной транзакцией. Чтение идёт через тот же поток, поэтому всегда видит всё
//! записанное раньше.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};
use std::{fmt, fs, io};

use encrypt_core::session::SavedWindow;
use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior};

use crate::history::History;
use crate::session::{self, Sessions};
use crate::settings::{self, Settings, Values};

/// Имя файла базы в папке профиля.
pub const FILE_NAME: &str = "encrypt.db";

/// Миграции по порядку; номер последней применённой лежит в `PRAGMA user_version`.
const MIGRATIONS: &[&str] = &[include_str!("schema/001.sql")];

/// Сколько запись ждёт соседних, чтобы попасть на диск вместе с ними. Столько же теряется
/// при падении.
const BATCH: Duration = Duration::from_millis(300);

type Write = Box<dyn FnOnce(&Connection) -> rusqlite::Result<()> + Send>;
type Read = Box<dyn FnOnce(&Connection) + Send>;

enum Job {
    /// Запись, которая может подождать соседних.
    Write(Write),
    /// Запись, которую нельзя терять: сохраняется сразу.
    WriteNow(Write),
    /// Удаление: стирает следы и из журнала. Второму сообщает, сохранилось ли.
    Erase(Write, Box<dyn FnOnce(bool) + Send>),
    Read(Read),
}

/// Удалить не вышло: записи остались как были.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotErased;

/// База профиля. Копии ведут к одной и той же базе; последняя закрывает её.
#[derive(Clone)]
pub struct Storage(Arc<Worker>);

struct Worker {
    /// `None` — база закрыта.
    jobs: Mutex<Option<Sender<Job>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl fmt::Debug for Storage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Storage").finish_non_exhaustive()
    }
}

impl Storage {
    /// Открывает базу профиля. Ошибок не возвращает: браузер запускается в любом случае.
    /// Повреждённая база и база из более новой версии откладываются рядом
    /// ([`set_aside`]), а если диск недоступен, всё хранится в памяти. Без папки профиля —
    /// тоже в памяти.
    ///
    /// С профилем должен работать один процесс: за этим следит CEF.
    pub fn open(profile_dir: Option<&Path>) -> Self {
        let base = Base::open(profile_dir.map(|dir| dir.join(FILE_NAME)));
        let (jobs, queue) = channel();
        let thread = std::thread::Builder::new()
            .name("storage".to_owned())
            .spawn(move || run(base, &queue));
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(err) => {
                eprintln!("[encrypt] storage: cannot start, nothing will be saved: {err}");
                None
            }
        };
        Self(Arc::new(Worker {
            jobs: Mutex::new(Some(jobs)),
            thread: Mutex::new(thread),
        }))
    }

    pub fn settings(&self) -> Settings {
        Settings::new(self.clone())
    }

    pub fn history(&self) -> History {
        History::new(self.clone())
    }

    pub fn sessions(&self) -> Sessions {
        Sessions::new(self.clone())
    }

    /// Дописывает всё, что ждёт записи, и закрывает базу. Последующие записи пропадают.
    pub fn close(&self) {
        self.0.close();
    }

    pub(crate) fn write(
        &self,
        job: impl FnOnce(&Connection) -> rusqlite::Result<()> + Send + 'static,
    ) {
        self.send(Job::Write(Box::new(job)));
    }

    pub(crate) fn write_now(
        &self,
        job: impl FnOnce(&Connection) -> rusqlite::Result<()> + Send + 'static,
    ) {
        self.send(Job::WriteNow(Box::new(job)));
    }

    /// Удаляет и передаёт результат в `done` в потоке базы.
    pub(crate) fn erase<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
        done: impl FnOnce(Result<T, NotErased>) + Send + 'static,
    ) {
        let (result, erased) = channel();
        self.send(Job::Erase(
            Box::new(move |conn| {
                let _ = result.send(job(conn)?);
                Ok(())
            }),
            Box::new(move |saved| {
                let value = erased.try_recv().ok().filter(|_| saved);
                done(value.ok_or(NotErased));
            }),
        ));
    }

    /// Читает в потоке базы и там же отдаёт ответ в `reply`. При ошибке ответ пустой.
    pub(crate) fn read<T: Default + 'static>(
        &self,
        query: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
        reply: impl FnOnce(T) + Send + 'static,
    ) {
        self.send(Job::Read(Box::new(move |conn| {
            reply(query(conn).unwrap_or_else(|err| {
                eprintln!("[encrypt] storage: cannot read: {err}");
                T::default()
            }));
        })));
    }

    /// То же, но ждёт ответа. Только для запуска: диск может ответить не сразу.
    pub(crate) fn read_blocking<T: Default + Send + 'static>(
        &self,
        query: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> T {
        let (reply, answer) = channel();
        self.read(query, move |value| {
            let _ = reply.send(value);
        });
        // Поток не запустился или база закрыта: отправитель уничтожен, ждать нечего.
        answer.recv().unwrap_or_default()
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &*lock(&self.0.jobs) {
            let _ = jobs.send(job);
        }
    }
}

impl Worker {
    fn close(&self) {
        // Без отправителя поток дочитывает очередь, сохраняет её и завершается.
        drop(lock(&self.jobs).take());
        let thread = lock(&self.thread).take();
        // Последняя копия могла исчезнуть внутри самого потока: себя он ждать не может.
        if let Some(thread) =
            thread.filter(|thread| thread.thread().id() != std::thread::current().id())
        {
            let _ = thread.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Поток базы. Пока записей нет, просто спит.
fn run(mut base: Base, queue: &Receiver<Job>) {
    let mut batch: Vec<Write> = Vec::new();
    let mut deadline: Option<Instant> = None;
    loop {
        let job = match deadline {
            None => queue.recv().ok(),
            Some(at) => match queue.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(job) => Some(job),
                Err(RecvTimeoutError::Timeout) => {
                    deadline = None;
                    base.save(&mut batch);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => None,
            },
        };
        if let Some(Job::Write(write)) = job {
            batch.push(write);
            deadline.get_or_insert_with(|| Instant::now() + BATCH);
            continue;
        }
        deadline = None;
        match job {
            Some(Job::WriteNow(write)) => {
                batch.push(write);
                base.save(&mut batch);
            }
            Some(Job::Erase(write, done)) => {
                batch.push(write);
                let saved = base.save(&mut batch);
                base.empty_journal();
                done(saved);
            }
            Some(Job::Read(read)) => {
                base.save(&mut batch);
                read(&base.conn);
            }
            Some(Job::Write(_)) => {}
            None => {
                base.save(&mut batch);
                return;
            }
        }
    }
}

/// Открытая база и её файл; без файла она в памяти.
struct Base {
    conn: Connection,
    path: Option<PathBuf>,
}

impl Base {
    fn open(path: Option<PathBuf>) -> Self {
        if let Some(path) = path {
            match open_file(&path) {
                Ok(conn) => {
                    let path = Some(path);
                    return Self { conn, path };
                }
                Err(err) => {
                    eprintln!("[encrypt] storage: cannot open, nothing will be saved: {err}");
                }
            }
        }
        let conn = Connection::open_in_memory()
            .map_err(OpenError::from)
            .and_then(|mut conn| prepare(&mut conn, None).map(|()| conn))
            .expect("in-memory database opens");
        Self { conn, path: None }
    }

    /// Сохраняет записи одной транзакцией. Ошибка одной не мешает остальным. `false` — не
    /// сохранилось ничего.
    fn save(&mut self, batch: &mut Vec<Write>) -> bool {
        if batch.is_empty() {
            return true;
        }
        let Err(err) = save(&mut self.conn, std::mem::take(batch)) else {
            return true;
        };
        eprintln!("[encrypt] storage: cannot save: {err}");
        if is_damaged(&err) && self.path.is_some() {
            // Испортилась на ходу: `open` отложит её и начнёт новую.
            let path = self.path.take();
            if let Ok(memory) = Connection::open_in_memory() {
                drop(std::mem::replace(&mut self.conn, memory));
            }
            if let Some(path) = &path {
                replace(path, "corrupt");
            }
            *self = Self::open(path);
        }
        false
    }

    /// Переносит журнал в базу и обнуляет его: иначе в нём осталось бы удалённое.
    fn empty_journal(&self) {
        let result = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
        if let Err(err) = result {
            eprintln!("[encrypt] storage: cannot empty the journal: {err}");
        }
    }
}

fn save(conn: &mut Connection, batch: Vec<Write>) -> rusqlite::Result<()> {
    let mut transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for write in batch {
        let point = transaction.savepoint()?;
        match write(&point) {
            Ok(()) => point.commit()?,
            Err(err) if is_damaged(&err) => return Err(err),
            // `point` откатывается сам.
            Err(err) => eprintln!("[encrypt] storage: cannot save: {err}"),
        }
    }
    transaction.commit()
}

#[derive(Debug)]
enum OpenError {
    /// База из более новой версии браузера.
    Newer,
    Sqlite(rusqlite::Error),
    Io(io::Error),
}

impl From<rusqlite::Error> for OpenError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err)
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Newer => f.write_str("made by a newer version"),
            Self::Sqlite(err) => err.fmt(f),
            Self::Io(err) => err.fmt(f),
        }
    }
}

/// Файл не читается как база этой версии. Остальное (нет места, прав, база занята) — беда
/// диска, а не файла: откладывать его незачем.
fn is_damaged(err: &rusqlite::Error) -> bool {
    !matches!(
        err.sqlite_error_code(),
        Some(
            ErrorCode::CannotOpen
                | ErrorCode::DatabaseBusy
                | ErrorCode::DatabaseLocked
                | ErrorCode::DiskFull
                | ErrorCode::ReadOnly
                | ErrorCode::SystemIoFailure
                | ErrorCode::PermissionDenied
                | ErrorCode::OutOfMemory
                | ErrorCode::ConstraintViolation
        )
    ) && matches!(
        err,
        rusqlite::Error::SqliteFailure(..) | rusqlite::Error::SqlInputError { .. }
    )
}

/// Открывает файл; негодный откладывает и начинает новый с тем, что удалось спасти.
fn open_file(path: &Path) -> Result<Connection, OpenError> {
    match try_open(path) {
        Err(OpenError::Newer) => replace(path, "newer"),
        Err(OpenError::Sqlite(err)) if is_damaged(&err) => {
            // Дальше первой строки — весь текст миграции.
            let err = err.to_string();
            let reason = err.lines().next().unwrap_or_default();
            eprintln!("[encrypt] storage: database is damaged: {reason}");
            replace(path, "corrupt")
        }
        result => return result,
    };
    try_open(path)
}

fn try_open(path: &Path) -> Result<Connection, OpenError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(OpenError::Io)?;
    }
    // Права журналов SQLite берёт у файла базы.
    encrypt_platform::make_private_file(path).map_err(OpenError::Io)?;
    let mut conn = Connection::open(path)?;
    prepare(&mut conn, path.parent())?;
    // Таблицы, без которых не запуститься: их порчу лучше узнать сейчас.
    settings::read(&conn)?;
    session::read(&conn)?;
    Ok(conn)
}

/// Настраивает соединение и доводит схему до нынешней версии.
fn prepare(conn: &mut Connection, profile_dir: Option<&Path>) -> Result<(), OpenError> {
    // Версию узнаём раньше всего: базу из новой версии менять нельзя.
    let version: usize = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > MIGRATIONS.len() {
        return Err(OpenError::Newer);
    }
    // WAL + NORMAL: при сбое питания могут пропасть последние записи, но база цела.
    // Порядок записи на macOS гарантирует только F_FULLFSYNC, отсюда checkpoint_fullfsync.
    // secure_delete затирает удалённое нулями.
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA checkpoint_fullfsync = ON;
         PRAGMA secure_delete = ON;
         PRAGMA foreign_keys = ON;
         PRAGMA trusted_schema = OFF;
         PRAGMA cell_size_check = ON;",
    )?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(sql)?;
        if index == 0
            && let Some(dir) = profile_dir
        {
            // До базы настройки лежали в файле. Он остаётся на месте, но больше не читается.
            settings::insert_all(&transaction, &settings::read_file(dir))?;
        }
        transaction.pragma_update(None, "user_version", index + 1)?;
        transaction.commit()?;
    }
    Ok(())
}

/// Откладывает файл базы и начинает новый. Настройки и открытые вкладки переносит, если
/// они читаются; остальное остаётся в отложенном файле.
fn replace(path: &Path, reason: &str) {
    let (settings, windows) = rescue(path);
    if let Err(err) = set_aside(path, reason) {
        eprintln!("[encrypt] storage: cannot set the old database aside: {err}");
        return;
    }
    let result = try_open(path).and_then(|mut conn| {
        let transaction: Transaction<'_> = conn.transaction()?;
        settings::insert_all(&transaction, &settings)?;
        session::write(&transaction, &windows)?;
        Ok(transaction.commit()?)
    });
    if let Err(err) = result {
        eprintln!("[encrypt] storage: cannot keep the old settings: {err}");
    }
}

fn rescue(path: &Path) -> (Values, Vec<SavedWindow>) {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
    let Ok(conn) = Connection::open_with_flags(path, flags) else {
        return Default::default();
    };
    (
        settings::read(&conn).unwrap_or_default(),
        session::read(&conn).unwrap_or_default(),
    )
}

/// Переименовывает базу вместе с журналом: `encrypt.db.corrupt-<время>`.
fn set_aside(path: &Path, reason: &str) -> io::Result<()> {
    let with_suffix = |path: &Path, suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let aside = with_suffix(path, &format!(".{reason}-{}", now.as_millis()));
    eprintln!(
        "[encrypt] storage: {reason} database is kept as {}",
        aside.file_name().unwrap_or_default().display()
    );
    // Журнал первым: база, оставшаяся без него, потеряла бы свежие записи.
    for suffix in ["-wal", "-shm", ""] {
        match fs::rename(with_suffix(path, suffix), with_suffix(&aside, suffix)) {
            Err(err) if suffix.is_empty() || err.kind() != io::ErrorKind::NotFound => {
                return Err(err);
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use encrypt_core::session::SavedTab;

    use super::*;
    use crate::test_profile::Profile;

    fn window(url: &str) -> SavedWindow {
        SavedWindow {
            tabs: vec![SavedTab {
                url: url.to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// Профиль с одной настройкой и одним окном; база закрыта.
    fn filled(name: &str) -> Profile {
        let profile = Profile::new(name);
        let storage = profile.open();
        storage.settings().set("a", &1).expect("saved");
        storage.sessions().save(vec![window("https://a.example/")]);
        storage.close();
        profile
    }

    fn version(profile: &Profile) -> usize {
        let conn = Connection::open(profile.db()).expect("open");
        conn.pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("version")
    }

    #[test]
    fn new_base_gets_the_latest_schema_and_opens_again() {
        let profile = filled("schema");
        assert_eq!(version(&profile), MIGRATIONS.len());
        let storage = profile.open();
        assert_eq!(storage.settings().get("a"), Some(1));
        assert_eq!(storage.sessions().load().len(), 1);
        assert_eq!(profile.others(), [""; 0]);
    }

    #[test]
    fn failed_migration_leaves_no_half_made_schema() {
        let profile = Profile::new("half");
        // Таблица из первой миграции уже есть: миграция споткнётся посередине.
        let conn = Connection::open(profile.db()).expect("open");
        conn.execute_batch("CREATE TABLE visits (x)").expect("sql");
        drop(conn);
        profile.open().settings().set("a", &1).expect("saved");
        assert_eq!(version(&profile), MIGRATIONS.len());
        assert_eq!(profile.open().settings().get("a"), Some(1));
        let others = profile.others();
        assert_eq!(others.len(), 1);
        let conn = Connection::open(profile.join(&others[0])).expect("open");
        let tables: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))
            .expect("count");
        assert_eq!(tables, 1, "migration was not rolled back");
    }

    #[test]
    fn newer_base_is_kept_aside_with_settings_carried_over() {
        let profile = filled("newer");
        let conn = Connection::open(profile.db()).expect("open");
        conn.execute_batch("PRAGMA user_version = 99; CREATE TABLE future (x)")
            .expect("sql");
        drop(conn);
        let storage = profile.open();
        assert_eq!(storage.settings().get("a"), Some(1));
        assert_eq!(storage.sessions().load(), [window("https://a.example/")]);
        storage.close();
        assert_eq!(version(&profile), MIGRATIONS.len());
        let others = profile.others();
        assert!(others[0].starts_with("encrypt.db.newer-"), "{others:?}");
        let conn = Connection::open(profile.join(&others[0])).expect("open");
        conn.execute("INSERT INTO future VALUES (1)", [])
            .expect("the newer database is intact");
    }

    #[test]
    fn damaged_file_is_kept_aside() {
        for (name, size) in [("garbage", 0), ("cut", 6000), ("header", 100)] {
            let profile = filled(name);
            let mut bytes = fs::read(profile.db()).expect("read");
            if size == 0 {
                bytes = b"this is not a database at all, not even close".repeat(10);
            } else {
                bytes.truncate(size);
            }
            fs::write(profile.db(), &bytes).expect("write");
            let storage = profile.open();
            storage.settings().set("b", &2).expect("saved");
            storage.close();
            assert_eq!(profile.open().settings().get("b"), Some(2), "{name}");
            let others = profile.others();
            assert_eq!(others.len(), 1, "{name}: {others:?}");
            assert!(others[0].starts_with("encrypt.db.corrupt-"), "{others:?}");
            assert_eq!(fs::read(profile.join(&others[0])).expect("kept"), bytes);
        }
    }

    #[test]
    fn damage_found_while_running_starts_a_new_base() {
        let profile = filled("running");
        let storage = profile.open();
        storage.write_now(|_| {
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                None,
            ))
        });
        storage.settings().set("b", &2).expect("saved");
        storage.close();
        let settings = profile.open().settings();
        assert_eq!((settings.get("a"), settings.get("b")), (Some(1), Some(2)));
        assert_eq!(profile.others().len(), 1);
    }

    #[test]
    fn failed_write_does_not_spoil_its_neighbours() {
        let storage = Storage::open(None);
        let count = "SELECT count(*) FROM settings";
        storage.write(|conn| conn.execute_batch("INSERT INTO settings VALUES ('a', '1')"));
        storage.write(|conn| {
            conn.execute_batch(
                "INSERT INTO settings VALUES ('b', '1'); INSERT INTO settings VALUES ('a', '2')",
            )
        });
        storage.write(|conn| conn.execute_batch("INSERT INTO settings VALUES ('c', '1')"));
        let rows: i64 = storage.read_blocking(|conn| conn.query_row(count, [], |row| row.get(0)));
        assert_eq!(rows, 2);
    }

    /// Обрыв записи: база копируется посреди работы, хвост журнала теряется.
    #[test]
    fn interrupted_write_leaves_a_whole_base() {
        let profile = filled("interrupted");
        let storage = profile.open();
        for i in 0..50 {
            storage.settings().set("n", &i).expect("saved");
        }
        // Чтение дожидается записи.
        storage.sessions().load();
        let wal = profile.join("encrypt.db-wal");
        let (base, journal) = (fs::read(profile.db()), fs::read(&wal));
        let (base, journal) = (base.expect("base"), journal.expect("journal"));
        assert!(journal.len() > 10_000);
        let mut last = -1;
        for cut in [0, 31, 4000, 9000, journal.len() - 1, journal.len()] {
            let copy = Profile::new("interrupted-copy");
            fs::write(copy.db(), &base).expect("write");
            fs::write(copy.join("encrypt.db-wal"), &journal[..cut]).expect("write");
            let storage = copy.open();
            assert_eq!(storage.settings().get("a"), Some(1), "cut at {cut}");
            let n = storage.settings().get("n").unwrap_or(-1);
            assert!(n >= last, "cut at {cut}");
            last = n;
            let check: String = storage.read_blocking(|conn| {
                conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))
            });
            assert_eq!(check, "ok");
            assert_eq!(copy.others(), [""; 0]);
        }
        assert_eq!(last, 49);
    }

    #[test]
    fn unwritable_place_keeps_data_in_memory() {
        let profile = Profile::new("unwritable");
        // Вместо файла базы — папка.
        fs::create_dir(profile.db()).expect("create");
        let storage = profile.open();
        let mut settings = storage.settings();
        settings.set("a", &1).expect("kept in memory");
        assert_eq!(storage.settings().get("a"), Some(1));
        assert!(profile.db().is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn files_are_closed_to_others() {
        use std::os::unix::fs::PermissionsExt;
        let profile = filled("mode");
        let open = fs::Permissions::from_mode(0o644);
        fs::set_permissions(profile.db(), open).expect("changed");
        let storage = profile.open();
        storage.settings().set("a", &2).expect("saved");
        storage.sessions().load();
        for entry in fs::read_dir(&*profile).expect("read") {
            let entry = entry.expect("entry");
            let mode = entry.metadata().expect("metadata").permissions().mode();
            assert_eq!(mode & 0o077, 0, "{:?}", entry.file_name());
        }
    }

    #[test]
    fn closed_storage_ignores_calls() {
        let storage = Storage::open(None);
        storage.close();
        storage.close();
        storage.sessions().save(Vec::new());
        assert_eq!(storage.sessions().load(), []);
    }
}
