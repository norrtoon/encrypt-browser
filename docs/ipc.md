# IPC интерфейса и ядра (задание 0.3)

Как Svelte-интерфейс в служебной вьюшке общается с Rust-ядром и почему страницы сайтов не могут в этом участвовать. Требования: SPEC §3, правило 5 в CLAUDE.md.

## Коротко

| Что | Как |
|---|---|
| Где живёт интерфейс | Отдельная BrowserView в стиле **Alloy**, полоса высотой 44 pt над вьюшкой сайта (Chrome style), в одной раскладке окна |
| Откуда грузится | Своя схема `encrypt://ui/…` → файлы `Encrypt.app/Contents/Resources/ui` (собранный `ui/dist`) |
| UI → ядро | `window.encryptIpc.send(json)` → process message `encrypt.command` → `UiClient::on_process_message_received` |
| Ядро → UI | `frame.execute_java_script("window.__encryptReceive(<json>)")` только в главном фрейме служебной вьюшки |
| Типы | crate `ipc` (`Command`, `Event`), копия типов в `ui/src/chrome/ipc.ts` |

Команды: `Back`, `Forward`, `Reload`, `Navigate { url }`. События: `NavigationState { url, title, canGoBack, canGoForward, loading }`, `FullscreenChanged { fullscreen, content }` ([docs/fullscreen.md](fullscreen.md)). Формат — JSON, тег `type`, поля события в camelCase.

## Почему так

**Process messages + мост в renderer, а не CefMessageRouter.** Message router — это C++-обёртка (`wrapper/cef_message_router.h`), в C API, на котором построен cef-rs, её нет. То же самое на process messages — около 60 строк (`engine/src/mac/renderer.rs`), и всё видно глазами: где ставится мост и где проверяется отправитель.

**События через `execute_java_script`, а не обратным process message.** Ядро всегда знает адресата — главный фрейм служебной вьюшки. Чтобы принимать сообщения в renderer, понадобились бы `on_process_message_received` на стороне renderer, вход в V8-контекст и вызов колбэка. Строка JS короче и надёжнее. JSON от serde_json — корректное JS-выражение, строки в нём экранированы. Событие, отправленное до загрузки интерфейса, не теряется: после загрузки (`UiLoadHandler::on_load_end`) ядро присылает текущее состояние.

**Своя схема, а не `file://`.** У `file://` origin `null`, и Chromium не грузит с него модульные скрипты, которые выдаёт Vite (`<script type="module" crossorigin>`). Обойти это можно только ослаблением защиты (`--allow-file-access-from-files`). Кроме того, `file://` открывает доступ к локальным файлам. Схема `encrypt` зарегистрирована как `STANDARD | SECURE | CORS_ENABLED | DISPLAY_ISOLATED`:
- обычный origin `encrypt://ui`, правила как у https;
- `DISPLAY_ISOLATED` — страницы других схем не могут встроить `encrypt://` во фрейм и не могут сослаться на него;
- обработчик (`engine/src/mac/scheme.rs`) отдаёт только файлы из папки UI: пути с `..` и абсолютные пути отклоняются, на каждый ответ ставится CSP `default-src 'self'; connect-src 'none'; frame-ancestors 'none' …` и `X-Content-Type-Options: nosniff`.

**Раскладка.** В окне Chrome style может быть только одна Chrome-style BrowserView (у нас это сайт), остальные должны быть Alloy (`include/internal/cef_types_runtime.h`). Окно — вертикальный `BoxLayout`: вьюшка сайта добавляется первой (иначе CEF отказывается), полоса интерфейса — после неё и переставляется наверх (`reorder_child_view`). У полосы flex 0 и высота 44 из `UiViewDelegate::preferred_size`, у сайта flex 1. Важная деталь: размер с шириной 0 CEF считает пустым и подставляет размер по умолчанию, поэтому делегат возвращает ширину 1 (ширину всё равно задаёт `STRETCH`). Из-за этой детали в 0.3 казалось, что раскладка «не берёт размеры из делегатов», и полоса была сделана overlay. Это давало два бага: на macOS overlay — отдельное дочернее окно, которое закрывало заголовок окна и не могло получить клавиатуру (клик ставил курсор в адресную строку, а ввод уходил сайту). Теперь полоса — обычная часть окна, ввод, Cmd+C/V/A и переход фокуса между полосой и сайтом работают (проверено настоящими событиями мыши и клавиатуры).

