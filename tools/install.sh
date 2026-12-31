#!/usr/bin/env bash
# Збирає Rizak і ставить його для поточного користувача: програма й пункт у меню.
# Повторний запуск оновлює; відкрите вікно допрацює на старій версії.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --locked -p rizak

bin="$HOME/.local/bin/rizak"
apps="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$(dirname "$bin")" "$apps" "$icons"
# mv замінює файл цілком, навіть якщо стара версія зараз запущена
install -m 755 target/release/rizak "$bin.new"
mv -f "$bin.new" "$bin"
install -m 644 assets/rizak.svg "$icons/rizak.svg"
sed "s|@BIN@|\"$bin\"|" assets/rizak.desktop > "$apps/rizak.desktop"
update-desktop-database "$apps" 2>/dev/null || true
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
echo "Встановлено: $bin"
