//! Настройки: хранение, применение во всех окнах и страница `encrypt://settings` со своим
//! мостом (docs/ipc.md, docs/settings.md).

use encrypt_core::OwnPage;
use encrypt_core::new_tab::{NewTabSettings, Wallpaper};
use encrypt_core::theme::{Accent, ThemeMode, ThemeSettings};
use encrypt_ipc::settings::{
    EngineInfo, SettingsCommand, SettingsEvent, SettingsPatch, SettingsSection, SettingsValues,
};
use encrypt_search::EngineId;

use super::*;

/// Настройки профиля и то, что из них применено.
#[derive(Default)]
pub(super) struct Preferences {
    pub(super) store: Option<Settings>,
    pub(super) search: SearchSettings,
    theme: ThemeSettings,
    /// `None` — вид новой вкладки ещё не сохранён: до 1.5 его помнила сама страница.
    new_tab: Option<NewTabSettings>,
    /// Цвет, который примеряют на вкладке настроек, и сама вкладка.
    preview: Option<(TabId, Accent)>,
    /// Сейчас тёмная тема (в режиме «как в системе» зависит от macOS).
    dark: bool,
}

impl Preferences {
    fn values(&self) -> SettingsValues {
        let new_tab = self.new_tab.unwrap_or_default();
        SettingsValues {
            engine: self.search.selected_id().to_string(),
            custom_engines: self
                .search
                .custom()
                .map(|(id, own)| EngineInfo {
                    id: id.to_string(),
                    name: own.name().to_owned(),
                    template: own.template().to_owned(),
                })
                .collect(),
            mode: self.theme.mode,
            palette: self.theme.palette,
            custom_accent: self.theme.custom_accent,
            site_tint: self.theme.site_tint,
            network_suggestions: self.search.network_suggestions,
            wallpaper: new_tab.wallpaper,
            show_sites: new_tab.show_sites,
        }
    }

    /// Сохранённая тема для адреса страницы.
    pub(super) fn theme_query(&self) -> String {
        self.theme.query()
    }

    /// Тема, которая сейчас на экране: с примеряемым цветом.
    fn shown_theme(&self) -> ThemeSettings {
        let mut theme = self.theme;
        if let Some((_, color)) = self.preview {
            theme.custom_accent = Some(color);
        }
        theme
    }

    fn apply_patch(&mut self, patch: SettingsPatch) {
        let theme = &mut self.theme;
        theme.mode = patch.mode.unwrap_or(theme.mode);
        theme.palette = patch.palette.unwrap_or(theme.palette);
        theme.custom_accent = patch.custom_accent.unwrap_or(theme.custom_accent);
        theme.site_tint = patch.site_tint.unwrap_or(theme.site_tint);
        // Свою картинку здесь выбрать нельзя: ядро не знает, есть ли она у страницы.
        let wallpaper = patch.wallpaper.filter(|id| *id != Wallpaper::Custom);
        if wallpaper.is_some() || patch.show_sites.is_some() {
            let new_tab = self.new_tab.get_or_insert_default();
            new_tab.wallpaper = wallpaper.unwrap_or(new_tab.wallpaper);
            new_tab.show_sites = patch.show_sites.unwrap_or(new_tab.show_sites);
        }
        if let Some(enabled) = patch.network_suggestions {
            self.search.network_suggestions = enabled;
        }
        if let Some(id) = patch.engine.as_deref().and_then(EngineId::parse) {
            self.search.select(id);
        }
    }

    /// Значения по умолчанию. Свои поисковики остаются.
    fn reset(&mut self) {
        self.theme = ThemeSettings::default();
        self.new_tab = Some(NewTabSettings::default());
        self.search.network_suggestions = false;
        self.search.select(EngineId::default());
    }
}

