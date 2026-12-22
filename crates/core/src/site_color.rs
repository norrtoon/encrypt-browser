//! Цвет сайта для окраски панели (SPEC §8): `<meta name="theme-color">` из HTML страницы.
//!
//! HTML — недоверенные данные: разбирается только `<head>`, результат — всегда `#rrggbb`
//! или `None`.

/// Находит цвет сайта в HTML. `dark` — система в тёмном режиме: сайт может задать разные
/// цвета через `media="(prefers-color-scheme: …)"`.
pub fn from_html(html: &str, dark: bool) -> Option<String> {
    let bytes = html.as_bytes();
    let mut pos = 0;
    while let Some(open) = find(bytes, pos, b"<") {
        if bytes[open..].starts_with(b"<!--") {
            pos = find(bytes, open + 4, b"-->")? + 3;
            continue;
        }
        let name_start = open + 1;
        let name_end = bytes[name_start..]
            .iter()
            .position(|b| !(b.is_ascii_alphanumeric() || *b == b'/' || *b == b'!'))
            .map_or(bytes.len(), |len| name_start + len);
        let name = html[name_start..name_end].to_ascii_lowercase();
        let (attributes, end) = attributes(html, name_end);
        pos = end;
        match name.as_str() {
            "body" | "/head" => return None,
            "meta" => {
                if let Some(color) = meta_color(&attributes, dark) {
                    return Some(color);
                }
            }
            // Содержимое этих тегов — текст, а не разметка.
            "script" | "style" | "title" | "noscript" | "template" => {
                pos = find(bytes, pos, format!("</{name}").as_bytes())?;
            }
            _ => {}
        }
    }
    None
}

/// Первое вхождение `needle` без учёта регистра ASCII, начиная с `from`.
fn find(haystack: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
        .map(|index| from + index)
}

/// Атрибуты тега (имена в нижнем регистре) и позиция после `>`.
fn attributes(html: &str, from: usize) -> (Vec<(String, &str)>, usize) {
    let bytes = html.as_bytes();
    let mut list = Vec::new();
    let mut pos = from;
    let skip = |mut pos: usize, stop: &dyn Fn(u8) -> bool| {
        while pos < bytes.len() && !stop(bytes[pos]) {
            pos += 1;
        }
        pos
    };
    loop {
        pos = skip(pos, &|b| !(b.is_ascii_whitespace() || b == b'/'));
        if pos >= bytes.len() {
            return (list, pos);
        }
        if bytes[pos] == b'>' {
            return (list, pos + 1);
        }
        let name_end = skip(pos + 1, &|b| {
            b.is_ascii_whitespace() || matches!(b, b'=' | b'>' | b'/')
        });
        let name = html[pos..name_end].to_ascii_lowercase();
        pos = skip(name_end, &|b| !b.is_ascii_whitespace());
        let mut value = "";
        if bytes.get(pos) == Some(&b'=') {
            pos = skip(pos + 1, &|b| !b.is_ascii_whitespace());
            let start;
            match bytes.get(pos) {
                Some(&quote @ (b'"' | b'\'')) => {
                    start = pos + 1;
                    let end = skip(start, &|b| b == quote);
                    value = &html[start..end];
                    pos = (end + 1).min(bytes.len());
                }
                _ => {
                    start = pos;
                    pos = skip(pos, &|b| b.is_ascii_whitespace() || b == b'>');
                    value = &html[start..pos];
                }
            }
        }
        list.push((name, value));
    }
}

fn meta_color(attributes: &[(String, &str)], dark: bool) -> Option<String> {
    let get = |name: &str| {
        attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.trim())
    };
    if !get("name")?.eq_ignore_ascii_case("theme-color") {
        return None;
    }
    if let Some(media) = get("media").filter(|media| !media.is_empty()) {
        let media: String = media
            .to_ascii_lowercase()
            .split_whitespace()
            .collect::<String>();
        let wanted = if dark { "dark" } else { "light" };
        if media != format!("(prefers-color-scheme:{wanted})") {
            return None;
        }
    }
    parse_color(get("content")?)
}

/// Цвет CSS в виде `#rrggbb`. Понимает `#rgb[a]`, `#rrggbb[aa]`, `rgb()`, `rgba()`,
/// `white` и `black`; прозрачность отбрасывает.
fn parse_color(css: &str) -> Option<String> {
    let css = css.trim().to_ascii_lowercase();
    match css.as_str() {
        "white" => return Some("#ffffff".into()),
        "black" => return Some("#000000".into()),
        _ => {}
    }
    if let Some(hex) = css.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 | 4 => Some(format!(
                "#{}",
                hex[..3].chars().flat_map(|c| [c, c]).collect::<String>()
            )),
            6 | 8 => Some(format!("#{}", &hex[..6])),
            _ => None,
        };
    }
    let body = css
        .strip_prefix("rgba(")
        .or_else(|| css.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut channels = body
        .split([',', ' ', '/'])
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<u8>().ok());
    let (r, g, b) = (channels.next()??, channels.next()??, channels.next()??);
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(html: &str) -> Option<String> {
        from_html(html, false)
    }

    #[test]
    fn finds_theme_color() {
        for html in [
            r##"<head><meta name="theme-color" content="#0F766E"></head>"##,
            r##"<HTML><HEAD><META CONTENT='#0f766e' NAME='Theme-Color'/>"##,
            "<meta name=theme-color content=#0f766e>",
            r##"<meta charset="utf-8"><link rel="x" href="a>b"><meta name="theme-color" content="rgb(15, 118, 110)">"##,
        ] {
            assert_eq!(light(html).as_deref(), Some("#0f766e"), "{html}");
        }
    }

    #[test]
    fn respects_color_scheme() {
        let html = r##"<meta name="theme-color" media="(prefers-color-scheme: light)" content="#fff">
            <meta name="theme-color" media="(prefers-color-scheme:dark)" content="#111">"##;
        assert_eq!(from_html(html, false).as_deref(), Some("#ffffff"));
        assert_eq!(from_html(html, true).as_deref(), Some("#111111"));
    }

    #[test]
    fn ignores_scripts_comments_and_body() {
        let meta = r##"<meta name="theme-color" content="#111111">"##;
        assert_eq!(light(&format!("<script>'{meta}<body>'</script>")), None);
        assert_eq!(light(&format!("<!-- {meta} -->")), None);
        assert_eq!(light(&format!("<head></head><body>{meta}")), None);
        assert_eq!(
            light(&format!(
                "<script>'<body>'</script><title>Тест</title>{meta}"
            ))
            .as_deref(),
            Some("#111111")
        );
    }

    #[test]
    fn rejects_anything_but_colors() {
        for value in [
            "",
            "red;}",
            "#12",
            "#gggggg",
            "url(x)",
            "rgb(1,2)",
            "rgb(300,0,0)",
            "#ёё",
        ] {
            assert_eq!(parse_color(value), None, "{value}");
        }
        assert_eq!(parse_color("#abcd").as_deref(), Some("#aabbcc"));
        assert_eq!(parse_color("rgba(1 2 3 / 0.5)").as_deref(), Some("#010203"));
    }

    #[test]
    fn broken_html_does_not_panic() {
        for html in [
            "<",
            "<meta",
            "<meta name=",
            "<meta name=\"",
            "<!--",
            "<script>",
            "<мета ё=\"",
            "<a =>",
        ] {
            assert_eq!(light(html), None, "{html}");
        }
    }
}
