#!/usr/bin/env bash
# Складає Rizak.app для macOS (процесори Apple й Intel разом) і архів у теці dist. Запускати на macOS.
# Програму не підписано: під час першого запуску macOS спитає дозволу (праве клацання → «Відкрити»).
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --format-version 1 --no-deps --locked | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rizak"))')
python3 tools/make_licenses.py --check
# Обидва процесори — однією командою: cargo ділить ядра між ними, і спільні частини збираються один раз.
# Найстаріші системи, для яких Rust узагалі збирає: 10.12 на процесорах Intel і 11 на процесорах Apple.
# 10.12 задано для обох навмисно: для Apple rustc сам піднімає її до 11.0. Нижче це перевірено на готових файлах.
MACOSX_DEPLOYMENT_TARGET=10.12 cargo build --release --locked -p rizak --target aarch64-apple-darwin --target x86_64-apple-darwin
check_min_macos() {
    local found
    found=$(otool -l "target/$1/release/rizak" | awk '/LC_BUILD_VERSION|LC_VERSION_MIN_MACOSX/ {inside=1} inside && ($1 == "minos" || $1 == "version") {print $2; inside=0}')
    [ "$found" = "$2" ] || { echo "$1: найстаріша macOS — «$found», а має бути $2" >&2; exit 1; }
}
check_min_macos aarch64-apple-darwin 11.0
check_min_macos x86_64-apple-darwin 10.12
# до macOS 11 немає UniformTypeIdentifiers: якщо її приєднано не «слабко», програма там не запуститься
otool -L target/x86_64-apple-darwin/release/rizak
otool -L target/x86_64-apple-darwin/release/rizak | grep UniformTypeIdentifiers | grep -q weak || { echo "UniformTypeIdentifiers приєднано не слабко: на macOS до 11 програма не запуститься" >&2; exit 1; }

app="dist/Rizak.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/rizak" target/aarch64-apple-darwin/release/rizak target/x86_64-apple-darwin/release/rizak
chmod 755 "$app/Contents/MacOS/rizak"
cp assets/rizak.icns "$app/Contents/Resources/rizak.icns"
cp LICENSE THIRD-PARTY.txt "$app/Contents/Resources/"
sed "s|@VERSION@|$version|g" assets/Info.plist > "$app/Contents/Info.plist"
# Підпис «для себе» (без сертифіката): без нього macOS 11+ відмовляє словами «немає привілеїв відкрити програму».
# Попередження про невідомого розробника лишається — його знімає лише платний сертифікат Apple.
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
# ditto зберігає права й будову .app; звичайний zip її псує
ditto -c -k --keepParent "$app" "dist/rizak-$version-macos.zip"
echo "Архів: dist/rizak-$version-macos.zip"