/// Читает настройки профиля при запуске.
pub(super) fn load(store: Settings) -> Preferences {
    Preferences {
        search: store.get(SearchSettings::KEY).unwrap_or_default(),
        theme: store.get(ThemeSettings::KEY).unwrap_or_default(),
        new_tab: store.get(NewTabSettings::KEY),
        store: Some(store),
        ..Default::default()
    }
}

/// Меняет настройки, применяет их во всех окнах и сохраняет.
fn change<T>(change: impl FnOnce(&mut Preferences) -> T) -> T {
    let (result, search, theme, mode, shown, new_tab) = {
        let prefs = &mut state().prefs;
        let before = (prefs.search.clone(), prefs.theme, prefs.new_tab);
        let shown = prefs.shown_theme();
        let result = change(prefs);
        prefs.preview = None;
        (
            result,
            prefs.search != before.0,
            prefs.theme != before.1,
            prefs.theme.mode != before.1.mode,
            prefs.theme != shown,
            prefs.new_tab != before.2,
        )
    };
    if mode {
        apply_mode();
    }
    if shown {
        push_theme();
    }
    if theme {
        paint_windows();
    }
    if search {
        suggest::cancel_network();
    }
    if search || theme || new_tab {
        refresh_new_tabs();
        push_values();
    }
    // Запись на диск — после того, как всё показано.
    let prefs = &mut state().prefs;
    let Some(store) = &mut prefs.store else {
        return result;
    };
    let mut saved = Vec::new();
    if search {
        saved.push(store.set(SearchSettings::KEY, &prefs.search));
    }
    if theme {
        saved.push(store.set(ThemeSettings::KEY, &prefs.theme));
    }
    if let (true, Some(new_tab)) = (new_tab, &prefs.new_tab) {
        saved.push(store.set(NewTabSettings::KEY, new_tab));
    }
    for err in saved.into_iter().filter_map(Result::err) {
        eprintln!("[encrypt] settings: cannot save: {err}");
    }
    result
}

// ---------------------------------------------------------------------------
// Тема

/// Фон интерфейса в нынешней теме (ARGB): им закрашено всё, что ещё не нарисовано.
pub(super) fn background() -> u32 {
    let prefs = &state().prefs;
    prefs.theme.background(prefs.dark)
}

/// Тема, которая сейчас на экране.
pub(super) fn shown_theme() -> ThemeSettings {
    state().prefs.shown_theme()
}

pub(super) fn is_dark() -> bool {
    state().prefs.dark
}

/// Применяет режим ко всему приложению: меню, диалогам и `prefers-color-scheme` сайтов.
/// Вызывается и при запуске, до первого окна.
pub(super) fn apply_mode() {
    let mode = state().prefs.theme.mode;
    macos::set_dark_mode(match mode {
        ThemeMode::Dark => Some(true),
        ThemeMode::Light => Some(false),
        ThemeMode::System => None,
    });
    appearance_changed();
}

/// Сменился вид приложения: режим в настройках или тема macOS. Страницы узнают об этом
/// сами (`prefers-color-scheme`), здесь — то, что рисует ядро.
pub(super) fn appearance_changed() {
    let changed = {
        let prefs = &mut state().prefs;
        let dark = prefs.theme.mode.is_dark(macos::is_dark_mode());
        std::mem::replace(&mut prefs.dark, dark) != dark
    };
    if changed {
        paint_windows();
        read_site_colors();
    }
}

/// Красит окно или вьюшку в фон темы. CEF сбрасывает его при каждой смене темы и когда
/// вьюшка встаёт в окно, поэтому вызывается из `on_theme_changed`.
pub(super) fn paint(view: Option<&mut View>) {
    if let Some(view) = view {
        view.set_background_color(background());
    }
}

/// Перекрашивает открытые окна и вкладки: сменился режим или палитра.
fn paint_windows() {
    let views: Vec<View> = {
        let state = state();
        let windows = state.windows.iter();
        windows
            .flat_map(|window| {
                let tabs = window.tabs.iter().map(|tab| View::from(&tab.view));
                window
                    .window
                    .iter()
                    .map(View::from)
                    .chain(window.content.iter().map(View::from))
                    .chain(tabs)
            })
            .collect()
    };
    for mut view in views {
        paint(Some(&mut view));
    }
}

