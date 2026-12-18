#!/usr/bin/env bash
# Скачивает CEF той версии, которую требует crate `cef` из Cargo.toml,
# в third_party/cef/<версия CEF>/cef_macos_<arch>/ (папка игнорируется git).
#
# Использование:
#   scripts/download-cef.sh                # для текущей архитектуры
#   scripts/download-cef.sh --target x86_64-apple-darwin
#   scripts/download-cef.sh --force        # перекачать заново
#
# Утилита export-cef-dir (из cef-rs) ставится в third_party/tools той же версии,
# что и crate cef.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"

TARGET=""
FORCE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --target) TARGET="$2"; shift 2 ;;
    --force) FORCE=1; shift ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "Неизвестный аргумент: $1" >&2; exit 2 ;;
  esac
done

# Полная версия crate cef из Cargo.lock, например 158.1.1+158.0.7 -> CEF 158.0.7.
[ -f Cargo.lock ] || cargo generate-lockfile --quiet
CEF_RS_VERSION="$(awk '/^name = "cef"$/ { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)"
case "$CEF_RS_VERSION" in
  *+*) ;;
  *) echo "Не нашёл версию crate cef в Cargo.lock (получено: '$CEF_RS_VERSION')" >&2; exit 1 ;;
esac
CEF_VERSION="${CEF_RS_VERSION#*+}"

if [ -z "$TARGET" ]; then
  case "$(uname -m)" in
    arm64) TARGET="aarch64-apple-darwin" ;;
    x86_64) TARGET="x86_64-apple-darwin" ;;
    *) echo "Неподдерживаемая архитектура: $(uname -m)" >&2; exit 1 ;;
  esac
fi
case "$TARGET" in
  aarch64-apple-darwin) CEF_ARCH="aarch64" ;;
  x86_64-apple-darwin) CEF_ARCH="x86_64" ;;
  *) echo "Неподдерживаемый target: $TARGET" >&2; exit 1 ;;
esac

DEST="third_party/cef/$CEF_VERSION/cef_macos_$CEF_ARCH"
FRAMEWORK="$DEST/Chromium Embedded Framework.framework"

if [ -d "$FRAMEWORK" ] && [ "$FORCE" -eq 0 ]; then
  echo "CEF $CEF_VERSION ($TARGET) уже скачан: $DEST"
  exit 0
fi

TOOLS="third_party/tools"
EXPORT_CEF_DIR="$TOOLS/bin/export-cef-dir"
# cargo install ничего не делает, если эта версия уже стоит.
echo "Проверяю export-cef-dir $CEF_RS_VERSION в $TOOLS ..."
cargo install export-cef-dir --version "=$CEF_RS_VERSION" --locked --root "$TOOLS" --quiet

echo "Скачиваю CEF $CEF_VERSION ($TARGET) в $DEST ..."
mkdir -p "$(dirname "$DEST")"
"$EXPORT_CEF_DIR" --force --target "$TARGET" "$DEST"

if [ ! -d "$FRAMEWORK" ]; then
  echo "После скачивания нет $FRAMEWORK" >&2
  exit 1
fi
echo "Готово: $DEST"
