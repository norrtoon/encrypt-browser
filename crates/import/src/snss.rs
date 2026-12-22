//! Разбор файлов сессий Chromium (SNSS): `Sessions/Session_<время>`.
//!
//! Файл — это журнал: заголовок и команды «окно создано», «вкладка перешла на
//! страницу», «вкладка закрыта». Чтобы узнать открытые вкладки, журнал
//! проигрывается с начала. Все числа little-endian.
//!
//! Формат сверен с исходниками Chromium 158.0.8127.108 (в 159.0.8154.113 команды
//! те же), каталог
//! <https://github.com/chromium/chromium/tree/158.0.8127.108/components/sessions/core>:
//! - `command_storage_backend.cc` — заголовок, версии, маркер, имена файлов;
//! - `session_service_commands.cc` — номера команд, их поля и сборка окон;
//! - `base_session_service_commands.cc`, `serialized_navigation_entry.cc` —
//!   запись истории вкладки;
//! - `command_storage_manager.cc` — зашифрованная копия `Sessions_Encrypted`.
//!
//! Pickle — `base/pickle.cc`, `base/token.cc`; цвета групп —
//! `components/tab_groups/tab_group_color.h`.
//!
//! Файл — недоверенные данные: каждое чтение проверяет границы, память
//! выделяется только под уже прочитанные байты.

use std::collections::HashMap;

use crate::model::{ImportedSession, ImportedTab, ImportedTabGroup, ImportedWindow, TabGroupColor};
use crate::url::is_importable;

const SIGNATURE: &[u8; 4] = b"SNSS";

/// Открытый текст с маркером — единственная версия, которую можно прочитать.
const VERSION_CLEARTEXT: i32 = 3;
/// Версии, где команды зашифрованы ключом из Keychain (на практике только 5).
const VERSIONS_ENCRYPTED: [i32; 3] = [2, 4, 5];

/// Конец начального снимка. Без него файл не дописан, Chrome его не читает.
const CMD_INITIAL_STATE_MARKER: u8 = 255;

const CMD_SET_TAB_WINDOW: u8 = 0;
const CMD_SET_TAB_INDEX_IN_WINDOW: u8 = 2;
const CMD_NAV_PATH_PRUNED_FROM_BACK: u8 = 5;
const CMD_UPDATE_TAB_NAVIGATION: u8 = 6;
const CMD_SET_SELECTED_NAVIGATION_INDEX: u8 = 7;
const CMD_SET_SELECTED_TAB_IN_INDEX: u8 = 8;
const CMD_SET_WINDOW_TYPE: u8 = 9;
const CMD_NAV_PATH_PRUNED_FROM_FRONT: u8 = 11;
const CMD_SET_PINNED_STATE: u8 = 12;
const CMD_TAB_CLOSED: u8 = 16;
const CMD_WINDOW_CLOSED: u8 = 17;
const CMD_NAV_PATH_PRUNED: u8 = 24;
const CMD_SET_TAB_GROUP: u8 = 25;
const CMD_SET_TAB_GROUP_METADATA: u8 = 27;

/// `SessionWindow::TYPE_NORMAL`. Остальные типы: popup, приложение, DevTools.
const WINDOW_TYPE_NORMAL: i32 = 0;

/// Chrome хранит в истории вкладки не больше 50 записей. Предел с запасом
/// нужен, чтобы испорченный файл не вызвал квадратичную работу.
const MAX_NAVIGATIONS: usize = 200;
/// Предел на число вкладок, окон и групп (каждого вида) в файле.
const MAX_ITEMS: usize = 100_000;

/// Почему файл не удалось прочитать.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SnssError {
    /// Команды зашифрованы.
    Encrypted,
    /// Не SNSS, неизвестная версия или повреждение.
    Format(String),
}

/// Команда не соответствует формату: дальше файл не читаем.
struct Malformed;