/// Адрес интерфейса с темой: первый кадр сразу в нужных цветах.
pub(super) fn ui_url() -> String {
    let state = state();
    format!("{}?{}", state.ui_url, state.prefs.theme.query())
}

/// Интерфейс загрузился. Если тему успели сменить, в его адресе прежняя.
pub(super) fn ui_loaded(window: WindowId, url: &str) {
    let theme = state().prefs.shown_theme();
    if url.split_once('?').map(|(_, query)| query) != Some(theme.query().as_str()) {
        send_to_ui(window, &Event::ThemeChanged { theme });
    }
}

/// Сообщает тему интерфейсу всех окон.
fn push_theme() {
    let (theme, windows) = {
        let state = state();
        let windows: Vec<WindowId> = state.windows.iter().map(|window| window.id).collect();
        (state.prefs.shown_theme(), windows)
    };
    for window in windows {
        send_to_ui(window, &Event::ThemeChanged { theme });
    }
    history::push_theme(theme);
}

/// Вкладку настроек закрыли, не закончив выбирать цвет: возвращаем сохранённый.
pub(super) fn settings_closed(tab: TabId) {
    let previewed = state()
        .prefs
        .preview
        .take_if(|(id, _)| *id == tab)
        .is_some();
    if previewed {
        push_theme();
    }
}

// ---------------------------------------------------------------------------
// Поисковик и новая вкладка

/// Названия поисковиков для меню.
pub fn search_engine_names() -> Vec<String> {
    let options = state().prefs.search.options();
    options.into_iter().map(|(_, name)| name).collect()
}

/// Номер выбранного поисковика в [`search_engine_names`].
pub fn selected_search_engine() -> Option<usize> {
    let search = &state().prefs.search;
    let selected = search.selected_id();
    search.options().iter().position(|(id, _)| *id == selected)
}

/// Выбор в меню.
pub fn select_search_engine(index: usize) {
    let id = state().prefs.search.options().get(index).map(|(id, _)| *id);
    if let Some(id) = id {
        change(|prefs| prefs.search.select(id));
    }
}

/// Адрес страницы новой вкладки: моста у неё нет, поисковик, вид и тема — в параметрах.
pub(super) fn new_tab_url() -> String {
    let prefs = &state().prefs;
    let mut url = format!(
        "{NEW_TAB_URL}?{}&{}",
        prefs.search.selected().new_tab_query(),
        prefs.theme.query()
    );
    if let Some(new_tab) = &prefs.new_tab {
        url.push('&');
        url.push_str(&new_tab.query());
    }
    url
}

/// Во вкладке открылась страница новой вкладки `url`.
pub(super) fn new_tab_opened(tab: TabId, url: &str) {
    let known = state().prefs.new_tab.is_some();
    match NewTabSettings::from_url(url) {
        // Страница сообщила выбор, сохранённый у неё до 1.5.
        Some(view) if !known => change(|prefs| prefs.new_tab = Some(view)),
        // «Назад» на новую вкладку: в её адресе прежние настройки.
        _ if url != new_tab_url() => {
            let page = state()
                .window_of(tab)
                .and_then(|window| window.browser(tab));
            refresh_new_tab_pages(page);
        }
        _ => {}
    }
}

/// Передаёт настройки открытым новым вкладкам.
fn refresh_new_tabs() {
    let pages: Vec<Browser> = {
        let state = state();
        state
            .windows
            .iter()
            .flat_map(|window| {
                window
                    .strip
                    .tabs()
                    .iter()
                    .filter(|tab| is_new_tab_url(&tab.url))
                    .filter_map(|tab| window.browser(tab.id))
            })
            .collect()
    };
    refresh_new_tab_pages(pages);
}

