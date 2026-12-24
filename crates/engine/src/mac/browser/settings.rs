//! Настройки: хранение, применение во всех окнах и страница `encrypt://settings` со своим
//! мостом (docs/ipc.md, docs/settings.md).

use encrypt_core::new_tab::{NewTabSettings, Wallpaper};
use encrypt_core::theme::{Accent, ThemeMode, ThemeSettings};
use encrypt_core::{SETTINGS_URL, is_settings_url};
use encrypt_ipc::settings::{
    EngineInfo, SETTINGS_MESSAGE, SettingsCommand, SettingsEvent, SettingsPatch, SettingsSection,
    SettingsValues,
};
use encrypt_search::EngineId;

use super::*;

/// Настройки профиля и то, что из них применено.
#[derive(Default)]
pub(super) struct Preferences {
    store: Option<Settings>,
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
            wallpaper: new_tab.wallpaper,
            show_sites: new_tab.show_sites,
        }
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
        if let Some(id) = patch.engine.as_deref().and_then(EngineId::parse) {
            self.search.select(id);
        }
    }

    /// Значения по умолчанию. Свои поисковики остаются.
    fn reset(&mut self) {
        self.theme = ThemeSettings::default();
        self.new_tab = Some(NewTabSettings::default());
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
                window.window.iter().map(View::from).chain(tabs)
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
    let mut url = format!("{SETTINGS_URL}?{}", state().prefs.theme.query());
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

/// Открывает настройки в последнем активном окне (Cmd+, и пункт меню).
pub fn open_settings() {
    let window = state().recent_window().map(|window| window.id);
    match window {
        Some(window) => {
            show_settings(window, None);
            raise_window(window);
        }
        // Остались только всплывающие окна сайтов.
        None => {
            open_window(vec![tab_to_open(Some(&settings_url(None)))], 0, None);
        }
    }
}

/// Показывает настройки в окне: переходит на открытую вкладку или открывает новую.
pub(super) fn show_settings(window: WindowId, section: Option<SettingsSection>) {
    let open = state().window(window).and_then(|window| {
        let mut tabs = window.strip.tabs().iter();
        tabs.find(|tab| is_settings_url(&tab.url)).map(|tab| tab.id)
    });
    match open {
        Some(tab) => {
            // Восстановленная вкладка ещё не загружена: раздел она прочтёт из адреса.
            let is_loaded = with_view(tab, |_| ()).is_some();
            if section.is_some() && !is_loaded {
                let url = settings_url(section);
                update_tab(tab, |tab| tab.url = url);
            }
            activate_tab(tab, true);
            if let Some(section) = section {
                send_to_settings(tab, &SettingsEvent::OpenSection { section });
            }
        }
        None => {
            let tab = tab_to_open(Some(&settings_url(section)));
            add_tab(window, tab, Insert::End, true);
        }
    }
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
    let (true, true, Some(window)) = (is_settings_url(url), from_new_tab, window) else {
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
            show_settings(WindowId(self.window), self.section);
        }
    }
}

/// Отправляет событие странице настроек.
fn send_to_settings(tab: TabId, event: &SettingsEvent) {
    let browser = state()
        .window_of(tab)
        .and_then(|window| window.browser(tab));
    let Some(frame) = browser.and_then(|browser| browser.main_frame()) else {
        return;
    };
    if !is_settings_url(&CefString::from(&frame.url()).to_string()) {
        return;
    }
    let code = format!(
        "window.__encryptSettings && window.__encryptSettings({})",
        event.encode()
    );
    frame.execute_java_script(
        Some(&CefString::from(code.as_str())),
        Some(&CefString::from(SETTINGS_URL)),
        0,
    );
}

/// Отправляет значения одной странице настроек: она загрузилась.
fn push_values_to(tab: TabId) {
    let values = state().prefs.values();
    send_to_settings(tab, &SettingsEvent::Values { values });
}

