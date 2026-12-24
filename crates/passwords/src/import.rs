//! Импорт паролей из CSV браузеров и менеджеров паролей.
//!
//! Файл с паролями открытый: его прочитает любая программа. После импорта предложи
//! пользователю удалить файл, но сначала покажи [`ImportReport::extras`]: заметки и
//! одноразовые коды сюда не переносятся и вместе с файлом пропадут. Сам модуль файлы не
//! читает и не удаляет.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::csv::{Field, Row, Rows};
use crate::{Confirm, Entry, Secret, Site, Store, StoreError, Vault, VaultError};

/// Предел файла. Тысяча паролей занимает около 100 КБ.
pub const MAX_FILE: usize = 20 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
/// Длиннее пароли и логины не бывают, это испорченная строка.
const MAX_FIELD: usize = 10_000;

/// Откуда файл. Определяется по заголовку.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvSource {
    /// Chrome, Edge и Brave: заголовок у них общий.
    Chromium,
    Firefox,
    Safari,
    OnePassword,
    Bitwarden,
    /// Незнакомый файл, но столбцы адреса, логина и пароля в нём есть.
    Other,
}

/// Почему строка пропущена.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkipReason {
    NoPassword,
    /// Адреса нет, или это не сайт: приложение, расширение.
    NotASite,
    /// Такой же пароль уже сохранён или встретился в файле раньше.
    Duplicate,
    /// Для этого сайта и логина уже есть другой пароль. Он не тронут.
    Conflict,
    /// Кавычки не сошлись, не то число столбцов или слишком длинное поле.
    BadRow,
    /// Заметка или карта, а не логин.
    NotALogin,
}

/// Пропущенная строка.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    /// Номер строки файла, с единицы.
    pub line: usize,
    pub reason: SkipReason,
}

/// Итог импорта. Сайтов, логинов и паролей не содержит.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub source: CsvSource,
    /// Добавлено паролей. В Bitwarden у одной строки бывает несколько сайтов.
    pub added: usize,
    pub skipped: Vec<Skipped>,
    /// Строк с заметками, одноразовыми кодами или своими полями: они не перенесены.
    pub extras: usize,
    /// Хранилище отказало посреди работы: остальные строки не обработаны.
    pub stopped: Option<StoreError>,
}

/// Почему файл не подошёл. Ничего не добавлено.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImportError {
    TooLarge,
    /// Не текст в UTF-8.
    NotText,
    /// В заголовке нет столбцов адреса, логина и пароля.
    UnknownFormat,
    Store(StoreError),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("the file is too large"),
            Self::NotText => f.write_str("the file is not UTF-8 text"),
            Self::UnknownFormat => f.write_str("the file has no address and password columns"),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {}

/// Номера нужных столбцов.
struct Columns {
    source: CsvSource,
    count: usize,
    url: usize,
    username: usize,
    password: usize,
    kind: Option<usize>,
    extras: Vec<usize>,
}

impl Columns {
    fn detect(header: &[Field]) -> Option<Self> {
        let names: Vec<String> = (header.iter())
            .map(|name| name.trim().to_lowercase())
            .collect();
        let find = |wanted: &[&str]| {
            names
                .iter()
                .position(|name| wanted.contains(&name.as_str()))
        };
        let has = |name: &str| names.iter().any(|other| other == name);
        let source = if has("login_uri") && has("login_password") {
            CsvSource::Bitwarden
        } else if has("httprealm") && has("formactionorigin") {
            CsvSource::Firefox
        } else if has("title") && (has("favorite") || has("favorite status")) {
            CsvSource::OnePassword
        } else if has("title") && has("otpauth") {
            CsvSource::Safari
        } else if names.starts_with(&["name", "url", "username", "password"].map(str::to_owned)) {
            CsvSource::Chromium
        } else {
            CsvSource::Other
        };
        let extras = [
            "note",
            "notes",
            "extra",
            "fields",
            "otpauth",
            "one-time password",
            "totp",
            "login_totp",
        ];
        Some(Self {
            source,
            count: names.len(),
            url: find(&["url", "login_uri", "website"])?,
            username: find(&["username", "login_username"])?,
            password: find(&["password", "login_password"])?,
            kind: find(&["type"]).filter(|_| source == CsvSource::Bitwarden),
            extras: (0..names.len())
                .filter(|&index| extras.contains(&names[index].as_str()))
                .collect(),
        })
    }

