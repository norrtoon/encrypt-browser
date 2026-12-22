//! Сборка синтетических файлов сессий Chrome (SNSS) побайтно, независимо от
//! кода разбора: раскладка взята из исходников Chromium.

/// Адрес и заголовок записи истории вкладки.
pub type Nav<'a> = (&'a str, &'a str);

pub const WINDOW_NORMAL: i32 = 0;
pub const WINDOW_POPUP: i32 = 1;

/// Pickle: размер содержимого (u32) и поля, выровненные по 4 байта.
#[derive(Default)]
pub struct Pickle(Vec<u8>);

impl Pickle {
    fn raw(mut self, bytes: &[u8]) -> Self {
        self.0.extend_from_slice(bytes);
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
        self
    }

    pub fn i32(self, v: i32) -> Self {
        self.raw(&v.to_le_bytes())
    }

    pub fn u64(self, v: u64) -> Self {
        self.raw(&v.to_le_bytes())
    }

    pub fn bool(self, v: bool) -> Self {
        self.raw(&[u8::from(v)])
    }

    pub fn str(self, s: &str) -> Self {
        let len = i32::try_from(s.len()).unwrap_or(i32::MAX);
        self.i32(len).raw(s.as_bytes())
    }

    pub fn str16(self, s: &str) -> Self {
        let units: Vec<u16> = s.encode_utf16().collect();
        let len = i32::try_from(units.len()).unwrap_or(i32::MAX);
        let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        self.i32(len).raw(&bytes)
    }

    pub fn finish(self) -> Vec<u8> {
        let mut out = u32::try_from(self.0.len())
            .unwrap_or(u32::MAX)
            .to_le_bytes()
            .to_vec();
        out.extend(self.0);
        out
    }
}

/// Файл сессии: заголовок и последовательность команд.
#[derive(Clone)]
pub struct Snss(pub Vec<u8>);

impl Default for Snss {
    fn default() -> Self {
        Self::with_version(3)
    }
}

impl Snss {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_version(version: i32) -> Self {
        let mut b = b"SNSS".to_vec();
        b.extend(version.to_le_bytes());
        Self(b)
    }

    /// Команда: размер (u16, вместе с байтом номера), номер, содержимое.
    pub fn command(mut self, id: u8, body: &[u8]) -> Self {
        let size = u16::try_from(body.len() + 1).unwrap_or(u16::MAX);
        self.0.extend(size.to_le_bytes());
        self.0.push(id);
        self.0.extend_from_slice(body);
        self
    }

    pub fn ints(self, id: u8, values: &[i32]) -> Self {
        let body: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.command(id, &body)
    }

    pub fn marker(self) -> Self {
        self.command(255, &[])
    }

    pub fn window(self, window: i32, kind: i32) -> Self {
        self.ints(9, &[window, kind])
    }

    pub fn select_tab(self, window: i32, index: i32) -> Self {
        self.ints(8, &[window, index])
    }

    pub fn nav(self, tab: i32, index: i32, (url, title): Nav<'_>) -> Self {
        let body = Pickle::default()
            .i32(tab)
            .i32(index)
            .str(url)
            .str16(title)
            .str("page state")
            .i32(0)
            .finish();
        self.command(6, &body)
    }

    pub fn select_nav(self, tab: i32, index: i32) -> Self {
        self.ints(7, &[tab, index])
    }

    pub fn place(self, window: i32, tab: i32, index: i32) -> Self {
        self.ints(0, &[window, tab]).ints(2, &[tab, index])
    }

    /// Вкладка с одной записью истории.
    pub fn tab(self, window: i32, tab: i32, index: i32, nav: Nav<'_>) -> Self {
        self.place(window, tab, index)
            .nav(tab, 0, nav)
            .select_nav(tab, 0)
    }

    pub fn pin(self, tab: i32, pinned: bool) -> Self {
        // Три последних байта — выравнивание структуры, там может быть мусор.
        let mut body = tab.to_le_bytes().to_vec();
        body.extend([u8::from(pinned), 0xAA, 0xBB, 0xCC]);
        self.command(12, &body)
    }

    fn closed(self, id: u8, target: i32) -> Self {
        let mut body = target.to_le_bytes().to_vec();
        body.extend([0; 4]);
        body.extend(13_000_000_000_000_000_i64.to_le_bytes());
        self.command(id, &body)
    }

    pub fn close_tab(self, tab: i32) -> Self {
        self.closed(16, tab)
    }

    pub fn close_window(self, window: i32) -> Self {
        self.closed(17, window)
    }

    pub fn group(self, tab: i32, token: Option<(u64, u64)>) -> Self {
        let (high, low) = token.unwrap_or_default();
        let mut body = tab.to_le_bytes().to_vec();
        body.extend([0; 4]);
        body.extend(high.to_le_bytes());
        body.extend(low.to_le_bytes());
        body.extend([u8::from(token.is_some()), 0, 0, 0, 0, 0, 0, 0]);
        self.command(25, &body)
    }

    pub fn group_data(self, token: (u64, u64), title: &str, color: i32, collapsed: bool) -> Self {
        let body = Pickle::default()
            .u64(token.0)
            .u64(token.1)
            .str16(title)
            .i32(color)
            .bool(collapsed)
            .bool(false)
            .finish();
        self.command(27, &body)
    }
}

/// Два окна: закреплённая вкладка, группа, служебная страница, история вкладки,
/// а после маркера — закрытие вкладки и окна.
pub fn sample_session() -> Snss {
    Snss::new()
        .window(1, WINDOW_NORMAL)
        .tab(1, 11, 1, ("https://example.com/", "Пример 🚀"))
        .tab(1, 12, 0, ("https://example.net/pinned", "Закреплена"))
        .pin(12, true)
        .tab(1, 13, 2, ("chrome://settings/", "Настройки"))
        .place(1, 14, 3)
        .nav(14, 0, ("https://example.org/0", "Ноль"))
        .nav(14, 1, ("https://example.org/1", "Один"))
        .nav(14, 2, ("https://example.org/2", "Два"))
        .select_nav(14, 1)
        .group(14, Some((7, 8)))
        .group_data((7, 8), "Группа", 7, true)
        .select_tab(1, 3)
        .window(2, WINDOW_NORMAL)
        .tab(2, 21, 0, ("https://example.com/w2", "Второе окно"))
        .select_tab(2, 0)
        .marker()
        .tab(1, 15, 4, ("https://example.com/closed", "Закрыта"))
        .close_tab(15)
        .window(3, WINDOW_NORMAL)
        .tab(3, 31, 0, ("https://example.com/w3", "Закрытое окно"))
        .close_window(3)
}
