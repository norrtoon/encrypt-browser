//! Подсказки адресной строки из переданных кандидатов.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::time::SystemTime;

use memchr::memmem::Finder;
use url::quirks::domain_to_unicode;

/// Откуда взят кандидат.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    // Порядок важен: при дублях URL побеждает более поздний вариант.
    History,
    Bookmark,
    OpenTab,
}

/// Кандидат в подсказки.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub url: &'a str,
    /// Заголовок; пустая строка, если его нет.
    pub title: &'a str,
    pub source: Source,
    /// Число визитов; 0, если неизвестно.
    pub visits: u32,
    pub last_visit: Option<SystemTime>,
}

/// Подсказка. При дублях URL объединяет несколько кандидатов.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suggestion<'a> {
    /// Номер кандидата-представителя во входном списке (например, чтобы найти вкладку).
    pub index: usize,
    pub url: &'a str,
    /// Заголовок копии, которая лучше подошла под запрос.
    pub title: &'a str,
    pub source: Source,
}

// Насколько хорошо слово запроса совпало; оценка текста — среднее по словам.
const ADDRESS_START: f64 = 100.0;
const HOST_WORD: f64 = 80.0;
const TITLE_WORD: f64 = 70.0;
const PATH_WORD: f64 = 50.0;
const HOST_MIDDLE: f64 = 40.0;
const TITLE_MIDDLE: f64 = 30.0;
const PATH_MIDDLE: f64 = 20.0;
/// Главная страница сайта, чей адрес набирают, важнее его внутренних страниц.
const SITE_ROOT: f64 = 10.0;

/// Предел вклада частоты и давности: частая страница обгоняет соседний уровень
/// совпадения, но не любое совпадение.
const FRECENCY_MAX: f64 = 50.0;
/// После стольких визитов частота больше не растёт.
const VISITS_CAP: f64 = 100.0;
const HALF_LIFE_DAYS: f64 = 30.0;
/// Доля частоты, которая остаётся у давних страниц.
const OLD_PAGE_SHARE: f64 = 0.2;

/// Слова короче ищутся только с начала слова: иначе подходит почти всё.
const MIN_MIDDLE_CHARS: usize = 3;
/// Сколько символов заголовка и адреса просматривать.
const MAX_TEXT_CHARS: usize = 1024;

/// Отбирает и упорядочивает подсказки по тексту `query`, не больше `limit`.
///
/// Каждое слово запроса должно найтись в адресе или заголовке. Регистр и «ё»/«е»
/// не важны. Порядок: качество совпадения, частота и давность визитов, источник.
/// Предлагаются только `http(s)`-адреса; `now` передаёт вызывающий код.
/// Пустой запрос подсказок не даёт.
pub fn suggest<'a>(
    query: &str,
    candidates: &[Candidate<'a>],
    now: SystemTime,
    limit: usize,
) -> Vec<Suggestion<'a>> {
    let query = Query::new(query);
    if query.words.is_empty() || limit == 0 {
        return Vec::new();
    }

    // Сначала объединяем дубли: визиты нужны и от копий, не подошедших по тексту.
    let mut groups: Vec<Group<'a>> = Vec::with_capacity(candidates.len());
    let mut by_key: HashMap<&'a str, usize> = HashMap::with_capacity(candidates.len());
    let mut buffers = Buffers::default();
    for (index, candidate) in candidates.iter().enumerate() {
        let Some(address) = Address::parse(candidate.url) else {
            continue;
        };
        let text = query.score(&address, candidate.title, &mut buffers);
        let group = Group::new(index, candidate, &address, text);
        match by_key.entry(address.key) {
            Entry::Occupied(entry) => groups[*entry.get()].merge(group),
            Entry::Vacant(entry) => {
                entry.insert(groups.len());
                groups.push(group);
            }
        }
    }

    let mut found: Vec<(f64, Group<'a>)> = groups
        .into_iter()
        .filter_map(|group| Some((group.score(now)?, group)))
        .collect();
    found.sort_by(|(score_a, a), (score_b, b)| {
        score_b
            .total_cmp(score_a)
            .then_with(|| a.url.len().cmp(&b.url.len()))
            .then_with(|| a.url.cmp(b.url))
    });
    found
        .into_iter()
        .take(limit)
        .map(|(_, group)| Suggestion {
            index: group.index,
            url: group.url,
            title: group.title,
            source: group.source,
        })
        .collect()
}

/// Кандидаты с одним и тем же адресом.
struct Group<'a> {
    index: usize,
    url: &'a str,
    source: Source,
    is_https: bool,
    title: &'a str,
    /// Оценка текста у копии, от которой взят заголовок.
    title_text: Option<f64>,
    /// Лучшая оценка текста; `None` — ни одна копия не подошла.
    text: Option<f64>,
    visits: u32,
    last_visit: Option<SystemTime>,
}

