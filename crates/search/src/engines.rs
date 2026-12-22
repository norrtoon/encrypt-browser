//! Поисковики: встроенный список и свой по шаблону.

use std::fmt;

use serde::{Deserialize, Serialize};
use url::{Host, Url};

/// Место запроса в шаблоне.
const PLACEHOLDER: &str = "%s";

/// Встроенный поисковик. В настройках хранится как [`BuiltinEngine::id`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuiltinEngine {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Yandex,
    Brave,
    Startpage,
}

impl BuiltinEngine {
    /// Все встроенные поисковики в порядке показа.
    pub const ALL: [Self; 6] = [
        Self::Google,
        Self::DuckDuckGo,
        Self::Bing,
        Self::Yandex,
        Self::Brave,
        Self::Startpage,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::DuckDuckGo => "duckduckgo",
            Self::Bing => "bing",
            Self::Yandex => "yandex",
            Self::Brave => "brave",
            Self::Startpage => "startpage",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|engine| engine.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Bing => "Bing",
            Self::Yandex => "Яндекс",
            Self::Brave => "Brave Search",
            Self::Startpage => "Startpage",
        }
    }

    /// Шаблон адреса поиска с `%s` на месте запроса.
    pub fn template(self) -> &'static str {
        match self {
            Self::Google => "https://www.google.com/search?q=%s",
            Self::DuckDuckGo => "https://duckduckgo.com/?q=%s",
            Self::Bing => "https://www.bing.com/search?q=%s",
            Self::Yandex => "https://yandex.ru/search/?text=%s",
            Self::Brave => "https://search.brave.com/search?q=%s",
            Self::Startpage => "https://www.startpage.com/sp/search?query=%s",
        }
    }
}

/// Почему шаблон своего поисковика не подходит.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TemplateError {
    EmptyName,
    InvalidUrl,
    InsecureScheme,
    MissingPlaceholder,
    MultiplePlaceholders,
    PlaceholderInHost,
    Credentials,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyName => "укажите название поисковика",
            Self::InvalidUrl => "это не адрес: нужен вид https://example.org/search?q=%s",
            Self::InsecureScheme => {
                "адрес должен начинаться с https:// (http:// — только для localhost)"
            }
            Self::MissingPlaceholder => "в адресе нет %s — места, куда подставить запрос",
            Self::MultiplePlaceholders => "%s должен встречаться в адресе один раз",
            Self::PlaceholderInHost => "%s должен стоять после домена: в пути или параметрах",
            Self::Credentials => "в адресе не должно быть логина и пароля",
        })
    }
}

impl std::error::Error for TemplateError {}

/// Свой поисковик. Шаблон проверен при создании, в том числе при чтении настроек.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawCustomEngine")]
pub struct CustomEngine {
    name: String,
    template: String,
}

#[derive(Deserialize)]
struct RawCustomEngine {
    name: String,
    template: String,
}

impl TryFrom<RawCustomEngine> for CustomEngine {
    type Error = TemplateError;

    fn try_from(raw: RawCustomEngine) -> Result<Self, TemplateError> {
        Self::new(&raw.name, &raw.template)
    }
}

impl CustomEngine {
    pub fn new(name: &str, template: &str) -> Result<Self, TemplateError> {
        let (name, template) = (name.trim(), template.trim());
        if name.is_empty() {
            return Err(TemplateError::EmptyName);
        }
        validate_template(template)?;
        Ok(Self {
            name: name.to_owned(),
            template: template.to_owned(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn template(&self) -> &str {
        &self.template
    }
}

fn validate_template(template: &str) -> Result<(), TemplateError> {
    // Парсер URL молча выбрасывает переводы строк и лишние слэши после схемы,
    // поэтому такие шаблоны отсекаем сами: иначе %s мог бы оказаться доменом.
    if template
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(TemplateError::InvalidUrl);
    }
    let (scheme, rest) = template
        .split_once("://")
        .ok_or(TemplateError::InvalidUrl)?;
    let is_https = scheme.eq_ignore_ascii_case("https");
    if !is_https && !scheme.eq_ignore_ascii_case("http") {
        return Err(TemplateError::InsecureScheme);
    }
    let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err(TemplateError::InvalidUrl);
    }
    match template.matches(PLACEHOLDER).count() {
        0 => return Err(TemplateError::MissingPlaceholder),
        1 => {}
        _ => return Err(TemplateError::MultiplePlaceholders),
    }
    if authority.contains(PLACEHOLDER) {
        return Err(TemplateError::PlaceholderInHost);
    }
    let url = Url::parse(&fill(template, "query")).map_err(|_| TemplateError::InvalidUrl)?;
    if !url.username().is_empty() || url.password().is_some() {
        // Сначала схема: `http://localhost@evil.com` — прежде всего не https.
        return Err(if is_https {
            TemplateError::Credentials
        } else {
            TemplateError::InsecureScheme
        });
    }
    if !is_https && !is_loopback(&url) {
        return Err(TemplateError::InsecureScheme);
    }
    Ok(())
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn fill(template: &str, encoded_query: &str) -> String {
    template.replacen(PLACEHOLDER, encoded_query, 1)
}

/// Выбранный поисковик: встроенный или свой. По умолчанию — Google.
///
/// В настройках: `{"builtin":"google"}` или `{"custom":{"name":…,"template":…}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    Builtin(BuiltinEngine),
    Custom(CustomEngine),
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::Builtin(BuiltinEngine::default())
    }
}

impl SearchEngine {
    pub fn name(&self) -> &str {
        match self {
            Self::Builtin(engine) => engine.name(),
            Self::Custom(engine) => engine.name(),
        }
    }

    pub fn template(&self) -> &str {
        match self {
            Self::Builtin(engine) => engine.template(),
            Self::Custom(engine) => engine.template(),
        }
    }

    /// Адрес страницы поиска по запросу.
    pub fn search_url(&self, query: &str) -> String {
        fill(self.template(), &encode_component(query.trim()))
    }

    /// Параметры адреса новой вкладки: моста к ядру у неё нет, поисковик она узнаёт из
    /// них (`engineFromQuery` в ui/src/newtab/engines.ts).
    pub fn new_tab_query(&self) -> String {
        match self {
            Self::Builtin(engine) => format!("engine={}", engine.id()),
            Self::Custom(engine) => format!(
                "engine=custom&name={}&template={}",
                encode_component(&engine.name),
                encode_component(&engine.template)
            ),
        }
    }
}

/// Кодирует как `encodeURIComponent`: запрос не может выйти за пределы параметра.
fn encode_component(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0xF)]));
        }
    }
    out
}
