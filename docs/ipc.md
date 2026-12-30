# IPC интерфейса и ядра (задания 0.3 и 1.1)

Как Svelte-интерфейс в служебной вьюшке общается с Rust-ядром и почему страницы сайтов не могут в этом участвовать. Требования: SPEC §3, правило 5 в CLAUDE.md.

## Коротко

| Что | Как |
|---|---|
| Где живёт интерфейс | Отдельная BrowserView в стиле **Alloy**, полоса высотой 76 pt (вкладки 32 + панель 44) над вкладками, в одной раскладке окна ([tabs.md](tabs.md)) |
| Откуда грузится | Своя схема `encrypt://ui/…` → файлы `Encrypt.app/Contents/Resources/ui` (собранный `ui/dist`) |
| UI → ядро | `window.encryptIpc.send(json)` → process message `encrypt.command` → `UiClient::on_process_message_received` |
| Ядро → UI | `frame.execute_java_script("window.__encryptReceive(<json>)")` только в главном фрейме служебной вьюшки |
| Типы | crate `ipc` (`Command`, `Event`), копия типов в `ui/src/chrome/ipc.ts` |

Команды (навигационные — для активной вкладки): `Back`, `Forward`, `Reload`, `Stop`, `Navigate { url }` (`url` — адрес или запрос, [search.md](search.md)), `NewTab { url? }`, `NewWindow`, `ReopenClosed`, `CloseTab { id }`, `ActivateTab { id, keepFocus? }`, `MoveTab { id, index }`, `DropTab { id, x, y }`, `SetTabMuted { id, muted }`, `ShowTabMenu { id, x, y }`, `EditAddress { editing }`, `Suggest { request, text }`, `OpenSuggestion { batch, index, newTab }`, `ShowPopup { x, y, width, height }`, `HidePopup` ([suggestions.md](suggestions.md)). События: `TabsChanged { tabs, active }`, `TabUpdated { tab }`, `TabDropped { id, x }`, `FocusAddressBar { select }`, `AddressUnsupported`, `FullscreenChanged { fullscreen, content }` ([fullscreen.md](fullscreen.md)), `ThemeChanged { theme }` ([settings.md](settings.md)), `Suggestions { request, batch, items }`, `PopupHidden`. Формат — JSON, тег `type`, поля событий в camelCase. Вкладки — [tabs.md](tabs.md).

## Почему так

**Process messages + мост в renderer, а не CefMessageRouter.** Message router — это C++-обёртка (`wrapper/cef_message_router.h`), в C API, на котором построен cef-rs, её нет. То же самое на process messages — около 60 строк (`engine/src/mac/renderer.rs`), и всё видно глазами: где ставится мост и где проверяется отправитель.

**События через `execute_java_script`, а не обратным process message.** Ядро всегда знает адресата — главный фрейм служебной вьюшки. Чтобы принимать сообщения в renderer, понадобились бы `on_process_message_received` на стороне renderer, вход в V8-контекст и вызов колбэка. Строка JS короче и надёжнее. JSON от serde_json — корректное JS-выражение, строки в нём экранированы. Событие, отправленное до загрузки интерфейса, не теряется: после загрузки (`UiLoadHandler::on_load_end`) ядро присылает текущее состояние.

**Своя схема, а не `file://`.** У `file://` origin `null`, и Chromium не грузит с него модульные скрипты, которые выдаёт Vite (`<script type="module" crossorigin>`). Обойти это можно только ослаблением защиты (`--allow-file-access-from-files`). Кроме того, `file://` открывает доступ к локальным файлам. Схема `encrypt` зарегистрирована как `STANDARD | SECURE | CORS_ENABLED | DISPLAY_ISOLATED`:
- обычный origin `encrypt://ui`, правила как у https;
- `DISPLAY_ISOLATED` — страницы других схем не могут встроить `encrypt://` во фрейм и не могут сослаться на него;
- обработчик (`engine/src/mac/scheme.rs`) отдаёт только файлы из папки UI: пути с `..` и абсолютные пути отклоняются, на каждый ответ ставится CSP `default-src 'self'; connect-src 'none'; frame-ancestors 'none' …` и `X-Content-Type-Options: nosniff`.

