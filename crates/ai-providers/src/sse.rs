//! Разбор Server-Sent Events по байтам.
//!
//! Строка превращается в текст только целиком, поэтому сеть может разрезать поток
//! где угодно, в том числе посреди символа.

use crate::Error;

/// Предел одного события. Responses в конце присылает весь ответ одним событием.
const MAX_EVENT: usize = 16 * 1024 * 1024;
/// Предел всего ответа.
const MAX_TOTAL: usize = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct SseDecoder {
    line: Vec<u8>,
    data: String,
    has_data: bool,
    after_cr: bool,
    started: bool,
    total: usize,
}

impl SseDecoder {
    /// Принимает кусок потока и складывает данные готовых событий в `events`.
    pub(crate) fn push(&mut self, chunk: &[u8], events: &mut Vec<String>) -> Result<(), Error> {
        self.total = self.total.saturating_add(chunk.len());
        if self.total > MAX_TOTAL {
            return Err(Error::protocol("the reply is too large"));
        }
        let mut rest = chunk;
        while let Some(&first) = rest.first() {
            if std::mem::take(&mut self.after_cr) && first == b'\n' {
                rest = &rest[1..];
                continue;
            }
            let end = rest.iter().position(|b| matches!(b, b'\n' | b'\r'));
            let part = &rest[..end.unwrap_or(rest.len())];
            if self.line.len() + self.data.len() + part.len() > MAX_EVENT {
                return Err(Error::protocol("a stream event is too large"));
            }
            self.line.extend_from_slice(part);
            let Some(end) = end else { break };
            self.after_cr = rest[end] == b'\r';
            rest = &rest[end + 1..];
            self.end_line(events)?;
        }
        Ok(())
    }

    fn end_line(&mut self, events: &mut Vec<String>) -> Result<(), Error> {
        let line = std::mem::take(&mut self.line);
        let line = std::str::from_utf8(&line)
            .map_err(|_| Error::protocol("the reply is not valid UTF-8"))?;
        let line = match std::mem::replace(&mut self.started, true) {
            false => line.strip_prefix('\u{feff}').unwrap_or(line),
            true => line,
        };
        if line.is_empty() {
            if std::mem::take(&mut self.has_data) {
                events.push(std::mem::take(&mut self.data));
            }
            return Ok(());
        }
        // `event`, `id`, `retry` и комментарии не нужны: тип есть внутри данных.
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        if field == "data" {
            if std::mem::replace(&mut self.has_data, true) {
                self.data.push('\n');
            }
            self.data.push_str(value.strip_prefix(' ').unwrap_or(value));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(chunks: &[&[u8]]) -> Vec<String> {
        let mut decoder = SseDecoder::default();
        let mut events = Vec::new();
        for chunk in chunks {
            decoder.push(chunk, &mut events).expect("valid stream");
        }
        events
    }

    #[test]
    fn any_split_gives_the_same_events() {
        let text = "\u{feff}: ping\r\nevent: x\r\ndata: привет 👋\r\n\r\ndata:a\ndata: b\n\nid: 1\n\ndata\r\rdata: cut";
        let expected = ["привет 👋", "a\nb", ""];
        let bytes = text.as_bytes();
        assert_eq!(decode(&[bytes]), expected);
        for first in 0..=bytes.len() {
            for second in first..=bytes.len() {
                let parts = [&bytes[..first], &bytes[first..second], &bytes[second..]];
                assert_eq!(decode(&parts), expected, "{first} {second}");
            }
        }
    }

    #[test]
    fn limits_and_bad_text_are_errors() {
        let mut decoder = SseDecoder::default();
        let chunk = vec![b'a'; 1024 * 1024];
        let error = (0..20).find_map(|_| decoder.push(&chunk, &mut Vec::new()).err());
        assert_eq!(error, Some(Error::protocol("a stream event is too large")));

        let mut decoder = SseDecoder::default();
        let line = [chunk.as_slice(), b"\n\n"].concat();
        let error = (0..70).find_map(|_| decoder.push(&line, &mut Vec::new()).err());
        assert_eq!(error, Some(Error::protocol("the reply is too large")));

        let mut decoder = SseDecoder::default();
        assert!(decoder.push(b"data: \xff\n", &mut Vec::new()).is_err());
    }
}
