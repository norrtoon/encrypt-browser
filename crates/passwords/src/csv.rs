//! Разбор CSV (RFC 4180). Свой, чтобы пароли не оставались в чужих буферах.

use zeroize::Zeroizing;

/// Поле может быть паролем, поэтому стирается любое.
pub(crate) type Field = Zeroizing<String>;

/// Строка таблицы.
pub(crate) struct Row {
    /// Номер строки файла, с которой она начинается, с единицы.
    pub line: usize,
    /// `None` — кавычки не сошлись, полям верить нельзя.
    pub fields: Option<Vec<Field>>,
}

pub(crate) struct Rows<'a> {
    rest: &'a str,
    line: usize,
}

impl<'a> Rows<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            rest: text,
            line: 1,
        }
    }

    /// Съедает поле и знак после него; второе значение — кончилась ли строка.
    /// `None` — кавычки не сошлись.
    fn field(&mut self) -> (Option<Field>, bool) {
        let text = self.rest;
        let (value, after) = if let Some(quoted) = text.strip_prefix('"') {
            let mut end = 0;
            loop {
                match quoted[end..].find('"') {
                    None => {
                        self.rest = "";
                        return (None, true);
                    }
                    Some(at) if quoted[end + at + 1..].starts_with('"') => end += at + 2,
                    Some(at) => {
                        end += at;
                        break;
                    }
                }
            }
            let raw = &quoted[..end];
            self.line += raw.matches('\n').count();
            // Место с запасом: при росте строки в памяти осталась бы копия.
            let mut value = String::with_capacity(raw.len());
            for (number, part) in raw.split("\"\"").enumerate() {
                if number > 0 {
                    value.push('"');
                }
                value.push_str(part);
            }
            (Zeroizing::new(value), &quoted[end + 1..])
        } else {
            let end = text.find([',', '\n', '\r']).unwrap_or(text.len());
            (Zeroizing::new(text[..end].to_owned()), &text[end..])
        };
        let (good, ended, rest) = if let Some(rest) = after.strip_prefix(',') {
            (true, false, rest)
        } else if let Some(rest) = after
            .strip_prefix("\r\n")
            .or(after.strip_prefix(['\n', '\r']))
        {
            (true, true, rest)
        } else if after.is_empty() {
            (true, true, after)
        } else {
            // Текст после закрывающей кавычки: бросаем строку файла целиком.
            let end = after.find('\n').map_or(after.len(), |at| at + 1);
            (false, true, &after[end..])
        };
        self.rest = rest;
        (good.then_some(value), ended)
    }
}

impl Iterator for Rows<'_> {
    type Item = Row;

    fn next(&mut self) -> Option<Row> {
        if self.rest.is_empty() {
            return None;
        }
        let line = self.line;
        let mut fields = Some(Vec::new());
        loop {
            let (field, ended) = self.field();
            match (field, &mut fields) {
                (Some(field), Some(fields)) => fields.push(field),
                _ => fields = None,
            }
            if ended {
                self.line += 1;
                return Some(Row { line, fields });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Vec<(usize, Option<Vec<String>>)> {
        let plain = |fields: Vec<Field>| fields.iter().map(|f| f.to_string()).collect();
        Rows::new(text)
            .map(|row| (row.line, row.fields.map(plain)))
            .collect()
    }

    fn row(line: usize, fields: &[&str]) -> (usize, Option<Vec<String>>) {
        (line, Some(fields.iter().map(|f| (*f).to_owned()).collect()))
    }

    #[test]
    fn quotes_commas_and_line_breaks() {
        let text = "a,\"b,\"\"c\"\"\nd\",\r\n\"\",x\"y,\"\"\"\"\n\nlast,";
        let expected = [
            row(1, &["a", "b,\"c\"\nd", ""]),
            row(3, &["", "x\"y", "\""]),
            row(4, &[""]),
            row(5, &["last", ""]),
        ];
        assert_eq!(parse(text), expected);
    }

    #[test]
    fn broken_quotes_spoil_only_their_row() {
        let text = "a,\"b\"c,d\nnext,row\n\"never closed\nx,y\n";
        let expected = [(1, None), row(2, &["next", "row"]), (3, None)];
        assert_eq!(parse(text), expected);
    }
}