**Кнопки окна macOS.** В cef-rs все методы `WindowDelegate` по умолчанию возвращают 0, а в C++ CEF по умолчанию `true` у `WithStandardWindowButtons`, `CanResize`, `CanMaximize` и `CanMinimize` (`cef_window_delegate.h`). Без явных переопределений окно было без «светофора», его нельзя было свернуть, развернуть или растянуть; `EncryptWindowDelegate` возвращает 1 во всех четырёх. Окно перетаскивается за стандартный заголовок.

## Изоляция: почему сайт не может отправить команду

Защита в несколько слоёв, каждый достаточен сам по себе:

1. **Мост только у интерфейса.** Renderer ставит `window.encryptIpc` в `on_context_created` только для **главного фрейма** с адресом `encrypt://ui/…` (в debug-сборке ещё для адреса dev-сервера). Свойство read-only, non-enumerable, non-configurable: страница не может его подменить.
2. **Разные `Client`.** У вьюшки сайта `SiteClient`, в нём `on_process_message_received` не переопределён: любое process message от сайта, даже от взломанного renderer, ядро не обрабатывает. Браузер-отправителя определяет главный процесс по фрейму, renderer его подделать не может.
3. **Проверка отправителя в `UiClient`.** Команда принимается, только если сообщение пришло из renderer, отправитель — именно служебная вьюшка (по `identifier()`), фрейм главный и его адрес — страница интерфейса.
4. **Вьюшки не меняются местами.** `SiteRequestHandler::on_before_browse` не даёт вьюшке сайта открыть `encrypt://ui` — ни переходом со страницы, ни редиректом, ни командой браузера. `UiRequestHandler` не даёт служебной вьюшке уйти с интерфейса.
5. **Проверка содержимого.** `Command::decode` принимает только известные команды, лимит 64 КБ. Адрес для `Navigate` проходит `encrypt_core::normalize_user_url`: только `http(s)` и `about:blank`, а `javascript:`, `data:`, `file:`, `encrypt:` и прочие схемы отклоняются.

### Как проверялось

`scripts/ipc-smoke.mjs` — проверка через Chrome DevTools Protocol, без зависимостей:

```sh
dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 --profile-dir=/tmp/encrypt-smoke &
node scripts/ipc-smoke.mjs 9222
```

Результат на сборке задания 0.3 — 24 из 24 проверок прошли:
- у интерфейса `encryptIpc.send` есть и не подменяется, у страницы сайта `typeof window.encryptIpc === 'undefined'`;
- Enter в адресной строке, «Назад», «Вперёд», «Обновить» работают, кнопки включаются и выключаются по состоянию;
- ядро отклоняет `javascript:`, `file:`, `encrypt:` и неизвестные команды (видно в логе `[encrypt] ipc: …`);
- сайт не получает мост ни через `<iframe src="encrypt://ui/…">`, ни через `location.href = 'encrypt://ui/…'`, ни через `window.open`, ни через `Page.navigate` от имени браузера;
- служебная вьюшка не переходит на сайты.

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
- `crates/engine/src/mac/browser.rs` — окно и раскладка, `UiClient` / `SiteClient`, команды и события
- `crates/engine/src/mac/renderer.rs` — мост в renderer
- `crates/engine/src/mac/scheme.rs` — схема `encrypt://ui`
- `crates/engine/src/ui_url.rs` — что считается адресом интерфейса
- `ui/src/chrome/ipc.ts`, `navigation.svelte.ts`, `Toolbar.svelte` — сторона интерфейса