/// Открытые окна и вкладки из содержимого файла сессии.
///
/// Оборванная последняя команда — не ошибка (браузер дописывает файл).
/// Повреждение в середине останавливает разбор, как в Chrome: остаётся
/// прочитанное, а если вкладок в нём нет — ошибка.
pub(crate) fn parse(data: &[u8]) -> Result<ImportedSession, SnssError> {
    let format = |m: &str| SnssError::Format(m.to_owned());
    let body = data
        .strip_prefix(SIGNATURE)
        .ok_or_else(|| format("no SNSS signature"))?;
    let (version, mut rest) = body
        .split_first_chunk::<4>()
        .ok_or_else(|| format("truncated header"))?;
    match i32::from_le_bytes(*version) {
        VERSION_CLEARTEXT => {}
        v if VERSIONS_ENCRYPTED.contains(&v) => return Err(SnssError::Encrypted),
        v => return Err(format(&format!("unsupported SNSS version {v}"))),
    }

    let mut replay = Replay::default();
    let mut has_marker = false;
    let mut damaged = false;
    // Размер (u16) считает и байт номера команды.
    while let Some((size, tail)) = rest.split_first_chunk::<2>() {
        let size = usize::from(u16::from_le_bytes(*size));
        let Some((command, tail)) = tail.split_at_checked(size) else {
            break; // Последняя команда записана не до конца.
        };
        rest = tail;
        let Some((&id, payload)) = command.split_first() else {
            damaged = true; // Нулевой размер.
            break;
        };
        if id == CMD_INITIAL_STATE_MARKER {
            has_marker = true;
        } else if replay.apply(id, payload).is_err() {
            damaged = true;
            break;
        }
    }

    if !has_marker {
        return Err(format("no initial state marker, file is incomplete"));
    }
    let session = replay.into_session();
    if damaged && session.windows.is_empty() {
        return Err(format("malformed command"));
    }
    Ok(session)
}

// ---------- Проигрывание журнала ----------

type GroupId = (u64, u64);

struct Navigation {
    index: i32,
    url: String,
    title: String,
}

struct Tab {
    window: Option<i32>,
    visual_index: i32,
    current_navigation: i32,
    pinned: bool,
    group: Option<GroupId>,
    /// По возрастанию `index`, без повторов.
    navigations: Vec<Navigation>,
}

impl Default for Tab {
    fn default() -> Self {
        Self {
            window: None,
            visual_index: -1,
            current_navigation: -1,
            pinned: false,
            group: None,
            navigations: Vec::new(),
        }
    }
}

impl Tab {
    /// Место первой записи с номером не меньше `index`.
    fn position(&self, index: i32) -> usize {
        self.navigations.partition_point(|n| n.index < index)
    }

    fn set_navigation(&mut self, nav: Navigation) {
        let at = self.position(nav.index);
        match self.navigations.get_mut(at) {
            Some(existing) if existing.index == nav.index => *existing = nav,
            _ => {
                self.navigations.insert(at, nav);
                if self.navigations.len() > MAX_NAVIGATIONS {
                    self.navigations.remove(0);
                }
            }
        }
    }

    /// Удаляет `count` записей с номера `index`, следующие сдвигаются.
    fn prune(&mut self, index: i32, count: i32) {
        let end = index.saturating_add(count);
        if self.current_navigation >= end {
            self.current_navigation -= count;
        } else if self.current_navigation >= index {
            self.current_navigation = index - 1;
        }
        let range = self.position(index)..self.position(end);
        let start = range.start;
        self.navigations.drain(range);
        for nav in &mut self.navigations[start..] {
            nav.index -= count;
        }
    }

    /// Запись, открытая во вкладке: с текущим номером или ближайшая следующая,
    /// иначе последняя.
    fn into_current(mut self) -> Option<Navigation> {
        let last = self.navigations.len().checked_sub(1)?;
        let at = self.position(self.current_navigation).min(last);
        Some(self.navigations.swap_remove(at))
    }
}

#[derive(Default)]
struct Window {
    /// `None`, пока тип не записан: такие окна Chrome не восстанавливает.
    kind: Option<i32>,
    selected_visual_index: Option<i32>,
}

#[derive(Default)]
struct GroupData {
    title: String,
    color: Option<TabGroupColor>,
    collapsed: bool,
}

#[derive(Default)]
struct Replay {
    tabs: HashMap<i32, Tab>,
    windows: HashMap<i32, Window>,
    groups: HashMap<GroupId, GroupData>,
}

impl Replay {
    fn tab(&mut self, id: i32) -> Result<&mut Tab, Malformed> {
        entry(&mut self.tabs, id)
    }

    fn window(&mut self, id: i32) -> Result<&mut Window, Malformed> {
        entry(&mut self.windows, id)
    }