    /// Сайты, логин и пароль строки.
    fn login(&self, row: &mut [Field]) -> Result<(Vec<Site>, String, Secret), SkipReason> {
        if let Some(kind) = self.kind
            && !matches!(row[kind].as_str(), "" | "login")
        {
            return Err(SkipReason::NotALogin);
        }
        if row[self.username].len() > MAX_FIELD || row[self.password].len() > MAX_FIELD {
            return Err(SkipReason::BadRow);
        }
        if row[self.password].is_empty() {
            return Err(SkipReason::NoPassword);
        }
        let mut sites = Vec::new();
        if self.source == CsvSource::Bitwarden {
            // В ячейке адресов — своя строка CSV.
            let cell = Rows::new(&row[self.url]).next().and_then(|row| row.fields);
            for site in cell.iter().flatten().filter_map(|address| site(address)) {
                if !sites.contains(&site) {
                    sites.push(site);
                }
            }
        } else {
            sites.extend(site(&row[self.url]));
        }
        if sites.is_empty() {
            return Err(SkipReason::NotASite);
        }
        let password = Secret::new(std::mem::take(&mut *row[self.password]));
        Ok((sites, row[self.username].to_string(), password))
    }
}

/// Менеджеры паролей хранят адрес так, как его ввели, иногда без схемы.
fn site(address: &str) -> Option<Site> {
    let address = address.trim();
    if address.is_empty() || address.contains("://") {
        Site::parse(address)
    } else {
        Site::parse(&format!("https://{address}"))
    }
}

impl<S: Store, C: Confirm> Vault<S, C> {
    /// Добавляет пароли из CSV. Сохранённые пароли не заменяет.
    ///
    /// `file` — содержимое файла; держи его в `Zeroizing`, чтобы стереть из памяти.
    ///
    /// # Errors
    /// Файл не подошёл, или хранилище недоступно с самого начала.
    pub fn import_csv(&self, file: &[u8]) -> Result<ImportReport, ImportError> {
        if file.len() > MAX_FILE {
            return Err(ImportError::TooLarge);
        }
        let text = std::str::from_utf8(file).map_err(|_| ImportError::NotText)?;
        let mut rows = Rows::new(text.strip_prefix('\u{feff}').unwrap_or(text));
        let header = rows.next().and_then(|row| row.fields);
        let columns = header
            .and_then(|header| Columns::detect(&header))
            .ok_or(ImportError::UnknownFormat)?;
        if Rows::new(text).nth(MAX_ROWS + 1).is_some() {
            return Err(ImportError::TooLarge);
        }
        let saved: HashSet<Entry> = match self.entries() {
            Ok(entries) => entries.into_iter().collect(),
            Err(VaultError::Store(error)) => return Err(ImportError::Store(error)),
            Err(_) => return Err(ImportError::Store(StoreError::Unsupported)),
        };
        let mut report = ImportReport {
            source: columns.source,
            added: 0,
            skipped: Vec::new(),
            extras: 0,
            stopped: None,
        };
        let mut seen = HashMap::new();
        for Row { line, fields } in rows {
            let skip = |reason| Skipped { line, reason };
            let mut fields = match fields {
                Some(fields) if fields.len() == columns.count => fields,
                // Пустая строка, обычно в конце файла.
                Some(fields) if fields.len() == 1 && fields[0].trim().is_empty() => continue,
                _ => {
                    report.skipped.push(skip(SkipReason::BadRow));
                    continue;
                }
            };
            if (columns.extras.iter()).any(|&index| !fields[index].trim().is_empty()) {
                report.extras += 1;
            }
            let (sites, username, password) = match columns.login(&mut fields) {
                Ok(login) => login,
                Err(reason) => {
                    report.skipped.push(skip(reason));
                    continue;
                }
            };
            for site in sites {
                let entry = Entry::new(site, username.clone());
                let same = match seen.get(&entry) {
                    Some(earlier) => Some(*earlier == password),
                    None if saved.contains(&entry) => match self.store.same(&entry, &password) {
                        Ok(same) => Some(same),
                        Err(error) => {
                            report.stopped = Some(error);
                            return Ok(report);
                        }
                    },
                    None => None,
                };
                match same {
                    Some(true) => report.skipped.push(skip(SkipReason::Duplicate)),
                    Some(false) => report.skipped.push(skip(SkipReason::Conflict)),
                    None => {
                        if let Err(error) = self.store.put(&entry, &password) {
                            report.stopped = Some(error);
                            return Ok(report);
                        }
                        report.added += 1;
                        seen.insert(entry, password.clone());
                    }
                }
            }
        }
        Ok(report)
    }
}
