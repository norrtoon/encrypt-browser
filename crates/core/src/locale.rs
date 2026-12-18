//! Язык браузера из предпочитаемых языков системы (SPEC §3, «Язык»).
//!
//! Системный список (на macOS — `NSLocale.preferredLanguages`, например
//! `["ru-RU", "en-GB"]`) превращается в:
//! - локаль интерфейса Chromium (строки Chrome, подсказки, диалоги) — первая из
//!   системных, для которой есть перевод;
//! - список `Accept-Language` / `navigator.languages`.

/// Приводит BCP 47-тег системы к виду Chromium: `zh-Hans-CN` → `zh-CN`,
/// `ru_RU` → `ru-RU`, `en` → `en`. Пустой или `und` — `None`.
pub fn normalize_tag(tag: &str) -> Option<String> {
    let mut parts = tag
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        // Расширения вроде `-u-ca-gregory` дальше не нужны.
        .take_while(|part| part.len() > 1);
    let language = parts.next()?.to_ascii_lowercase();
    if language == "und" || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut script = None;
    let mut region = None;
    for part in parts {
        if part.len() == 4 && script.is_none() && region.is_none() {
            script = Some(part.to_ascii_lowercase());
        } else if region.is_none() && (part.len() == 2 || part.len() == 3) {
            region = Some(part.to_ascii_uppercase());
        }
    }
    // Китайский: письменность важнее региона.
    if language == "zh" {
        let region = match (script.as_deref(), region.as_deref()) {
            (Some("hant"), _) | (None, Some("TW" | "HK" | "MO")) => "TW",
            _ => "CN",
        };
        return Some(format!("zh-{region}"));
    }
    Some(match region {
        Some(region) => format!("{language}-{region}"),
        None => language,
    })
}

/// Локаль интерфейса Chromium: первая системная, для которой есть перевод в
/// `available` (имена вида `ru`, `en-US`, `en-GB`, `pt-BR`, `es-419`). Если ни одной
/// нет — `en-US`.
pub fn ui_locale(preferred: &[String], available: &[String]) -> String {
    let has = |name: &str| available.iter().any(|a| a.eq_ignore_ascii_case(name));
    for tag in preferred.iter().filter_map(|tag| normalize_tag(tag)) {
        let language = tag.split('-').next().unwrap_or(&tag).to_owned();
        let region = tag.split_once('-').map(|(_, region)| region);
        let candidates: Vec<String> = match (language.as_str(), region) {
            // Испанский вне Испании — латиноамериканский перевод.
            ("es", Some(region)) if region != "ES" => {
                vec![tag.clone(), "es-419".into(), "es".into()]
            }
            ("en", _) => vec![tag.clone(), "en-US".into()],
            ("pt", None) => vec!["pt-BR".into()],
            ("pt", Some(_)) => vec![tag.clone(), "pt-BR".into()],
            _ => vec![tag.clone(), language.clone()],
        };
        if let Some(found) = candidates.into_iter().find(|c| has(c)) {
            return found;
        }
    }
    "en-US".to_owned()
}

/// Список для `Accept-Language` (CEF `accept_language_list`, через запятую, без
/// пробелов и весов: веса Chromium расставляет сам). На каждый язык системы — тег с
/// регионом и затем язык без региона: `["ru-RU", "en-GB"]` → `ru-RU,ru,en-GB,en`.
/// Английский добавляется в конец запасным, как в Chrome: многие сайты не знают
/// других языков из списка.
pub fn accept_languages(preferred: &[String]) -> String {
    fn push(list: &mut Vec<String>, tag: String) {
        if !list.iter().any(|known| known.eq_ignore_ascii_case(&tag)) {
            list.push(tag);
        }
    }
    let mut list: Vec<String> = Vec::new();
    for tag in preferred.iter().filter_map(|tag| normalize_tag(tag)) {
        let language = tag.split('-').next().unwrap_or(&tag).to_owned();
        push(&mut list, tag);
        push(&mut list, language);
    }
    if !list.iter().any(|tag| tag == "en" || tag.starts_with("en-")) {
        push(&mut list, "en-US".to_owned());
        push(&mut list, "en".to_owned());
    }
    list.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normalizes_system_tags() {
        assert_eq!(normalize_tag("ru-RU").as_deref(), Some("ru-RU"));
        assert_eq!(normalize_tag("ru_ru").as_deref(), Some("ru-RU"));
        assert_eq!(normalize_tag("en").as_deref(), Some("en"));
        assert_eq!(normalize_tag("es-419").as_deref(), Some("es-419"));
        assert_eq!(normalize_tag("sr-Latn-RS").as_deref(), Some("sr-RS"));
        assert_eq!(normalize_tag("zh-Hans-CN").as_deref(), Some("zh-CN"));
        assert_eq!(normalize_tag("zh-Hant-HK").as_deref(), Some("zh-TW"));
        assert_eq!(normalize_tag("zh-HK").as_deref(), Some("zh-TW"));
        assert_eq!(normalize_tag("zh").as_deref(), Some("zh-CN"));
        assert_eq!(
            normalize_tag("de-DE-u-co-phonebk").as_deref(),
            Some("de-DE")
        );
        assert_eq!(normalize_tag(""), None);
        assert_eq!(normalize_tag("und"), None);
        assert_eq!(normalize_tag("12-34"), None);
    }

    #[test]
    fn picks_first_translated_system_language() {
        let available = s(&[
            "en-US", "en-GB", "ru", "uk", "pt-BR", "pt-PT", "es", "es-419", "zh-CN", "zh-TW",
        ]);
        assert_eq!(ui_locale(&s(&["ru-RU", "en-US"]), &available), "ru");
        assert_eq!(ui_locale(&s(&["en-GB"]), &available), "en-GB");
        assert_eq!(ui_locale(&s(&["en-AU"]), &available), "en-US");
        assert_eq!(ui_locale(&s(&["pt-PT"]), &available), "pt-PT");
        assert_eq!(ui_locale(&s(&["pt"]), &available), "pt-BR");
        assert_eq!(ui_locale(&s(&["es-MX"]), &available), "es-419");
        assert_eq!(ui_locale(&s(&["es-ES"]), &available), "es");
        assert_eq!(ui_locale(&s(&["zh-Hant-TW"]), &available), "zh-TW");
        // Перевода нет — следующий язык системы, потом en-US.
        assert_eq!(ui_locale(&s(&["xx-YY", "uk-UA"]), &available), "uk");
        assert_eq!(ui_locale(&s(&["xx"]), &available), "en-US");
        assert_eq!(ui_locale(&[], &available), "en-US");
    }

    #[test]
    fn builds_accept_language() {
        assert_eq!(
            accept_languages(&s(&["ru-RU", "en-US"])),
            "ru-RU,ru,en-US,en"
        );
        assert_eq!(
            accept_languages(&s(&["ru", "en-GB", "en-US"])),
            "ru,en-GB,en,en-US"
        );
        assert_eq!(accept_languages(&s(&["zh-Hans-CN"])), "zh-CN,zh,en-US,en");
        assert_eq!(accept_languages(&s(&["und", ""])), "en-US,en");
        assert_eq!(accept_languages(&[]), "en-US,en");
    }
}