    /// Неизвестные команды пропускаются: новые версии добавляют свои.
    fn apply(&mut self, id: u8, payload: &[u8]) -> Result<(), Malformed> {
        match id {
            CMD_SET_TAB_WINDOW => {
                let [window, tab] = ints(payload)?;
                self.tab(tab)?.window = Some(window);
            }
            CMD_SET_TAB_INDEX_IN_WINDOW => {
                let [tab, index] = ints(payload)?;
                self.tab(tab)?.visual_index = index;
            }
            CMD_NAV_PATH_PRUNED_FROM_BACK => {
                let [tab, index] = ints(payload)?;
                let tab = self.tab(tab)?;
                let at = tab.position(index);
                tab.navigations.truncate(at);
            }
            CMD_UPDATE_TAB_NAVIGATION => {
                let mut p = Pickle::new(payload)?;
                let tab = p.i32()?;
                let nav = Navigation {
                    index: p.i32()?,
                    url: p.string()?,
                    title: p.string16()?,
                };
                self.tab(tab)?.set_navigation(nav);
            }
            CMD_SET_SELECTED_NAVIGATION_INDEX => {
                let [tab, index] = ints(payload)?;
                self.tab(tab)?.current_navigation = index;
            }
            CMD_SET_SELECTED_TAB_IN_INDEX => {
                let [window, index] = ints(payload)?;
                self.window(window)?.selected_visual_index = Some(index);
            }
            CMD_SET_WINDOW_TYPE => {
                let [window, kind] = ints(payload)?;
                self.window(window)?.kind = Some(kind);
            }
            CMD_NAV_PATH_PRUNED_FROM_FRONT => {
                let [tab, count] = ints(payload)?;
                if count <= 0 {
                    return Err(Malformed);
                }
                self.tab(tab)?.prune(0, count);
            }
            CMD_NAV_PATH_PRUNED => {
                let [tab, index, count] = ints(payload)?;
                if index < 0 || count <= 0 {
                    return Err(Malformed);
                }
                self.tab(tab)?.prune(index, count);
            }
            CMD_SET_PINNED_STATE => {
                // struct { i32 tab; bool pinned; } — 3 байта выравнивания.
                let [t0, t1, t2, t3, pinned, _, _, _] = fixed(payload)?;
                self.tab(i32::from_le_bytes([t0, t1, t2, t3]))?.pinned = pinned != 0;
            }
            CMD_TAB_CLOSED => {
                self.tabs.remove(&closed_id(payload)?);
            }
            CMD_WINDOW_CLOSED => {
                self.windows.remove(&closed_id(payload)?);
            }
            CMD_SET_TAB_GROUP => {
                // struct { i32 tab; u64 high, low; bool has_group; } с выравниванием.
                let raw: [u8; 32] = fixed(payload)?;
                let mut r = Reader(&raw);
                let tab = i32::from_le_bytes(r.array()?);
                r.take(4)?;
                let id = (
                    u64::from_le_bytes(r.array()?),
                    u64::from_le_bytes(r.array()?),
                );
                let [has_group] = r.array()?;
                self.tab(tab)?.group = (has_group != 0).then_some(id);
            }
            CMD_SET_TAB_GROUP_METADATA => {
                let mut p = Pickle::new(payload)?;
                let id = (p.u64()?, p.u64()?);
                let data = GroupData {
                    title: p.string16()?,
                    color: group_color(p.i32()?),
                    // Поле появилось в Chrome 88, раньше его не было.
                    collapsed: p.i32().is_ok_and(|v| v & 0xff != 0),
                };
                *entry(&mut self.groups, id)? = data;
            }
            _ => {}
        }
        Ok(())
    }

    fn into_session(self) -> ImportedSession {
        let mut by_window: HashMap<i32, Vec<(i32, Tab)>> = HashMap::new();
        for (id, tab) in self.tabs {
            if let Some(window) = tab.window
                && !tab.navigations.is_empty()
            {
                by_window.entry(window).or_default().push((id, tab));
            }
        }
        let mut windows: Vec<(i32, Window)> = self
            .windows
            .into_iter()
            .filter(|(_, w)| w.kind == Some(WINDOW_TYPE_NORMAL))
            .collect();
        // Номера растут, поэтому старые окна идут первыми.
        windows.sort_unstable_by_key(|(id, _)| *id);

        let mut session = ImportedSession::default();
        for (id, window) in windows {
            let Some(mut tabs) = by_window.remove(&id) else {
                continue;
            };
            tabs.sort_unstable_by_key(|(id, t)| (t.visual_index, *id));
            let selected = window
                .selected_visual_index
                .and_then(|i| tabs.iter().position(|(_, t)| t.visual_index == i))
                .unwrap_or(0);
            let out = build_window(session.windows.len(), selected, tabs, &self.groups);
            if !out.tabs.is_empty() {
                session.windows.push(out);
            }
        }
        session
    }
}

