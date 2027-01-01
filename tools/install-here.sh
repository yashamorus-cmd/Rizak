#!/usr/bin/env bash
# Ставить Rizak із розпакованого архіву для поточного користувача: програма й пункт у меню.
# Без прав адміністратора; повторний запуск оновлює. Прибрати: видалити три файли, названі наприкінці.
set -euo pipefail
cd "$(dirname "$0")"

bin="$HOME/.local/bin/rizak"
apps="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$(dirname "$bin")" "$apps" "$icons"
# mv замінює файл цілком, навіть якщо стара версія зараз запущена
install -m 755 rizak "$bin.new"
mv -f "$bin.new" "$bin"
install -m 644 rizak.svg "$icons/rizak.svg"
sed "s|@BIN@|\"$bin\"|" rizak.desktop > "$apps/rizak.desktop"
update-desktop-database "$apps" 2>/dev/null || true
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
echo "Встановлено: $bin"
echo "Пункт меню: $apps/rizak.desktop"
echo "Значок: $icons/rizak.svg"
