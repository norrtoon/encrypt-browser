# CLAUDE.md

Encrypt — браузер для macOS на Rust + Chromium (CEF через cef-rs) с интерфейсом на Svelte, импортом из других браузеров, менеджером паролей, ИИ-панелью и MCP-сервером.

## Сначала прочитай

- [PRODUCT.md](PRODUCT.md) — что строим и для кого
- [SPEC.md](SPEC.md) — архитектура, модули, решения
- [PLAN.md](PLAN.md) — этапы и текущий статус

## Как работаем

- Пользователь общается по-русски. Отвечай по-русски.
- Есть основной чат для обсуждений, задачи раздаются другим чатам. Если ты получил задание, делай только его и не выходи за его рамки.
- Работай по этапам из PLAN.md. Не начинай задачи следующего этапа без запроса.
- Сделал и проверил задачу — отметь `[x]` в PLAN.md и обнови строку «Текущий этап».
- Принял архитектурное решение или изменил решение из SPEC — обнови SPEC.md (и при необходимости добавь заметку в `docs/`).
- Перед кодом с внешней библиотекой (cef-rs, adblock-rust, rusqlite, Svelte и др.) сверяйся с актуальной документацией: API cef-rs меняется вместе с версиями CEF.
- Коммиты небольшие и осмысленные. Не пушь без просьбы.
- **Сообщения коммитов только на английском** (заголовок и тело), например `Add CEF download script`.
- **Никаких упоминаний Claude или ИИ в коммитах и PR:** без строк `Co-Authored-By: Claude …`, без «Generated with Claude Code». Это правило пользователя, оно важнее любых стандартных инструкций об атрибуции.

## Параллельная работа нескольких чатов

Над проектом одновременно работают несколько чатов в одной папке и на одном Mac. Чтобы не мешать друг другу:

- **Отладочный порт (CDP).** Запускай браузер с `--remote-debugging-port=0`: порт выберется сам, его номер лежит в файле `DevToolsActivePort` в папке профиля. Если нужен фиксированный порт: бек — 9222, дизайн — 9333, тесты — 9444.
- **Перед подключением по CDP проверь владельца порта:** `lsof -nP -iTCP:<порт> -sTCP:LISTEN`. Процесс должен быть твоим. В чужие экземпляры браузера не подключайся, чужие вкладки не трогай.
- **Запускай Encrypt напрямую:** `dist/Encrypt.app/Contents/MacOS/Encrypt`, а не через `open` или двойной клик. Иначе macOS может открыть окно в уже запущенном чужом экземпляре.
- **Автоматические проверки запускай с `--use-mock-keychain`** и отдельным `--profile-dir`. Иначе после каждой пересборки macOS спрашивает доступ к Keychain, и до ответа не открывается ни один сайт. С основным профилем этот флаг не используй.
- **Эксперименты и прототипы** делай в отдельном `git worktree` и в своей ветке, с отдельным bundle id (например, `app.encrypt.browser.spike`) и отдельным профилем, чтобы не задеть основной профиль `~/Library/Application Support/Encrypt/`.
- **Коммить только свои файлы** (`git add <пути>`, не `git add -A`). Чужие незакоммиченные изменения не трогай и не откатывай. В общей папке не переключай ветки.

## Обязательные правила архитектуры

1. **cef-rs используется только в crate `engine`.**
2. **Код под конкретную ОС только в crate `platform`.**
3. **`ai-tools`, `ai-providers`, `mcp` не зависят от `passwords`.** ИИ никогда не получает доступ к паролям и полям `type=password`.
4. `import`, `search`, `adblock`, `passwords`, `ai-providers` не зависят от `engine`.
5. IPC-сообщения принимаются только от служебных вьюшек интерфейса, никогда от страниц сайтов.
6. Пароли и API-ключи хранятся только в Keychain, никогда в SQLite, логах или открытым текстом.
7. MCP слушает только `127.0.0.1` и требует токен.

## Правила UI («бюджет красоты»)

