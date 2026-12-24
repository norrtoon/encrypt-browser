//! Двоичный plist Apple (`bplist00`): чтение по месту, только нужных значений.
//!
//! Файл не разворачивается в дерево. Один объект plist может входить в файл много
//! раз, и маленький испорченный файл развернулся бы в гигабайты; к тому же рядом
//! с адресами вкладок Safari хранит мегабайты их состояния, которые импорту не
//! нужны. Здесь нет рекурсии, а вложенность ограничена тем, что ищет вызывающий.
//!
//! Формат: заголовок, объекты, таблица смещений, 32 байта концовки. Описание —
//! <https://opensource.apple.com/source/CF/CF-550/CFBinaryPList.c>.

const MAGIC: &[u8] = b"bplist00";
const TRAILER: usize = 32;

/// Больше ключей в словарях Safari не бывает; ограничивает линейный поиск.
const MAX_KEYS: usize = 4096;

type Parsed<T> = std::result::Result<T, &'static str>;

pub(crate) struct Bplist<'a> {
    /// Объекты вместе с заголовком, до таблицы смещений.
    objects: &'a [u8],
    offsets: &'a [u8],
    offset_size: usize,
    ref_size: usize,
    root: usize,
}

/// Значение plist. Типы, которые импорту не нужны, — `Other`.
#[derive(Clone, Copy)]
pub(crate) enum Value<'a> {
    Bool(bool),
    Int(i64),
    Ascii(&'a [u8]),
    Utf16(&'a [u8]),
    Array(Array<'a>),
    Dict(Dict<'a>),
    Other,
}

/// Ссылки на элементы массива.
#[derive(Clone, Copy)]
pub(crate) struct Array<'a> {
    refs: &'a [u8],
}

/// Ссылки на ключи и на значения словаря.
#[derive(Clone, Copy)]
pub(crate) struct Dict<'a> {
    keys: &'a [u8],
    values: &'a [u8],
}

impl<'a> Bplist<'a> {
    pub(crate) fn parse(data: &'a [u8]) -> Parsed<Self> {
        if !data.starts_with(MAGIC) {
            return Err("not a binary property list");
        }
        let trailer_start = data
            .len()
            .checked_sub(TRAILER)
            .filter(|&start| start >= MAGIC.len())
            .ok_or("truncated property list")?;
        let (body, trailer) = data.split_at(trailer_start);
        let field = |at: usize, len: usize| uint(trailer.get(at..at + len).unwrap_or_default());
        let (offset_size, ref_size) = (field(6, 1), field(7, 1));
        if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) {
            return Err("invalid property list trailer");
        }
        let (count, root, table) = (field(8, 8), field(16, 8), field(24, 8));
        let table_len = count.checked_mul(offset_size).ok_or("too many objects")?;
        let table_end = table.checked_add(table_len).ok_or("too many objects")?;
        let offsets = body
            .get(table..table_end)
            .ok_or("object table is out of bounds")?;
        Ok(Self {
            objects: &body[..table],
            offsets,
            offset_size,
            ref_size,
            root,
        })
    }

    pub(crate) fn root(&self) -> Parsed<Value<'a>> {
        self.object(self.root)
    }

    /// Элементы массива по порядку.
    pub(crate) fn items(&self, array: Array<'a>) -> impl Iterator<Item = Parsed<Value<'a>>> {
        array
            .refs
            .chunks_exact(self.ref_size)
            .map(|id| self.object(uint(id)))
    }

    /// Значение по ключу; `None`, если ключа нет.
    pub(crate) fn get(&self, dict: Dict<'a>, key: &str) -> Parsed<Option<Value<'a>>> {
        let keys = dict.keys.chunks_exact(self.ref_size);
        for (key_id, value_id) in keys.zip(dict.values.chunks_exact(self.ref_size)) {
            if let Value::Ascii(name) = self.object(uint(key_id))?
                && name == key.as_bytes()
            {
                return self.object(uint(value_id)).map(Some);
            }
        }
        Ok(None)
    }

    fn object(&self, id: usize) -> Parsed<Value<'a>> {
        const TRUNCATED: &str = "object is out of bounds";
        let offset = id
            .checked_mul(self.offset_size)
            .and_then(|at| self.offsets.get(at..at + self.offset_size))
            .map(uint)
            .ok_or("reference to a missing object")?;
        let rest = self.objects.get(offset..).ok_or(TRUNCATED)?;
        let (&marker, rest) = rest.split_first().ok_or(TRUNCATED)?;
        let low = usize::from(marker & 0x0f);
        // Строка или набор ссылок: `len` элементов по `width` байт.
        let sized = |width: usize| -> Parsed<(usize, &'a [u8])> {
            let (len, rest) = if low == 0x0f {
                let (&int, rest) = rest.split_first().ok_or(TRUNCATED)?;
                if int & 0xf0 != 0x10 || int & 0x0f > 3 {
                    return Err("invalid object length");
                }
                let (len, rest) = rest.split_at_checked(1 << (int & 0x0f)).ok_or(TRUNCATED)?;
                (uint(len), rest)
            } else {
                (low, rest)
            };
            let bytes = len
                .checked_mul(width)
                .and_then(|n| rest.get(..n))
                .ok_or(TRUNCATED)?;
            Ok((len, bytes))
        };
        Ok(match marker >> 4 {
            0x0 if low == 8 || low == 9 => Value::Bool(low == 9),
            0x1 if low <= 3 => {
                let bytes = rest.get(..1 << low).ok_or(TRUNCATED)?;
                // Числа короче 8 байт беззнаковые, 8-байтные — со знаком.
                Value::Int(uint(bytes) as i64)
            }
            0x5 => Value::Ascii(sized(1)?.1),
            0x6 => Value::Utf16(sized(2)?.1),
            0xa => Value::Array(Array {
                refs: sized(self.ref_size)?.1,
            }),
            0xd => {
                let (len, refs) = sized(self.ref_size * 2)?;
                if len > MAX_KEYS {
                    return Err("dictionary is too large");
                }
                let (keys, values) = refs.split_at(refs.len() / 2);
                Value::Dict(Dict { keys, values })
            }
            _ => Value::Other,
        })
    }
}

impl Value<'_> {
    /// Размер строки в байтах файла; 0 для остальных типов.
    pub(crate) fn text_len(&self) -> usize {
        match self {
            Self::Ascii(bytes) | Self::Utf16(bytes) => bytes.len(),
            _ => 0,
        }
    }

    /// Строка; испорченные символы заменяются.
    pub(crate) fn text(&self) -> Option<String> {
        match self {
            Self::Ascii(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
            Self::Utf16(bytes) => {
                let units = bytes.as_chunks::<2>().0.iter().copied();
                let units = units.map(u16::from_be_bytes);
                Some(
                    char::decode_utf16(units)
                        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                        .collect(),
                )
            }
            _ => None,
        }
    }
}

/// Целое big-endian длиной до 8 байт. Не помещается в `usize` — `usize::MAX`:
/// такое смещение всё равно за концом файла.
fn uint(bytes: &[u8]) -> usize {
    let value = bytes.iter().fold(0u64, |n, &b| (n << 8) | u64::from(b));
    usize::try_from(value).unwrap_or(usize::MAX)
}
