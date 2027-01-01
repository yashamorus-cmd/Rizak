#!/usr/bin/env bash
# Складає Rizak для Linux у теці dist: архів .tar.gz (будь-яка система) і пакунок .deb (Debian, Ubuntu, Mint).
# Нічого не встановлює: лише збирає програму й складає файли.
#   tools/package.sh            архів і, якщо є dpkg-deb, пакунок .deb
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

version=$(cargo metadata --format-version 1 --no-deps --locked | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rizak"))')
arch=$(uname -m)
name="rizak-$version-linux-$arch"
python3 tools/make_licenses.py --check
# у повідомленнях про збій лишаються шляхи до коду; без цього з програмою роздавалася б назва домашньої теки того, хто складає
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~" cargo build --release --locked -p rizak

rm -rf "dist/$name" "dist/deb"
mkdir -p "dist/$name"
install -m 755 target/release/rizak "dist/$name/rizak"
install -m 644 assets/rizak.svg assets/rizak.desktop LICENSE THIRD-PARTY.txt README.md "dist/$name/"
install -m 755 tools/install-here.sh "dist/$name/install.sh"
tar -C dist -czf "dist/$name.tar.gz" "$name"
echo "Архів: dist/$name.tar.gz"

command -v dpkg-deb >/dev/null || { echo "dpkg-deb немає: пакунок .deb не складено"; exit 0; }
case "$arch" in x86_64) deb_arch=amd64 ;; aarch64) deb_arch=arm64 ;; *) deb_arch=$arch ;; esac
# найновіша libc, якої вимагає сама програма: на системі зі старішою вона не запуститься.
# Беремо з програми, а не з цього комп'ютера: від нього залежить лише те, які функції в неї потрапили.
libc=$(objdump -T target/release/rizak | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sort -uV | tail -1 | cut -d_ -f2)
[ -n "$libc" ] || { echo "не вдалося дізнатися потрібну версію libc (потрібен objdump)" >&2; exit 1; }
echo "Потрібна libc $libc або новіша. Щоб програма йшла на старіших системах, складайте її на старішій системі."
root="dist/deb"
install -Dm 755 target/release/rizak "$root/usr/bin/rizak"
install -Dm 644 assets/rizak.svg "$root/usr/share/icons/hicolor/scalable/apps/rizak.svg"
install -Dm 644 LICENSE "$root/usr/share/doc/rizak/copyright"
install -Dm 644 THIRD-PARTY.txt "$root/usr/share/doc/rizak/THIRD-PARTY.txt"
# права задаємо самі: від umask того, хто складає, вони залежати не мають
install -d -m 755 "$root/usr/share/applications" "$root/DEBIAN"
sed 's|@BIN@|rizak|' assets/rizak.desktop | install -m 644 /dev/stdin "$root/usr/share/applications/rizak.desktop"
# вікно, OpenGL і клавіатуру програма підвантажує під час запуску, тож ldd їх не показує — перелічуємо самі
cat > "$root/DEBIAN/control" <<EOF
Package: rizak
Version: $version
Architecture: $deb_arch
Maintainer: Rizak <https://github.com/yashamorus-cmd/Rizak>
Section: graphics
Priority: optional
Homepage: https://github.com/yashamorus-cmd/Rizak
Depends: libc6 (>= $libc), libgcc-s1, libxkbcommon0, libegl1, libgl1, libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0, libdbus-1-3
Recommends: xdg-desktop-portal, zenity
Description: Редактор креслень для лазера, ЧПК і плотера
 Відкриває DXF, SVG, PLT і PDF, перевіряє й лагодить контури, розкладає деталі,
 показує шлях променя й записує креслення. Вільна програма, GPL-3.0-or-later.
EOF
dpkg-deb --root-owner-group --build "$root" "dist/rizak_${version}_$deb_arch.deb" >/dev/null
rm -rf "$root"
echo "Пакунок: dist/rizak_${version}_$deb_arch.deb"
