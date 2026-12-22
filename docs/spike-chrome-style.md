# Прототип Chrome style и расширений (задание 0.4)

> **Решение (22.12.2026):** Chrome-расширений в планах нет, вкладки пользователя — Alloy ([tabs.md](tabs.md), SPEC §3). Рекомендация ниже («вкладки — Chrome style») относится к одной вкладке на окно и не принята: несколько Chrome-style вьюшек в одном окне невозможны. Код прототипа остался в ветке `spike/chrome-style`, в `main` перенесён только отчёт.

Дата: 18.12.2026. CEF 158.0.7 (Chromium 158.0.8127.108), crate `cef` 158.1.1, macOS 15 (Darwin 24.6).
Код прототипа — ветка `spike/chrome-style`, коммит «Add Chrome style and extensions prototype switches». Прототип собран от `b0b377a`, то есть до того, как в `main` появились полоса интерфейса и вкладки (задания 0.3 и 1.1). Выводы на эти изменения не завязаны.

## Коротко

| # | Вопрос | Ответ |
|---|---|---|
| 1 | Окно Chrome style из cef-rs | **Да** |
| 2а | Распакованное расширение | **Да** (`--load-extension`, «Load unpacked» в `chrome://extensions`) |
| 2б | `.crx` | **Нет** простого пути: Chrome считает файл опасной загрузкой, перетаскивание не установило |
| 2в | Chrome Web Store | **Да** (задание 0.4b): установка, диалог прав, сохранение после перезапуска и автообновление работают без смены брендинга. Остаётся только баннер «Switch to Chrome» |
| 3 | uBOL Lite, Bitwarden, простое с popup | **Работают**: блокировка, контент-скрипты, popup, бейдж. Автозаполнение Bitwarden не проверялось (нужен аккаунт) |
| 4 | Свой UI вместо панели Chrome и работающие расширения | **Частично**: свой UI в одном окне с вкладкой Chrome работает, но кнопки расширений и popup живут **только в тулбаре Chrome**. API, чтобы вывести иконки в свой UI, нет |
| 5 | Chrome style и Alloy off-screen в одном приложении | **Да** |
| 6 | Производительность | Chrome style без тулбара ≈ Alloy. Тулбар: +65 МБ. Каждое тяжёлое расширение: сотни мс к старту и +100–200 МБ. Размер приложения тот же |

**Рекомендация:** вкладки пользователя — **Chrome style без тулбара** (`ChromeToolbarType::NONE`), интерфейс — свой, в Alloy-вьюшках того же окна. Так `main` уже и сделан. Поддержку расширений в v2 считать **ограниченной и рискованной**: популярные расширения в движке работают, но без своего тулбара Chrome у них нет кнопки и popup, зато ставить их из Web Store можно. Подробнее — в разделе «Рекомендация».

## Как проверял

- Переключатели в `crates/engine/src/mac/browser.rs` через переменные окружения:
  - `ENCRYPT_STYLE=chrome|alloy` — стиль окна и вкладки;
  - `ENCRYPT_TOOLBAR=none|normal|location` — тулбар Chrome;
  - `ENCRYPT_UI_STRIP=1` — своя полоска-заглушка (Alloy BrowserView 44 pt) над вкладкой Chrome;
  - `ENCRYPT_OSR=1` — дополнительно фоновый windowless-браузер;
  - `ENCRYPT_PROFILE_DIR` — отдельный профиль;
  - `ENCRYPT_BUNDLE_ID` в `scripts/build-app.sh` — отдельный bundle id `app.encrypt.browser.spike`.
