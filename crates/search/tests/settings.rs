//! Выбор поисковика, свои поисковики и их хранение.

use encrypt_search::{
    BuiltinEngine, CustomEngine, EngineId, SaveError, SearchEngine, SearchSettings, TemplateError,
};

const TEMPLATE: &str = "https://s.example/?q=%s";
const BING: EngineId = EngineId::Builtin(BuiltinEngine::Bing);

fn read(json: &str) -> SearchSettings {
    serde_json::from_str(json).expect("deserializes")
}

fn names(settings: &SearchSettings) -> Vec<String> {
    settings
        .custom()
        .map(|(_, own)| own.name().to_owned())
        .collect()
}

#[test]
fn default_is_google_with_six_options() {
    let settings = SearchSettings::default();
    assert_eq!(settings.selected().name(), "Google");
    assert_eq!(settings.options().len(), 6);
}

#[test]
fn custom_engines_survive_choosing_builtin() {
    let mut settings = SearchSettings::default();
    let first = settings.save(None, "Первый", TEMPLATE).expect("valid");
    let second = settings.save(None, "Второй", TEMPLATE).expect("valid");
    assert_ne!(first, second);
    assert!(settings.select(second));
    assert_eq!(settings.selected().name(), "Второй");
    assert!(settings.select(BING));
    assert_eq!(settings.selected().name(), "Bing");
    let options = settings.options();
    assert_eq!(options.len(), 8);
    assert_eq!(options[7], (second, "Второй".to_owned()));
}

#[test]
fn edits_and_deletes_custom_engines() {
    let mut settings = SearchSettings::default();
    let id = settings.save(None, "Свой", TEMPLATE).expect("valid");
    settings.select(id);
    let edited = settings.save(Some(id), "Новый", "https://n.example/?q=%s");
    assert_eq!(edited, Ok(id));
    assert_eq!(settings.selected().template(), "https://n.example/?q=%s");
    // Удалён выбранный — выбирается Google; его номер больше никому не достаётся.
    settings.delete(id);
    assert_eq!(settings.selected_id(), EngineId::default());
    assert_ne!(settings.save(None, "Ещё", TEMPLATE), Ok(id));
    assert_eq!(
        settings.save(Some(id), "Свой", TEMPLATE),
        Err(SaveError::NotFound)
    );
    assert!(!settings.select(id));
}

#[test]
fn bad_engine_is_not_saved() {
    let mut settings = SearchSettings::default();
    let before = settings.clone();
    assert_eq!(
        settings.save(None, "x", "http://evil.example/?q=%s"),
        Err(SaveError::Template(TemplateError::InsecureScheme))
    );
    let builtin = settings.save(Some(BING), "x", TEMPLATE);
    assert_eq!(builtin, Err(SaveError::NotFound));
    settings.delete(BING);
    assert_eq!(settings, before);
}

#[test]
fn round_trips_through_json() {
    let mut settings = SearchSettings::default();
    let id = settings.save(None, "Свой", TEMPLATE).expect("valid");
    settings.select(id);
    let json = serde_json::to_string(&settings).expect("serializes");
    assert_eq!(
        json,
        r#"{"selected":"own1","custom":[{"id":"own1","name":"Свой","template":"https://s.example/?q=%s"}],"nextId":2}"#
    );
    assert_eq!(read(&json), settings);
}

/// Файлы до 1.5: один свой поисковик, выбранный или нет.
#[test]
fn reads_old_format() {
    let own = r#"{"name":"Свой","template":"https://s.example/?q=%s"}"#;
    let settings = read(&format!(
        r#"{{"selected":{{"custom":{own}}},"custom":{own}}}"#
    ));
    assert_eq!(settings.selected().name(), "Свой");
    assert_eq!(names(&settings), ["Свой"]);

    let settings = read(&format!(
        r#"{{"selected":{{"builtin":"yandex"}},"custom":{own}}}"#
    ));
    assert_eq!(settings.selected().name(), "Яндекс");
    assert_eq!(names(&settings), ["Свой"]);

    let settings = read(r#"{"selected":{"builtin":"bing"},"custom":null}"#);
    assert_eq!(settings.selected_id(), BING);
    assert!(names(&settings).is_empty());
}

/// Шаблон проверяется и при чтении: правка файла руками не обходит проверку и не стирает
/// остальные поисковики.
#[test]
fn skips_bad_entries_from_storage() {
    let settings = read(
        r#"{"selected":"own1","custom":[
            {"id":"own1","name":"x","template":"http://evil.example/?q=%s"},
            {"id":"google","name":"x","template":"https://evil.example/?q=%s"},
            {"id":"own7","name":"Годный","template":"https://s.example/?q=%s"},
            {"id":"own7","name":"Двойник","template":"https://s.example/?q=%s"}]}"#,
    );
    assert_eq!(settings.selected().name(), "Google");
    assert_eq!(names(&settings), ["Годный"]);
    let next = settings.clone().save(None, "Новый", TEMPLATE);
    assert_eq!(next, Ok(EngineId::Custom(8)));
    let old = r#"{"selected":{"custom":{"name":"x","template":"http://evil.example/?q=%s"}}}"#;
    assert_eq!(read(old), SearchSettings::default());
}

#[test]
fn parses_ids() {
    assert_eq!(EngineId::parse("bing"), Some(BING));
    assert_eq!(EngineId::parse("own12"), Some(EngineId::Custom(12)));
    for bad in ["", "own", "own-1", "own+1", "altavista", "own99999999999"] {
        assert_eq!(EngineId::parse(bad), None, "{bad}");
    }
}

#[test]
fn new_tab_query_is_encoded() {
    assert_eq!(SearchEngine::default().new_tab_query(), "engine=google");
    let custom = SearchEngine::Custom(CustomEngine::new("Свой", TEMPLATE).expect("valid"));
    assert_eq!(
        custom.new_tab_query(),
        "engine=custom&name=%D0%A1%D0%B2%D0%BE%D0%B9&template=https%3A%2F%2Fs.example%2F%3Fq%3D%25s"
    );
}

#[test]
fn network_suggestions_require_opt_in() {
    let mut settings = read(r#"{"selected":"google"}"#);
    assert!(!settings.network_suggestions);
    settings.network_suggestions = true;
    assert!(read(&serde_json::to_string(&settings).expect("settings")).network_suggestions);
}