fn refresh_new_tab_pages(pages: impl IntoIterator<Item = Browser>) {
    // Меняем адрес без перезагрузки, чтобы не стереть набранное. В адресе только символы
    // `encodeURIComponent`, кавычек среди них нет. Проверка origin — на случай, если
    // вкладка как раз ушла на сайт.
    let url = new_tab_url();
    let code = format!(
        "if (location.origin === 'encrypt://newtab' && location.href !== new URL(\"{url}\").href) {{ \
           history.replaceState(null, '', \"{url}\"); \
           dispatchEvent(new PopStateEvent('popstate')) }}"
    );
    for page in pages {
        if let Some(frame) = page.main_frame() {
            frame.execute_java_script(
                Some(&CefString::from(code.as_str())),
                Some(&CefString::from(NEW_TAB_URL)),
                0,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Страница настроек

/// Адрес страницы настроек с темой и разделом.
pub(super) fn settings_url(section: Option<SettingsSection>) -> String {
    let mut url = pages::themed_url(OwnPage::Settings);
    if let Some(section) = section {
        url.push_str("&section=");
        url.push_str(section.id());
    }
    url
}

/// Раздел из адреса страницы настроек.
pub(super) fn section_of(url: &str) -> Option<SettingsSection> {
    url.split_once('?')?
        .1
        .split('&')
        .find_map(|pair| pair.strip_prefix("section="))
        .and_then(SettingsSection::from_id)
}

/// Показывает настройки в окне, сразу в нужном разделе.
pub(super) fn show_section(window: WindowId, section: Option<SettingsSection>) {
    let open = pages::open_tab(window, OwnPage::Settings);
    if let (Some(tab), Some(section)) = (open, section) {
        if with_view(tab, |_| ()).is_none() {
            // Восстановленная вкладка ещё не загружена: раздел она прочтёт из адреса.
            update_tab(tab, |tab| tab.url = settings_url(Some(section)));
        } else {
            send_to_settings(tab, &SettingsEvent::OpenSection { section });
        }
    }
    pages::show(window, OwnPage::Settings, &settings_url(section));
}

/// Шестерёнка новой вкладки: её страница переходит на адрес настроек, а ядро вместо
/// перехода открывает их вкладкой. `browser` — откуда переход, `url` — куда. Со страниц
/// сайтов так не открыть: главный фрейм должен показывать новую вкладку.
pub(super) fn opened_from_new_tab(
    tab: Option<TabId>,
    browser: Option<&Browser>,
    url: &str,
) -> bool {
    let from_new_tab = browser
        .and_then(|browser| browser.main_frame())
        .is_some_and(|frame| is_new_tab_url(&CefString::from(&frame.url()).to_string()));
    let window = tab.and_then(|tab| state().window_of(tab).map(|window| window.id));
    let (true, true, Some(window)) = (
        OwnPage::of(url) == Some(OwnPage::Settings),
        from_new_tab,
        window,
    ) else {
        return false;
    };
    // Не изнутри обработчика перехода: там вкладки менять рано.
    let mut task = ShowSettingsTask::new(window.0, section_of(url));
    post_task(ThreadId::UI, Some(&mut task));
    true
}

wrap_task! {
    struct ShowSettingsTask {
        window: u64,
        section: Option<SettingsSection>,
    }

    impl Task {
        fn execute(&self) {
            show_section(WindowId(self.window), self.section);
        }
    }
}

/// Отправляет событие странице настроек.
fn send_to_settings(tab: TabId, event: &SettingsEvent) {
    pages::send(tab, OwnPage::Settings, "__encryptSettings", &event.encode());
}

/// Отправляет значения одной странице настроек: она загрузилась.
pub(super) fn push_values_to(tab: TabId) {
    let values = state().prefs.values();
    send_to_settings(tab, &SettingsEvent::Values { values });
    push_sites_to(tab);
}
fn push_sites_to(tab: TabId) {
    send_to_settings(
        tab,
        &SettingsEvent::Sites {
            sites: media::sites(),
        },
    );
}
pub(super) fn push_sites() {
    for tab in pages::tabs(OwnPage::Settings) {
        push_sites_to(tab);
    }
}

/// Отправляет значения всем открытым страницам настроек.
fn push_values() {
    for tab in pages::tabs(OwnPage::Settings) {
        push_values_to(tab);
    }
}

pub(super) fn message_received(tab: TabId, json: &str) {
    match SettingsCommand::decode(json) {
        Ok(command) => handle_settings_command(tab, command),
        Err(err) => eprintln!("[encrypt] ipc: settings: {err}"),
    }
}

fn handle_settings_command(tab: TabId, command: SettingsCommand) {
    match command {
        SettingsCommand::ForgetSite { host } => media::forget(&host),
        SettingsCommand::SetPermission { host, kind, value } => media::set_rule(host, kind, value),
        SettingsCommand::Change { patch } => change(|prefs| prefs.apply_patch(patch)),
        SettingsCommand::PreviewAccent { color } => {
            state().prefs.preview = Some((tab, color));
            push_theme();
        }
        SettingsCommand::SaveEngine {
            request,
            id,
            name,
            template,
        } => {
            // Неизвестный номер не должен превратиться в новый поисковик.
            let id = id.map(|id| EngineId::parse(&id).unwrap_or(EngineId::Custom(0)));
            let error = change(|prefs| prefs.search.save(id, &name, &template))
                .err()
                .map(|err| err.to_string());
            send_to_settings(tab, &SettingsEvent::EngineSaved { request, error });
        }
        SettingsCommand::DeleteEngine { id } => {
            if let Some(id) = EngineId::parse(&id) {
                change(|prefs| prefs.search.delete(id));
            }
        }
        SettingsCommand::Reset => change(Preferences::reset),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_changes_only_its_fields() {
        let mut prefs = Preferences::default();
        prefs.apply_patch(SettingsPatch {
            mode: Some(ThemeMode::Light),
            engine: Some("yandex".into()),
            ..Default::default()
        });
        assert_eq!(prefs.theme.mode, ThemeMode::Light);
        assert_eq!(prefs.search.selected().name(), "Яндекс");
        // Вид новой вкладки не трогали: прежний выбор страницы ещё может прийти.
        assert_eq!(prefs.new_tab, None);
        prefs.apply_patch(SettingsPatch {
            wallpaper: Some(Wallpaper::Dusk),
            engine: Some("own5".into()),
            ..Default::default()
        });
        assert_eq!(prefs.search.selected().name(), "Яндекс");
        assert_eq!(
            prefs.new_tab.map(|new_tab| new_tab.wallpaper),
            Some(Wallpaper::Dusk)
        );
        prefs.apply_patch(SettingsPatch {
            wallpaper: Some(Wallpaper::Custom),
            ..Default::default()
        });
        assert_eq!(
            prefs.new_tab.map(|new_tab| new_tab.wallpaper),
            Some(Wallpaper::Dusk)
        );
    }

    #[test]
    fn reset_keeps_custom_engines() {
        let mut prefs = Preferences::default();
        let own = prefs.search.save(None, "Свой", "https://s.example/?q=%s");
        prefs.search.select(own.expect("valid"));
        prefs.theme.mode = ThemeMode::System;
        prefs.reset();
        assert_eq!(prefs.theme, ThemeSettings::default());
        assert_eq!(prefs.search.selected_id(), EngineId::default());
        assert_eq!(prefs.search.custom().count(), 1);
    }

    #[test]
    fn section_is_read_from_the_address() {
        let section = Some(SettingsSection::NewTab);
        assert_eq!(section_of("encrypt://settings/?section=newtab"), section);
        assert_eq!(section_of("encrypt://settings/?section=evil"), None);
        assert_eq!(section_of("encrypt://settings/"), None);
    }
}