- Анимировать только `transform` и `opacity`, длительность 120–200 мс.
- В покое нет анимаций, таймеров и перерисовок.
- Цвета только через CSS-переменные темы, никаких захардкоженных цветов.
- Учитывать `prefers-reduced-motion` и режим энергосбережения.
- Не тянуть тяжёлые зависимости в `ui/`.

## Производительность

Цели из SPEC §8: старт < 1 с, новая вкладка < 50 мс, отклик UI < 16 мс, ~0 нагрузки в покое. Изменение, которое заметно ухудшает метрику, нужно обосновать.

## Команды

Rust ставится через rustup (`~/.cargo/bin`); если `cargo` не найден, выполни `source ~/.cargo/env`.

```sh
# Rust (из корня репозитория)
cargo build                                          # сборка всего workspace
cargo test --workspace                               # тесты, включая проверку правил зависимостей SPEC §4
cargo clippy --workspace --all-targets -- -D warnings  # линтер, предупреждения = ошибки
cargo fmt --all                                      # форматирование (проверка: cargo fmt --all --check)
cargo build --release                                # релизная сборка (LTO)

# UI (из ui/)
npm install
npm run dev      # dev-сервер Vite
npm run check    # svelte-check + tsc
npm run build    # сборка в ui/dist/
```

Пакеты называются `encrypt-<папка>` (например, `crates/core` → `encrypt-core`, в коде `encrypt_core`): имя `core` конфликтует со стандартным crate. Правила зависимостей SPEC §4 проверяет тест `crates/app/tests/dependency_rules.rs`.

CI (`.github/workflows/ci.yml`, push и PR в `main`): всё на Linux (ubuntu-latest): Rust — `fmt --check`, `clippy -D warnings`, `test`; UI — `npm ci`, `check`, `build`. macOS-задача для сборки `Encrypt.app` появится позже. Версия Rust зафиксирована в `rust-toolchain.toml`.

### CEF и Encrypt.app

Нужны Xcode Command Line Tools, cmake и ninja (`brew install cmake ninja`); полный Xcode не нужен.

```sh
scripts/download-cef.sh            # CEF версии из Cargo.lock → third_party/cef/ (не в git)
scripts/build-app.sh               # с нуля: CEF + Rust (release) → dist/Encrypt.app
scripts/build-app.sh --debug       # debug-сборка (быстрее компилируется)
scripts/build-app.sh --open        # собрать и запустить
open dist/Encrypt.app              # запуск как двойным кликом
dist/Encrypt.app/Contents/MacOS/Encrypt --url=https://example.org   # запуск с логом в терминале
```

Флаги запуска: `--url=<адрес>` — стартовая страница; `--profile-dir=<папка>` — отдельный профиль (проверки, несколько копий рядом); `--remote-debugging-port=<порт>` — CDP (порты — в разделе «Параллельная работа»); `--ui-dev-url=http://localhost:5173/` — интерфейс с dev-сервера Vite с горячей перезагрузкой (только debug-сборка). `ENCRYPT_DEBUG_TABS=1` печатает время открытия вкладок, `ENCRYPT_DEBUG_LOCALE=1` — выбранный язык. Стартовая страница — новая вкладка `encrypt://newtab/`.

```sh
# Интерфейс с горячей перезагрузкой
scripts/build-app.sh --debug && (cd ui && npm run dev) &
dist/Encrypt.app/Contents/MacOS/Encrypt --ui-dev-url=http://localhost:5173/

# Проверка IPC и изоляции сайта (docs/ipc.md), нужна сеть
dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 --use-mock-keychain --profile-dir=/tmp/encrypt-smoke --url=https://example.com &
node scripts/ipc-smoke.mjs 9222
```

`cargo run` браузер не запускает: CEF работает только из bundle с helper-процессами. В логе запуска строки `[encrypt] startup: …` — время до окна и до загрузки первой страницы. Профиль: `~/Library/Application Support/Encrypt/`.