/// Отправляет значения всем открытым страницам настроек.
fn push_values() {
    let tabs: Vec<TabId> = state()
        .windows
        .iter()
        .flat_map(|window| window.strip.tabs())
        .filter(|tab| is_settings_url(&tab.url))
        .map(|tab| tab.id)
        .collect();
    for tab in tabs {
        push_values_to(tab);
    }
}

fn handle_settings_command(tab: TabId, command: SettingsCommand) {
    match command {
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

wrap_client! {
    // Client вкладки настроек `tab`: в отличие от `SiteClient`, принимает команды, но
    // только настроек и только со страницы `encrypt://settings`.
    pub(super) struct SettingsClient {
        tab: u64,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(SiteDisplayHandler::new(self.tab))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(SiteLifeSpanHandler::new(self.tab))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(SettingsLoadHandler::new(self.tab, SiteLoadHandler::new(self.tab)))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(SettingsRequestHandler::new())
        }

        fn input_handler(&self) -> Option<InputHandler> {
            Some(KeyHandler::new())
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(UiContextMenuHandler::new())
        }

        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let (Some(browser), Some(frame), Some(message)) = (browser, frame, message) else {
                return 0;
            };
            if source_process != ProcessId::RENDERER
                || CefString::from(&message.name()).to_string() != SETTINGS_MESSAGE
            {
                return 0;
            }
            // Как у `UiClient`: отправитель — именно эта вкладка, её главный фрейм и
            // страница настроек.
            let tab = TabId(self.tab);
            let expected = state().window_of(tab).and_then(|window| window.browser(tab));
            let url = CefString::from(&frame.url()).to_string();
            if !same(browser, expected.as_ref()) || frame.is_main() == 0 || !is_settings_url(&url) {
                eprintln!("[encrypt] ipc: rejected settings message from {url:?}");
                return 1;
            }
            let json = message
                .argument_list()
                .map(|args| CefString::from(&args.string(0)).to_string())
                .unwrap_or_default();
            match SettingsCommand::decode(&json) {
                Ok(command) => handle_settings_command(tab, command),
                Err(err) => eprintln!("[encrypt] ipc: settings: {err}"),
            }
            1
        }
    }
}

wrap_load_handler! {
    struct SettingsLoadHandler {
        tab: u64,
        // Состояние загрузки — как у вкладки сайта.
        site: LoadHandler,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            self.site.on_loading_state_change(browser, is_loading, can_go_back, can_go_forward);
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            if frame.is_some_and(|frame| frame.is_main() != 0) {
                push_values_to(TabId(self.tab));
            }
        }
    }
}

/// Куда может перейти вкладка настроек: только на саму страницу настроек. Сайт в ней
/// получил бы браузер, чьи команды ядро принимает.
fn is_allowed_settings_url(url: &str, main_frame: bool, is_redirect: bool) -> bool {
    is_settings_url(url) && main_frame && !is_redirect
}

wrap_request_handler! {
    struct SettingsRequestHandler;

    impl RequestHandler {
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            // Ссылок на странице нет.
            1
        }

        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            is_redirect: i32,
        ) -> i32 {
            let url = request
                .map(|request| CefString::from(&request.url()).to_string())
                .unwrap_or_default();
            let main_frame = frame.is_some_and(|frame| frame.is_main() != 0);
            let allowed = is_allowed_settings_url(&url, main_frame, is_redirect != 0);
            if !allowed {
                eprintln!("[encrypt] settings: blocked navigation to {url:?}");
            }
            i32::from(!allowed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_tab_never_leaves_its_page() {
        assert!(is_allowed_settings_url(
            "encrypt://settings/?x",
            true,
            false
        ));
        assert!(!is_allowed_settings_url(
            "encrypt://settings/",
            false,
            false
        ));
        assert!(!is_allowed_settings_url("encrypt://settings/", true, true));
        for url in [
            "https://example.com/",
            "about:blank",
            "data:text/html,x",
            "javascript:alert(1)",
            "encrypt://settings.evil/",
            "encrypt://settingsx/",
            "encrypt://newtab/",
            "encrypt://ui/",
        ] {
            assert!(!is_allowed_settings_url(url, true, false), "allowed {url}");
        }
    }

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