fn build_window(
    window: usize,
    selected: usize,
    tabs: Vec<(i32, Tab)>,
    groups: &HashMap<GroupId, GroupData>,
) -> ImportedWindow {
    let mut out = ImportedWindow::default();
    let mut group_numbers: HashMap<GroupId, usize> = HashMap::new();
    for (raw_index, (_, tab)) in tabs.into_iter().enumerate() {
        let (pinned, group_id) = (tab.pinned, tab.group);
        let Some(nav) = tab.into_current().filter(|n| is_importable(&n.url)) else {
            continue;
        };
        let group = group_id.map(|id| {
            *group_numbers.entry(id).or_insert_with(|| {
                let data = groups.get(&id);
                out.groups.push(ImportedTabGroup {
                    title: data.map(|d| d.title.clone()).unwrap_or_default(),
                    color: data.and_then(|d| d.color),
                    collapsed: data.is_some_and(|d| d.collapsed),
                });
                out.groups.len() - 1
            })
        });
        if raw_index == selected {
            out.selected_tab = Some(out.tabs.len());
        }
        out.tabs.push(ImportedTab {
            url: nav.url,
            title: nav.title,
            window,
            index: out.tabs.len(),
            pinned,
            group,
        });
    }
    out
}

/// `tab_groups::TabGroupColorId`.
fn group_color(id: i32) -> Option<TabGroupColor> {
    Some(match id {
        0 => TabGroupColor::Grey,
        1 => TabGroupColor::Blue,
        2 => TabGroupColor::Red,
        3 => TabGroupColor::Yellow,
        4 => TabGroupColor::Green,
        5 => TabGroupColor::Pink,
        6 => TabGroupColor::Purple,
        7 => TabGroupColor::Cyan,
        8 => TabGroupColor::Orange,
        _ => return None,
    })
}

/// Значение по ключу, новое — если предел [`MAX_ITEMS`] не превышен.
fn entry<K: Eq + std::hash::Hash, V: Default>(
    map: &mut HashMap<K, V>,
    key: K,
) -> Result<&mut V, Malformed> {
    if map.len() >= MAX_ITEMS && !map.contains_key(&key) {
        return Err(Malformed);
    }
    Ok(map.entry(key).or_default())
}

// ---------- Чтение полей ----------

/// Содержимое команды фиксированного размера: размер обязан совпасть.
fn fixed<const N: usize>(payload: &[u8]) -> Result<[u8; N], Malformed> {
    payload.try_into().map_err(|_| Malformed)
}

/// Содержимое из `N` чисел i32 и ничего больше.
fn ints<const N: usize>(payload: &[u8]) -> Result<[i32; N], Malformed> {
    if payload.len() != N * 4 {
        return Err(Malformed);
    }
    let mut r = Reader(payload);
    let mut out = [0; N];
    for v in &mut out {
        *v = i32::from_le_bytes(r.array()?);
    }
    Ok(out)
}

/// struct { i32 id; i64 close_time; } — 16 байт с выравниванием.
fn closed_id(payload: &[u8]) -> Result<i32, Malformed> {
    let raw: [u8; 16] = fixed(payload)?;
    Ok(i32::from_le_bytes(Reader(&raw).array()?))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], Malformed> {
        let (head, tail) = self.0.split_at_checked(len).ok_or(Malformed)?;
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Malformed> {
        fixed(self.take(N)?)
    }
}

/// `base::Pickle`: u32 размер содержимого, затем поля, выровненные по 4 байта.
struct Pickle<'a>(Reader<'a>);

impl<'a> Pickle<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Malformed> {
        let mut r = Reader(data);
        let size = u32::from_le_bytes(r.array()?);
        let size = usize::try_from(size).map_err(|_| Malformed)?;
        // Заголовок может быть длиннее 4 байт, содержимое всегда в конце.
        let header = r.0.len().checked_sub(size).ok_or(Malformed)?;
        if !header.is_multiple_of(4) {
            return Err(Malformed);
        }
        r.take(header)?;
        Ok(Self(r))
    }

    fn i32(&mut self) -> Result<i32, Malformed> {
        Ok(i32::from_le_bytes(self.0.array()?))
    }

    fn u64(&mut self) -> Result<u64, Malformed> {
        Ok(u64::from_le_bytes(self.0.array()?))
    }

    /// `count` единиц по `unit` байт и выравнивание.
    fn bytes(&mut self, unit: usize) -> Result<&'a [u8], Malformed> {
        let count = usize::try_from(self.i32()?).map_err(|_| Malformed)?;
        let len = count.checked_mul(unit).ok_or(Malformed)?;
        let bytes = self.0.take(len)?;
        // У последнего поля выравнивания может не быть.
        let padding = (len.next_multiple_of(4) - len).min(self.0.0.len());
        self.0.take(padding)?;
        Ok(bytes)
    }

    fn string(&mut self) -> Result<String, Malformed> {
        Ok(String::from_utf8_lossy(self.bytes(1)?).into_owned())
    }

    fn string16(&mut self) -> Result<String, Malformed> {
        let units: Vec<u16> = self
            .bytes(2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }
}