impl<'a> Group<'a> {
    fn new(
        index: usize,
        candidate: &Candidate<'a>,
        address: &Address<'a>,
        text: Option<f64>,
    ) -> Self {
        Self {
            index,
            url: candidate.url,
            source: candidate.source,
            is_https: address.is_https,
            title: candidate.title,
            title_text: text,
            text,
            visits: candidate.visits,
            last_visit: candidate.last_visit,
        }
    }

    fn merge(&mut self, other: Self) {
        let is_better = (
            other.source,
            other.is_https,
            other.visits,
            Reverse(other.url),
        ) > (self.source, self.is_https, self.visits, Reverse(self.url));
        let better_title = match (self.title.is_empty(), other.title.is_empty()) {
            (_, true) => false,
            (true, false) => true,
            (false, false) if other.title_text == self.title_text => is_better,
            // `None` меньше любого числа.
            (false, false) => other.title_text > self.title_text,
        };
        if better_title {
            self.title = other.title;
            self.title_text = other.title_text;
        }
        if is_better {
            self.index = other.index;
            self.url = other.url;
            self.source = other.source;
            self.is_https = other.is_https;
        }
        if other.text > self.text {
            self.text = other.text;
        }
        // Максимум, а не сумма: копии могут нести один и тот же счётчик.
        self.visits = self.visits.max(other.visits);
        self.last_visit = self.last_visit.max(other.last_visit);
    }

    fn score(&self, now: SystemTime) -> Option<f64> {
        let source = match self.source {
            Source::OpenTab => 10.0,
            Source::Bookmark => 5.0,
            Source::History => 0.0,
        };
        Some(self.text? + frecency(self.visits, self.last_visit, now) + source)
    }
}

/// Частота с затуханием по давности: от 0 до [`FRECENCY_MAX`].
fn frecency(visits: u32, last_visit: Option<SystemTime>, now: SystemTime) -> f64 {
    let frequency = (f64::from(visits).ln_1p() / VISITS_CAP.ln_1p()).min(1.0);
    let freshness = last_visit.map_or(0.0, |time| {
        // Время из будущего (сбитые часы) считаем «только что».
        let age = now.duration_since(time).unwrap_or_default();
        let days = age.as_secs_f64() / 86_400.0;
        0.5_f64.powf(days / HALF_LIFE_DAYS)
    });
    FRECENCY_MAX * frequency * (OLD_PAGE_SHARE + (1.0 - OLD_PAGE_SHARE) * freshness)
}

/// Части веб-адреса, нужные для сравнения.
struct Address<'a> {
    /// Адрес без схемы, `www.` и слэша на конце — ключ для поиска дублей.
    key: &'a str,
    /// Хост с портом, без логина и `www.`.
    host: &'a str,
    /// Путь, параметры и якорь.
    path: &'a str,
    is_https: bool,
}