- Проверки по CDP (порт 9444, домены `Target`, `Runtime`, `Network`, `Extensions`) и скриншоты окон своего процесса.
- Расширения — только официальные сборки:
  - uBlock Origin Lite 2026.1214.1444 из [uBlockOrigin/uBOL-home releases](https://github.com/uBlockOrigin/uBOL-home/releases), а также официальный `.crx` с `clients2.google.com`;
  - Bitwarden 2026.11.2 из [bitwarden/clients releases](https://github.com/bitwarden/clients/releases);
  - своё минимальное MV3-расширение: popup, service worker, `contextMenus`, бейдж, `storage`, контент-скрипт.
- Замеры — release-сборка, свежий профиль, 1 прогрев и 3 замера на вариант, локальная страница.

## 1. Окно Chrome style

Создаётся обычным путём CEF Views (`browser_view_create` + `window_create_top_level`, `RuntimeStyle::CHROME`). В CDP видны признаки Chrome style:
- служебные `browser_ui` (`chrome://omnibox-popup.top-chrome`);
- встроенное компонентное расширение;
- работает `chrome://extensions`.

## 2. Установка расширений

**(а) Распакованные — да.**
- `--load-extension=<папка1>,<папка2>` надёжно грузит расширения при каждом запуске. В Google Chrome 137+ этот флаг отключён, в CEF 158 он работает.
- `chrome://extensions` работает полностью: режим разработчика, «Load unpacked», «Pack extension», «Update». Установленное через «Load unpacked» сохраняется в профиле.
- CDP `Extensions.loadUnpacked` (нужен флаг `--enable-unsafe-extension-debugging`) ставит расширение только до перезапуска. Годится для тестов, не для продукта.
- Режим разработчика теряется, если процесс убить до записи prefs. При обычном выходе он сохраняется.

**(б) `.crx` — не получилось.**
- Переход по ссылке на `.crx` (сервер отдаёт `application/x-chrome-extension`) Chrome считает опасной загрузкой: остаётся неподтверждённый файл, установки нет.
- Перетаскивание `.crx` на `chrome://extensions` в режиме разработчика не установило расширение: ни через CDP-эмуляцию drag-and-drop, ни при ручной проверке пользователем (диалог «Add» был, расширение не появилось).
- В Chromium установка `.crx` вне Web Store для обычных профилей давно ограничена политикой. Свой путь — распаковать `.crx` и ставить как распакованное.

**(в) Chrome Web Store — да.** Подробно — в разделе «Chrome Web Store и брендинг» ниже. Первоначальный вывод 0.4 («кнопка неактивна, магазин блокирует по brands») оказался **ошибочным**: баннер «Switch to Chrome» только уговаривает, установку он не блокирует.

## 3. Работа типовых расширений

| Что | Простое (своё) | uBlock Origin Lite | Bitwarden |
|---|---|---|---|
| Service worker стартует | да | да | да |
| Контент-скрипт на странице | да | да | да |
| Popup открывается и работает | да (JS, `storage`) | да («filtering mode optimal») | да (онбординг) |
| Бейдж / иконка в меню расширений | да | да (закреплена) | да |
| Блокировка рекламы | — | да: `pagead2.googlesyndication.com`, `securepubads.g.doubleclick.net` → `net::ERR_BLOCKED_BY_CLIENT` | — |

- Bitwarden при установке сам открывает вкладку `bitwarden.com/browser-start` — в **нативном окне Chrome** (см. п. 4). Автозаполнение не проверял: нужен аккаунт.
- Контекстное меню страницы (Chrome style) открывается, но наличие пункта расширения визуально не проверено.

## 4. Свой интерфейс вместо панели Chrome

Что работает:
- **Своя Alloy-вьюшка и одна вкладка Chrome в одном окне.** Проверено полоской 44 pt над вкладкой: размеры 1280×44 и 1280×756, обе видимы. Так же устроен `main` после 0.3.
  - **Порядок добавления важен.** Первый добавленный в окно BrowserView любого стиля задаёт theme profile окна. После этого CEF не даёт добавить Chrome-вкладку: в логе `Cannot add multiple Chrome style BrowserViews`, вкладка не создаётся (см. `CefBrowserViewImpl::AddedToWidget` в [browser_view_impl.cc](https://github.com/chromiumembedded/cef/blob/8127/libcef/browser/views/browser_view_impl.cc)). Поэтому сначала добавляется вкладка Chrome, потом свои вьюшки через `add_child_view_at(…, 0)`.
  - `preferred_size` с нулевой шириной CEF считает пустым и растягивает вьюшку на всё окно. Нужна ненулевая ширина.
- **Тулбар Chrome по желанию.** При `ChromeToolbarType::NORMAL` CEF Views сам тулбар не показывает. Его надо взять через `BrowserView::chrome_toolbar()` и поставить в свою раскладку в `on_window_changed`, как делает `AddControls` в [cefclient views_window.cc](https://github.com/chromiumembedded/cef/blob/8127/tests/cefclient/browser/views_window.cc). Получается: назад / вперёд / обновить, омнибокс, иконки расширений, меню-«пазл» (список, закрепить, Manage Extensions), профиль, меню Chrome. Полосы вкладок Chrome в нашем окне нет.

Ограничения:
- **Кнопки и popup расширений есть только в тулбаре Chrome `NORMAL`.** Проверено через CDP `Extensions.triggerAction`, это аналог клика по иконке:

  | Тулбар | Popup |
  |---|---|
  | `NORMAL`, видим | открывается |
  | `LOCATION` (только омнибокс) | `Browser window does not support extension actions` |
  | `NONE` | то же |
  | `NORMAL`, скрыт `set_visible(0)` | то же |

- **API, чтобы вывести иконки расширений в свой UI, нет.**
  - В публичных заголовках CEF 158 нет API расширений: старый `CefExtension` / `LoadExtension` удалён вместе с Alloy-расширениями.
  - [CefCommandHandler](https://github.com/chromiumembedded/cef/blob/8127/include/cef_command_handler.h) умеет только прятать кнопки тулбара и page actions (`IsChromeToolbarButtonVisible`, `IsChromePageActionIconVisible`) и перехватывать команды Chrome (`OnChromeCommand`, например `IDC_MANAGE_EXTENSIONS`).
  - Свой список расширений можно собрать только обходными путями: CDP `Extensions.*` (опасно держать включённым в продукте) или открыть `chrome://extensions`.
- **Окна, которые создаёт сам Chrome, обходят наш интерфейс.** Вкладки от расширений (`chrome.tabs.create`, страницы приветствия вроде Bitwarden) и `Target.createTarget` открываются **полноценными нативными окнами Chrome** со своей полосой вкладок и тулбаром. Чтобы этого не было, такие окна придётся перехватывать (обработчики создания браузеров и popup) и встраивать в свою модель вкладок. Это не проверялось.
- **Одна Chrome-вкладка на окно** ([cef_types_runtime.h](https://github.com/chromiumembedded/cef/blob/8127/include/internal/cef_types_runtime.h): «a Chrome style Window can host at most one Chrome style BrowserView but potentially multiple Alloy style BrowserViews»). Для вкладок (задание 1.1) это значит одно из двух:
  - одна Chrome-вьюшка на окно, а остальные вкладки живут как отдельные браузеры, которые подменяются в этой вьюшке;
  - фоновые вкладки — Alloy.

  Второй вариант теряет расширения в этих вкладках.

## 5. Chrome style и Alloy off-screen вместе

**Да.**
- В приложении с окном Chrome style создан windowless-браузер (`WindowInfo::set_as_windowless`, `windowless_rendering_enabled = 1` в `Settings`).
- CEF создал его как `RuntimeStyle::ALLOY`: `on_paint` 1024×768, `example.org` загрузился с HTTP 200.
- Работает одновременно с Chrome-вкладкой и своей Alloy-полоской в окне.
- Включённый `windowless_rendering_enabled` на старт и память окна заметно не влияет (см. таблицу ниже).

## 6. Производительность и размер

Release-сборка, локальная страница, 15 с после запуска. Время — из строк `[encrypt] startup:`. Память — `footprint` по всем процессам приложения. Средние по 3 тёплым запускам:

| Вариант | Окно показано | Страница загружена | Память (footprint) | Процессов |
|---|---|---|---|---|
| Alloy | 209 мс | 314 мс | 188 МБ | 6 |
| Chrome style, без тулбара | 224 мс | 333 мс | 194 МБ | 6 |
| Chrome style + тулбар `NORMAL` | 228 мс | 356 мс | 259 МБ | 7 |
| + 2 расширения (простое, uBOL Lite) | 619 мс | 742 мс | 366 МБ | 9 |
| + 3 расширения (и Bitwarden) | 1189 мс | 1300 мс | 484 МБ | 10 |
| Chrome style + Alloy-полоска + off-screen | 241 мс | 366 мс | 283 МБ | 8 |

- **Chrome style без тулбара почти не отличается от Alloy:** +15 мс и +6 МБ, в пределах шума.
- Тулбар Chrome добавляет процесс (WebUI омнибокса) и около 65 МБ.
- **Расширения бьют по старту.** Распакованные через `--load-extension` грузятся до `on_context_initialized`: инициализация CEF растёт с ~0,16 с до 0,55 с (2 расширения) и 1,12 с (3, с Bitwarden). Это выходит за цель SPEC §8 (< 1 с). Как ведут себя расширения, установленные в профиль (не из командной строки), не измерено.
- Каждое расширение с service worker — плюс процесс и ~60–120 МБ.
- Нагрузка CPU в покое во всех вариантах < 1 % (сумма по процессам).
- Размер `Encrypt.app` одинаковый (343 МБ release): стиль выбирается в рантайме, framework тот же.

## Chrome Web Store и брендинг (задание 0.4b)

Гипотеза: магазин блокирует установку из-за того, как CEF себя представляет, и это чинится честным брендингом («Chromium» + «Encrypt», как у Brave). **Не подтвердилась: брендинг менять не нужно.** Магазин ставит расширения в Encrypt как есть.

### Что Encrypt отдаёт сейчас

| Что | Значение |
|---|---|
| `navigator.userAgent` и заголовок `User-Agent` | `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36` |
| `navigator.userAgentData.brands`, `Sec-CH-UA` | `"Not.A/Brand";v="24", "Chromium";v="158"` |
| `fullVersionList`, `Sec-CH-UA-Full-Version-List` | `"Not.A/Brand";v="24.0.0.0", "Chromium";v="158.0.8127.108"` |
| `Sec-CH-UA-Platform`, `platformVersion`, `architecture` | `"macOS"`, `15.6.1`, `arm` |

Это ровно то, что отдаёт обычный Chromium без бренда:
- строка User-Agent та же, что у Chrome и Brave (сокращённый UA, версия `158.0.0.0`);
- в brands вместо `Google Chrome` (у Chrome) или `Brave` (у Brave) — только `Chromium` и GREASE-бренд.

Мы уже представляемся честно: как Chromium и не как Chrome. Brave и другие браузеры для сравнения не ставились. Значения Chromium сверены с исходником [user_agent_utils.cc](https://github.com/chromium/chromium/blob/158.0.8127.108/components/embedder_support/user_agent_utils.cc): `GetUserAgentBrandList` добавляет свой бренд только в сборках без `CHROMIUM_BRANDING`.

### Установка из магазина

На странице [uBlock Origin Lite](https://chromewebstore.google.com/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh) в окне Chrome style без тулбара:
- Баннер «Switch to Chrome to install extensions and themes» есть. Кнопка «Add to Chrome» **активна**.
- Клик вызывает `chrome.webstorePrivate.beginInstallWithManifest3`. Chrome показывает свой диалог прав прямо поверх страницы в нашем окне: «Add "uBlock Origin Lite"? It can: Read and change all your data on all websites», кнопки Cancel / Add extension. Нужен настоящий клик пользователя: программный `click()` диалог не открывает.
- После «Add extension» расширение установлено:

  | Поле | Значение |
  |---|---|
  | `installType` | `normal` |
  | `location` | `FROM_STORE` |
  | `updateUrl` | `https://clients2.google.com/service/update2/crx` |
  | `getExtensionStatus` | `enabled` |

- **После перезапуска** расширение на месте (`Default/Extensions/<id>`, Secure Preferences) и блокирует рекламу: `net::ERR_BLOCKED_BY_CLIENT`.
- **Автообновление работает.** С `--extensions-update-frequency=30` через ~30 с ушёл запрос на `update.googleapis.com/service/update2/json` с uBOL Lite. Браузер представился честно: `"@updater":"chromiumcrx"`. Ответ: `status: ok`, `updatecheck: noupdate`. Без флага Chrome проверяет обновления раз в несколько часов. CEF службу обновлений расширений не отключает: в патчах CEF 158 её не трогают.
- С честными brands (`Chromium` + `Encrypt` + GREASE через `Emulation.setUserAgentOverride`) магазин ведёт себя так же: баннер остаётся, кнопка активна, клик вызывает `beginInstallWithManifest3`. Баннер, судя по всему, пропадает только у бренда `Google Chrome`. Это не проверялось: «Google Chrome» по условию не добавлялся.

### Как задать brands и User-Agent в CEF 158

| Способ | Глобально | Что меняет | Вывод |
|---|---|---|---|
| `CefSettings.user_agent` / `--user-agent` | да | только строку UA. Client hints при этом урезаются: Chromium отдаёт только low-entropy или пустые метаданные (`GetUserAgentMetadata`) | не использовать |
| `CefSettings.user_agent_product` / `--user-agent-product` | да | заменяет `Chrome/158.0.0.0` в строке UA. Brands не меняет | не использовать: сайты ищут `Chrome/` |
| `Emulation.setUserAgentOverride` с `userAgentMetadata` | нет, на одну вкладку | UA и brands вкладки. Можно вызывать из приложения через `CefBrowserHost::ExecuteDevToolsMethod`, без открытого порта | хрупко: каждую вкладку до первой загрузки, отдельно OOPIF и service workers |
| Патч Chromium (`GetUserAgentBrandList`), как у Brave | да | brands везде | только при своей сборке CEF: часы сборки и поддержка патча |

**Настройки CEF для brands нет.** Брендинг «Encrypt» в brands без своей сборки CEF не сделать.

### Сайты

На Google Поиске, YouTube, GitHub, Gmail (страница входа) и Google Docs нет предупреждений «браузер не поддерживается» ни с текущими brands, ни с добавленным `Encrypt`. Единственное предупреждение — баннер магазина «Switch to Chrome».

### Подводные камни

- После установки Chrome открыл **нативное окно «New Tab»** со своим интерфейсом, мимо нашего (как и с вкладками расширений, п. 4). Его надо перехватывать.
- Баннер «Switch to Chrome» в магазине убрать нельзя, не выдавая себя за Chrome. Это косметика.
- Проверки обновлений уходят в Google и содержат список расширений, версии, дату установки, архитектуру и объём памяти. Это стандартное поведение Chromium, его стоит упомянуть в политике приватности.
- Установка из магазина проверена только для uBlock Origin Lite. Права показывает нативный диалог Chrome, своё оформление ему не задать.

### Вывод

Магазин работает как есть, без смены брендинга. Честный брендинг «Chromium» + «Encrypt» для магазина **не нужен**. Глобально его можно сделать только патчем Chromium в своей сборке CEF. Рекомендую оставить brands по умолчанию (`Chromium` + GREASE): это уже честно, ведь мы не выдаём себя за Chrome.

## Рекомендация

1. **Вкладки пользователя: Chrome style, `ChromeToolbarType::NONE`, свой интерфейс в Alloy-вьюшках того же окна.** Так уже сделано в `main`. По скорости и памяти это почти Alloy, а возможность расширений остаётся. Alloy для вкладок пользователя не брать: расширения в Alloy невозможны в принципе.
2. **Фоновые вкладки ИИ: Alloy off-screen.** Совмещение подтверждено.
3. **Расширения в v2 — реальны только ограниченно.** Решить с пользователем, какой из вариантов принять:
   - **Минимум (реально):** ставить распакованные или распакованные из `.crx` расширения через свой экран и `chrome://extensions`. Блокировщики и контент-скрипты работают без тулбара. Popup-кнопки — только если показать тулбар Chrome (полностью или в отдельной полосе) и смириться с его видом.
   - **Свои иконки расширений:** нужен патч CEF/Chromium или публичный API, которого нет. Требует своей сборки CEF — дорого.
   - **Web Store:** работает как есть, без подмены brands (см. раздел «Chrome Web Store и брендинг»).
   - В любом варианте придётся перехватывать окна, которые открывают расширения. И держать в голове цену старта: сотни мс на тяжёлое расширение.
4. Свой блокировщик рекламы (`adblock-rust`, SPEC) остаётся правильным решением: он не зависит от расширений.

## Безопасность

- Не включать в релизе `--remote-debugging-port`, `--enable-unsafe-extension-debugging` и CDP-домен `Extensions`. Через них любая локальная программа может ставить расширения и управлять страницами.
- Расширения не получают доступа к паролям Encrypt: те хранятся в Keychain, а не в профиле CEF. Но расширения видят все страницы, включая поля `type=password`, как в обычном Chrome. Это надо явно сказать пользователю при установке.

## Ссылки

- CEF 158 (ветка 8127):
  - [cef_types_runtime.h](https://github.com/chromiumembedded/cef/blob/8127/include/internal/cef_types_runtime.h) — Chrome / Alloy style и ограничения окон;
  - [cef_browser_view_delegate.h](https://github.com/chromiumembedded/cef/blob/8127/include/views/cef_browser_view_delegate.h) — `GetChromeToolbarType`, `GetBrowserRuntimeStyle`;
  - [cef_command_handler.h](https://github.com/chromiumembedded/cef/blob/8127/include/cef_command_handler.h);
  - [browser_view_impl.cc](https://github.com/chromiumembedded/cef/blob/8127/libcef/browser/views/browser_view_impl.cc) — откуда ошибка `Cannot add multiple Chrome style BrowserViews`;
  - [cefclient views_window.cc](https://github.com/chromiumembedded/cef/blob/8127/tests/cefclient/browser/views_window.cc) — как ставить тулбар Chrome в свою раскладку.
- [CDP Extensions domain](https://chromedevtools.github.io/devtools-protocol/tot/Extensions/) — `loadUnpacked`, `triggerAction`, `getExtensions`.