**Раскладка.** Окно — вертикальный `BoxLayout`: сверху полоса интерфейса (flex 0, высота из `UiViewDelegate::preferred_size`), под ней горизонтальная панель (flex 1) с одной или двумя видимыми вкладками. С 1.1 все вьюшки — Alloy ([tabs.md](tabs.md)); в 0.3 вьюшка сайта была Chrome style, и её нужно было добавлять в окно первой. Важная деталь: размер с шириной 0 CEF считает пустым и подставляет размер по умолчанию, поэтому делегат возвращает ширину 1 (ширину всё равно задаёт `STRETCH`). Из-за этой детали в 0.3 казалось, что раскладка «не берёт размеры из делегатов», и полоса была сделана overlay. Это давало два бага: на macOS overlay — отдельное дочернее окно, которое закрывало заголовок окна и не могло получить клавиатуру (клик ставил курсор в адресную строку, а ввод уходил сайту). Теперь полоса — обычная часть окна, ввод, Cmd+C/V/A и переход фокуса между полосой и сайтом работают (проверено настоящими событиями мыши и клавиатуры).

**Кнопки окна macOS.** В cef-rs все методы `WindowDelegate` по умолчанию возвращают 0, а в C++ CEF по умолчанию `true` у `WithStandardWindowButtons`, `CanResize`, `CanMaximize` и `CanMinimize` (`cef_window_delegate.h`). Без явных переопределений окно было без «светофора», его нельзя было свернуть, развернуть или растянуть; `EncryptWindowDelegate` возвращает 1 во всех четырёх. Окно перетаскивается за стандартный заголовок.

## Изоляция: почему сайт не может отправить команду

Защита в несколько слоёв, каждый достаточен сам по себе:

1. **Мост только у интерфейса.** Renderer ставит `window.encryptIpc` в `on_context_created` только для **главного фрейма** с адресом `encrypt://ui/…` (в debug-сборке ещё для адреса dev-сервера). Свойство read-only, non-enumerable, non-configurable: страница не может его подменить.
2. **Разные `Client`.** У вьюшки сайта `SiteClient`, в нём `on_process_message_received` не переопределён: любое process message от сайта, даже от взломанного renderer, ядро не обрабатывает. Браузер-отправителя определяет главный процесс по фрейму, renderer его подделать не может.
3. **Проверка отправителя в `UiClient`.** Команда принимается, только если сообщение пришло из renderer, отправитель — именно служебная вьюшка своего окна (по `identifier()`; номер окна зашит в `UiClient`), фрейм главный и его адрес — страница интерфейса.
4. **Вьюшки не меняются местами.** `SiteRequestHandler::on_before_browse` не даёт вкладке сайта открыть `encrypt://ui` — ни переходом со страницы, ни редиректом, ни командой браузера; страницу новой вкладки `encrypt://newtab` — только в главном фрейме и не редиректом, а `file:`, `chrome:` и другие служебные схемы — никогда ([tabs.md](tabs.md), «Безопасность»). У `encrypt://newtab` моста нет. `UiRequestHandler` не даёт служебной вьюшке уйти с интерфейса. Окно она может открыть только пустое, это окошко поверх страницы ([suggestions.md](suggestions.md)): моста у него нет, переходы запрещены.
5. **Проверка содержимого.** `Command::decode` принимает только известные команды, лимит 64 КБ. Команды с несуществующей вкладкой или вкладкой другого окна ничего не делают ([windows.md](windows.md)). Ввод для `Navigate` и `NewTab` проходит `encrypt_search::destination`: открываются только `http(s)` и `about:blank`, текст уходит поисковику, а `javascript:`, `data:`, `file:`, `encrypt:` и прочие схемы отклоняются и в лог не пишутся ([search.md](search.md)).

## Страница настроек (1.5)

Настройки открываются вкладкой, но должны менять состояние браузера. Мост у них свой, а не мост интерфейса:

| | Интерфейс | Настройки |
|---|---|---|
| Адрес | `encrypt://ui` | `encrypt://settings` |
| Объект в странице | `window.encryptIpc` | `window.encryptSettings` |
| Process message | `encrypt.command` | `encrypt.settings` |
| Команды | `Command` | `SettingsCommand`: `Change { patch }`, `PreviewAccent { color }`, `SaveEngine { request, id, name, template }`, `DeleteEngine { id }`, `Reset` |
| События | `window.__encryptReceive` | `window.__encryptSettings`: `Values { values }`, `EngineSaved { request, error }`, `OpenSection { section }` |
| Кто принимает | `UiClient` | `PageClient` (общий с историей) |

**Набор команд.** Только настройки. Вкладками, окнами и навигацией через этот мост управлять нельзя: `SettingsCommand` таких команд не разбирает.

**Отправитель.** `PageClient` (`browser/pages.rs`) ставится одной вкладке при её создании, если её адрес — `encrypt://settings` (`add_tab`). Адреса со страниц и от других программ до этого места не доходят: их пропускает только `is_web_url`. Команда принимается, если она пришла из renderer, именно от браузера этой вкладки, из главного фрейма и со страницы `encrypt://settings`. У остальных вкладок `SiteClient`: сообщения он не обрабатывает, какое бы имя у них ни было.