impl<'a> Address<'a> {
    /// `None`, если это не `http(s)`: такие адреса не предлагаем никогда.
    fn parse(url: &'a str) -> Option<Self> {
        let (rest, is_https) = match strip_prefix_ignore_case(url, "https://") {
            Some(rest) => (rest, true),
            None => (strip_prefix_ignore_case(url, "http://")?, false),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        if host.is_empty() {
            return None;
        }
        let key = strip_www(rest);
        let key = if path.contains(['?', '#']) {
            key
        } else {
            key.strip_suffix('/').unwrap_or(key)
        };
        Some(Self {
            key,
            host: strip_www(host),
            path,
            is_https,
        })
    }
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = text.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

fn strip_www(text: &str) -> &str {
    strip_prefix_ignore_case(text, "www.").unwrap_or(text)
}

/// Приведённые тексты кандидата. Общие на весь проход, чтобы не выделять память.
#[derive(Default)]
struct Buffers {
    address: String,
    title: String,
}

/// Запрос, разбитый на слова и приведённый к одному виду.
struct Query {
    words: Vec<Word>,
    /// Ищут по записи `xn--…`: домены сравниваем без перевода в Юникод.
    is_punycode: bool,
}

struct Word {
    text: Finder<'static>,
    /// То же без схемы и `www.` — для сравнения с адресом.
    address: Finder<'static>,
    /// Слово достаточно длинное, чтобы искать его в середине других слов.
    allow_middle: bool,
}

impl Query {
    fn new(query: &str) -> Self {
        let mut is_punycode = false;
        let words: Vec<_> = query
            .split_whitespace()
            .map(|word| {
                let mut text = String::new();
                fold_into(&mut text, word);
                is_punycode |= text.contains("xn--");
                let stripped = text
                    .strip_prefix("https://")
                    .or_else(|| text.strip_prefix("http://"))
                    .unwrap_or(&text);
                let stripped = strip_www(stripped);
                let address = if stripped.is_empty() { &text } else { stripped };
                let allow_middle = text.chars().nth(MIN_MIDDLE_CHARS - 1).is_some();
                Word {
                    text: Finder::new(&text).into_owned(),
                    address: Finder::new(address).into_owned(),
                    allow_middle,
                }
            })
            .collect();
        Self { words, is_punycode }
    }

    /// Оценка совпадения или `None`, если какое-то слово не нашлось.
    fn score(&self, address: &Address<'_>, title: &str, buffers: &mut Buffers) -> Option<f64> {
        buffers.address.clear();
        if !self.is_punycode && address.host.contains("xn--") {
            let (domain, port) = match address.host.split_once(':') {
                Some((domain, _)) => address.host.split_at(domain.len()),
                None => (address.host, ""),
            };
            fold_into(&mut buffers.address, &domain_to_unicode(domain));
            fold_into(&mut buffers.address, port);
        } else {
            fold_into(&mut buffers.address, address.host);
        }
        let host_len = buffers.address.len();
        fold_into(&mut buffers.address, &percent_decode(address.path));
        buffers.title.clear();
        fold_into(&mut buffers.title, title);

        let mut sum = 0.0;
        let mut typed_address = false;
        for word in &self.words {
            let score = word.score(&buffers.address, host_len, &buffers.title)?;
            typed_address |= score == ADDRESS_START;
            sum += score;
        }
        let is_root = matches!(address.path, "" | "/");
        let bonus = if typed_address && is_root {
            SITE_ROOT
        } else {
            0.0
        };
        #[allow(clippy::cast_precision_loss)]
        Some(sum / self.words.len() as f64 + bonus)
    }
}

impl Word {
    fn score(&self, address: &str, host_len: usize, title: &str) -> Option<f64> {
        if address.as_bytes().starts_with(self.address.needle()) {
            return Some(ADDRESS_START);
        }
        let in_address = find(address, &self.address);
        if in_address.word.is_some_and(|at| at < host_len) {
            return Some(HOST_WORD);
        }
        let in_title = find(title, &self.text);
        if in_title.word.is_some() {
            return Some(TITLE_WORD);
        }
        if in_address.word.is_some() {
            return Some(PATH_WORD);
        }
        if !self.allow_middle {
            return None;
        }
        match (in_address.first, in_title.first) {
            (Some(at), _) if at < host_len => Some(HOST_MIDDLE),
            (_, Some(_)) => Some(TITLE_MIDDLE),
            (Some(_), None) => Some(PATH_MIDDLE),
            (None, None) => None,
        }
    }
}

/// Где в тексте нашлось слово.
struct Found {
    /// Первое вхождение.
    first: Option<usize>,
    /// Первое вхождение в начале слова.
    word: Option<usize>,
}

fn find(text: &str, word: &Finder<'_>) -> Found {
    let mut first = None;
    for at in word.find_iter(text.as_bytes()) {
        first = first.or(Some(at));
        // Вхождение целого слова UTF-8 всегда начинается на границе символа.
        let is_word_start = !text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        if is_word_start {
            return Found {
                first,
                word: Some(at),
            };
        }
    }
    Found { first, word: None }
}

/// Дописывает текст в нижнем регистре, «ё» заменяет на «е».
fn fold_into(out: &mut String, text: &str) {
    // Байтов не меньше, чем символов: короткий текст можно не считать.
    let text = if text.len() > MAX_TEXT_CHARS {
        let end = text.char_indices().nth(MAX_TEXT_CHARS);
        end.map_or(text, |(end, _)| &text[..end])
    } else {
        text
    };
    // Быстрые пути: почти все адреса — ASCII, русские буквы — подряд в Юникоде.
    if text.is_ascii() {
        let start = out.len();
        out.push_str(text);
        out[start..].make_ascii_lowercase();
        return;
    }
    for c in text.chars() {
        match c {
            'ё' | 'Ё' => out.push('е'),
            'а'..='я' => out.push(c),
            _ if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            _ => out.extend(c.to_lowercase()),
        }
    }
}

/// `%D0%B1` → `б`. Непонятные последовательности остаются как есть.
fn percent_decode(text: &str) -> Cow<'_, str> {
    if !text.contains('%') {
        return Cow::Borrowed(text);
    }
    let hex = |byte: Option<&u8>| byte.and_then(|b| char::from(*b).to_digit(16));
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'%'
            && let (Some(high), Some(low)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2)))
            && let Ok(decoded) = u8::try_from(high * 16 + low)
        {
            out.push(decoded);
            i += 3;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    Cow::Owned(String::from_utf8_lossy(&out).into_owned())
}
