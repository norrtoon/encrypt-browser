//! Выбор поисковика и его хранение.

use encrypt_search::{BuiltinEngine, CustomEngine, SearchEngine, SearchSettings};

fn custom() -> SearchEngine {
    SearchEngine::Custom(CustomEngine::new("Свой", "https://s.example/?q=%s").expect("valid"))
}

#[test]
fn default_is_google_with_six_options() {
    let settings = SearchSettings::default();
    assert_eq!(settings.selected().name(), "Google");
    assert_eq!(settings.options().len(), 6);
}

#[test]
fn custom_engine_survives_choosing_builtin() {
    let mut settings = SearchSettings::default();
    settings.select(custom());
    settings.select(SearchEngine::Builtin(BuiltinEngine::Bing));
    assert_eq!(settings.selected().name(), "Bing");
    assert_eq!(settings.options().last(), Some(&custom()));
}

#[test]
fn round_trips_through_json() {
    let mut settings = SearchSettings::default();
    settings.select(custom());
    let json = serde_json::to_string(&settings).expect("serializes");
    let read: SearchSettings = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(read, settings);
}

/// Шаблон проверяется и при чтении: правка файла руками не обходит проверку.
#[test]
fn rejects_bad_template_from_storage() {
    let json = r#"{"selected":{"custom":{"name":"x","template":"http://evil.example/?q=%s"}}}"#;
    assert!(serde_json::from_str::<SearchSettings>(json).is_err());
}

#[test]
fn new_tab_query_is_encoded() {
    assert_eq!(SearchEngine::default().new_tab_query(), "engine=google");
    assert_eq!(
        custom().new_tab_query(),
        "engine=custom&name=%D0%A1%D0%B2%D0%BE%D0%B9&template=https%3A%2F%2Fs.example%2F%3Fq%3D%25s"
    );
}