**Сайт не попадает на страницу настроек.** Ссылку и фрейм с сайта отсекает `DISPLAY_ISOLATED`, переход, редирект и команду браузера — `is_allowed_site_url`, новое окно — `on_before_popup`. Во фрейме страница не откроется и у себя: `frame-ancestors 'none'`, а мост даётся только главному фрейму.

**Вкладка настроек не попадает на сайт.** `PageRequestHandler` пускает её только на `encrypt://settings`. Поэтому адрес, введённый на вкладке настроек, открывается в новой вкладке с другим браузером, а настройки закрываются. Исключение — `about:blank`: о нём CEF не спрашивает. Моста у пустой страницы нет, адрес не проходит проверку отправителя, и на сайт с неё не уйти.

**Шестерёнка новой вкладки.** Моста у `encrypt://newtab` по-прежнему нет. Она переходит на `encrypt://settings/?section=newtab`; ядро отменяет переход и открывает настройки вкладкой. Так оно делает, только если главный фрейм вкладки показывает новую вкладку и переход начал пользователь; из адреса берётся одно известное слово — раздел.

## Разрешения сайтов (2.5)

Событие `Permissions` передаёт окну текущий запрос и список вкладок с активной камерой или микрофоном. В ответе `PermissionDecision` есть только номер запроса и решение. Команда `ShowPermissions` открывает раздел «Сайты».

Страница настроек получает сохранённые ответы в событии `Sites`. Команды `SetPermission` и `ForgetSite` меняют существующие записи. Подробнее в [описании разрешений](permissions.md).

## История, закладки и загрузки (2.2–2.4)

`encrypt://history` устроена так же и использует тот же код (`PageClient`, `OwnPage` в `crates/core`), но мост у неё свой:

| | История |
|---|---|
| Объект в странице, process message | `window.encryptHistory`, `encrypt.history` |
| Команды (`HistoryCommand`) | `Find { request, text, after }`, `Count { request, range }`, `Remove { id }`, `RemoveSite { site }`, `RemoveRange { range }`, `Open { url, newTab }` |
| События (`window.__encryptHistory`) | `Found { request, entries, next }`, `Counted { request, count }`, `Removed { what }`, `NotRemoved`, `Theme { theme }` |

- **Открывается** из меню Encrypt → История (Cmd+Y) или по адресу. Если вкладка уже есть в окне, браузер переходит на неё.
- **Открыть можно только `http(s)`.** Это проверяет ядро (`is_recorded`), а не страница. Вкладка истории на сайт не уходит: при открытии «здесь» сайт встаёт на её место новой вкладкой, а история закрывается (вернуть её — Cmd+Shift+T).
- **Границы промежутка обязательны.** `null` — «без границы», а пропущенное поле — ошибка: иначе неполная команда удалила бы всю историю.
- **Сайт** — домен без `www.` и порта: `RemoveSite` удаляет его с `www` и без, на любом порту, другие поддомены остаются. Это же написано в окне подтверждения.
- **Удаление** подтверждается событием `Removed` всем открытым страницам истории, когда записи уже стёрты с диска. Ответы на запросы идут той же очередью, поэтому удалённое после этого в список не вернётся. Если стереть не вышло, приходит `NotRemoved`, и страница говорит об этом. Новые посещения видны после обновления страницы.
- **Список** приходит по 200 строк. Пока ядро ищет, страница не шлёт новых запросов, потом отправляет последний.
- **В лог** не попадают ни адреса, ни слова из поиска, в том числе из команды с ошибкой.
- **Значков сайтов нет:** в базе их нет, а загрузка из сети показала бы сайтам, что пользователь листает историю. CSP страницы сеть запрещает.

Раздел `encrypt://bookmarks` открывается через тот же `ui/library.html` и использует тот же мост. Команда `Library` переключает раздел, `ListBookmarks` запрашивает дерево, `EditBookmark` меняет закладки. В ответ приходят `Bookmarks` или `BookmarkFailed`. Открытие редактора через звёздочку описано в [закладках](bookmarks.md). Поле `section` команды `Library` выбирает историю, закладки или загрузки. Только активная страница `encrypt://downloads` может отправить `OpenDownloadsFolder`. Путь к папке определяет ядро.

Событие `Downloads` передаёт список сеанса в служебные панели и вкладки загрузок. Команда `Download` принимает действие и строковый идентификатор. Для очистки списка идентификатор пуст. Ядро принимает команды из панели или активной вкладки загрузок. Пути к файлам и ссылки для повтора не передаются через мост. Подробнее в [описании загрузок](downloads.md).

