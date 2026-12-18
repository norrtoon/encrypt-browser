#!/usr/bin/env bash
# Собирает dist/Encrypt.app с нуля (SPEC §10): скачивает CEF при необходимости,
# собирает Rust, раскладывает главный бинарник, helper-процессы и фреймворк CEF.
#
# Использование:
#   scripts/build-app.sh            # release-сборка (по умолчанию)
#   scripts/build-app.sh --debug    # debug-сборка, быстрее компилируется
#   scripts/build-app.sh --open     # собрать и запустить
#
# Структура (как требует CEF на macOS):
#   Encrypt.app/Contents/
#     Info.plist
#     MacOS/Encrypt
#     Resources/ui/                             (собранный ui/dist)
#     Frameworks/Chromium Embedded Framework.framework
#     Frameworks/Encrypt Helper.app             (Utility, Network и др.)
#     Frameworks/Encrypt Helper (GPU).app
#     Frameworks/Encrypt Helper (Renderer).app
#     Frameworks/Encrypt Helper (Plugin).app
#     Frameworks/Encrypt Helper (Alerts).app
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"

PROFILE="release"
OPEN=0
while [ $# -gt 0 ]; do
  case "$1" in
    --debug) PROFILE="debug"; shift ;;
    --release) PROFILE="release"; shift ;;
    --open) OPEN=1; shift ;;
    -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
    *) echo "Неизвестный аргумент: $1" >&2; exit 2 ;;
  esac
done

APP_NAME="Encrypt"
# Временный идентификатор: окончательный выберем вместе с доменом (PLAN, этап 9).
BUNDLE_ID="app.encrypt.browser"
# Минимальная версия macOS, под которую собран CEF (CEF_TARGET_SDK в cef_variables.cmake).
MIN_MACOS="13.0"
VERSION="$(sed -nE '/^\[workspace.package\]/,/^\[/ s/^version = "([^"]+)"/\1/p' Cargo.toml)"

case "$(uname -m)" in
  arm64) CEF_ARCH="aarch64" ;;
  x86_64) CEF_ARCH="x86_64" ;;
  *) echo "Неподдерживаемая архитектура: $(uname -m)" >&2; exit 1 ;;
esac

# 1. CEF
scripts/download-cef.sh
CEF_RS_VERSION="$(awk '/^name = "cef"$/ { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)"
CEF_DIR="third_party/cef/${CEF_RS_VERSION#*+}/cef_macos_$CEF_ARCH"
FRAMEWORK_NAME="Chromium Embedded Framework.framework"

# 2. UI (Svelte) → ui/dist
echo "Собираю UI ..."
if [ ! -d ui/node_modules ]; then
  (cd ui && npm ci --no-audit --no-fund)
fi
(cd ui && npm run build --silent)

# 3. Rust
echo "Собираю Rust ($PROFILE) ..."
CARGO_FLAGS=(-p encrypt-app --bins)
[ "$PROFILE" = "release" ] && CARGO_FLAGS+=(--release)
cargo build "${CARGO_FLAGS[@]}"
BIN_DIR="target/$PROFILE"

# 4. Bundle
APP="dist/$APP_NAME.app"
CONTENTS="$APP/Contents"
echo "Собираю $APP ..."
rm -rf "$APP"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Frameworks" "$CONTENTS/Resources"

fill_plist() { # шаблон, выход, затем пары KEY=VALUE
  local template="$1" out="$2"
  shift 2
  local text
  text="$(cat "$template")"
  local pair
  for pair in "$@"; do
    text="${text//@${pair%%=*}@/${pair#*=}}"
  done
  printf '%s\n' "$text" >"$out"
  plutil -lint -s "$out"
}

fill_plist resources/mac/Info.plist "$CONTENTS/Info.plist" \
  "BUNDLE_ID=$BUNDLE_ID" "VERSION=$VERSION" "MIN_MACOS=$MIN_MACOS"
cp "$BIN_DIR/encrypt" "$CONTENTS/MacOS/$APP_NAME"
# Интерфейс отдаётся по схеме encrypt://ui/ из Contents/Resources/ui (docs/ipc.md).
ditto ui/dist "$CONTENTS/Resources/ui"

# ditto сохраняет симлинки и атрибуты фреймворка.
ditto "$CEF_DIR/$FRAMEWORK_NAME" "$CONTENTS/Frameworks/$FRAMEWORK_NAME"

# Суффиксы имён и идентификаторов helper-ов, которые ищет CEF.
HELPERS=(
  ":"
  " (GPU):.gpu"
  " (Renderer):.renderer"
  " (Plugin):.plugin"
  " (Alerts):.alerts"
)
for entry in "${HELPERS[@]}"; do
  suffix="${entry%%:*}"
  id_suffix="${entry#*:}"
  helper_name="$APP_NAME Helper$suffix"
  helper_app="$CONTENTS/Frameworks/$helper_name.app"
  mkdir -p "$helper_app/Contents/MacOS"
  fill_plist resources/mac/Helper-Info.plist "$helper_app/Contents/Info.plist" \
    "HELPER_NAME=$helper_name" "HELPER_ID=$BUNDLE_ID.helper$id_suffix" \
    "VERSION=$VERSION" "MIN_MACOS=$MIN_MACOS"
  cp "$BIN_DIR/encrypt-helper" "$helper_app/Contents/MacOS/$helper_name"
done

# 5. Ad-hoc подпись изнутри наружу (для локального запуска; Developer ID — этап 9).
echo "Подписываю (ad-hoc) ..."
codesign --force --sign - --timestamp=none "$CONTENTS/Frameworks/$FRAMEWORK_NAME"
for entry in "${HELPERS[@]}"; do
  codesign --force --sign - --timestamp=none "$CONTENTS/Frameworks/$APP_NAME Helper${entry%%:*}.app"
done
codesign --force --sign - --timestamp=none "$APP"
codesign --verify --deep --strict "$APP"

echo "Готово: $APP ($(du -sh "$APP" | cut -f1))"

if [ "$OPEN" -eq 1 ]; then
  open "$APP"
fi