### Как проверялось

`scripts/ipc-smoke.mjs` — проверка через Chrome DevTools Protocol, без зависимостей:

```sh
dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 --profile-dir=/tmp/encrypt-smoke \
    --url=https://example.com &
node scripts/ipc-smoke.mjs 9222
```

С 1.1 стартовая страница — новая вкладка, поэтому нужен `--url`. Проверки вкладок и страницы новой вкладки — в [tabs.md](tabs.md).

Результат на сборке задания 0.3 — 24 из 24 проверок прошли:
- у интерфейса `encryptIpc.send` есть и не подменяется, у страницы сайта `typeof window.encryptIpc === 'undefined'`;
- Enter в адресной строке, «Назад», «Вперёд», «Обновить» работают, кнопки включаются и выключаются по состоянию;
- ядро отклоняет `javascript:`, `file:`, `encrypt:` и неизвестные команды (видно в логе `[encrypt] ipc: …`);
- сайт не получает мост ни через `<iframe src="encrypt://ui/…">`, ни через `location.href = 'encrypt://ui/…'`, ни через `window.open`, ни через `Page.navigate` от имени браузера;
- служебная вьюшка не переходит на сайты.

С 1.5 скрипт проверяет и страницу настроек, с 2.2 — историю, с 2.3 — закладки: сайт не открывает их переходом, ссылкой, окном, фреймом и командой браузера; их мосты не принимают команды вкладок и друг друга; сами эти вкладки не уходят на сайт. Работу страницы истории проверяет `scripts/history-page-smoke.mjs`.

Модульные тесты: разбор команд и событий (`crates/ipc`), нормализация адреса (`crates/core`), распознавание адреса интерфейса и похожих на него (`engine/src/ui_url.rs`), пути схемы (`engine/src/mac/scheme.rs`).

Не проверено автоматически: взломанный renderer сайта, который сам формирует process message. От этого защищает слой 2 (такие сообщения попадают в `SiteClient`, который их не обрабатывает), но смоделировать это без патча Chromium нельзя.

## Замеры (release, MacBook на Apple Silicon)

| Метрика | Результат | Цель |
|---|---|---|
| Клик «Назад» → событие ядра в интерфейсе | 1,1–1,3 мс | < 16 мс |
| CPU служебной вьюшки (renderer) в покое, 20 с | 0,00–0,05 % ядра | ~0 |
| CPU всего дерева процессов в покое | ~1,4 % ядра (главный 0,6 %, GPU 0,5 %) | — |
| Окно появляется | 222–252 мс (первый запуск после сборки 841 мс) | < 1 с |

В покое интерфейс ничего не делает: нет таймеров и опроса, состояние приходит только событиями ядра. Анимация есть только у полоски загрузки и только пока идёт загрузка; при «Уменьшить движение» и в режиме экономии полоска статична.

## Режим разработки (HMR)

Только debug-сборка: в release флаг игнорируется, и команды принимаются только от `encrypt://ui`.

```sh
scripts/build-app.sh --debug
(cd ui && npm run dev)     # Vite на http://localhost:5173
dist/Encrypt.app/Contents/MacOS/Encrypt --ui-dev-url=http://localhost:5173/
```

Главный процесс передаёт origin dev-сервера helper-процессам ключом `--encrypt-ui-dev-origin`, чтобы renderer дал этой странице мост.

## Где что лежит

- `crates/ipc/src/lib.rs` — типы и константы протокола
- `crates/engine/src/mac/browser.rs` — окно, раскладка и вкладки, `UiClient` / `SiteClient`, команды и события
- `crates/ipc/src/settings.rs`, `crates/engine/src/mac/browser/settings.rs` — протокол и вкладка настроек
- `crates/ipc/src/history.rs`, `crates/engine/src/mac/browser/history.rs` — протокол и команды истории
- `crates/engine/src/mac/browser/pages.rs` — вкладки страниц со своим мостом: проверка отправителя и переходов
- `crates/engine/src/mac/browser/suggest.rs`, `popup.rs` — подсказки и окошко поверх страницы
- `crates/engine/src/mac/renderer.rs` — мосты в renderer
- `crates/engine/src/mac/scheme.rs` — схема `encrypt://ui`, `encrypt://newtab`, `encrypt://settings`, `encrypt://history` и `encrypt://bookmarks`
- `crates/engine/src/ui_url.rs` — что считается адресом интерфейса
- `ui/src/chrome/ipc.ts`, `tabs.svelte.ts` — сторона интерфейса, `ui/src/settings/bridge.ts` и `ui/src/library/bridge.ts` — стороны настроек и истории
