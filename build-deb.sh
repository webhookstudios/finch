#!/bin/sh
# Builds dist/finch-player_<version>_<arch>.deb from a release build. Needs cargo and dpkg-deb.
#
# The app is Finch, but Ubuntu already has an unrelated package and command named 'finch',
# so this package and its command are 'finch-player' (the same as Finch 1.x, which this
# version replaces; it keeps the same library and settings files).
#
#   /usr/bin/finch-player        the program (one file; fonts and icons are built in)
#   /usr/share/applications/     the menu entry
#   /usr/share/icons/hicolor/    the app icon
set -e

ROOT="$(cd "$(dirname "$0")" && pwd)"
PKG=finch-player
APP_ID=io.github.webhookstudios.Finch
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1 | sed 's/-/~/')"
ARCH="$(dpkg --print-architecture)"

cargo build --release -p finch --manifest-path "$ROOT/Cargo.toml"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
install -d "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
    "$STAGE/usr/share/icons/hicolor/scalable/apps" "$STAGE/usr/share/icons/hicolor/256x256/apps" \
    "$STAGE/usr/share/doc/$PKG"
install -m 755 "$ROOT/target/release/finch-player" "$STAGE/usr/bin/finch-player"
install -m 644 "$ROOT/packaging/linux/$APP_ID.desktop" "$STAGE/usr/share/applications/"
install -m 644 "$ROOT/packaging/linux/$APP_ID.svg" "$STAGE/usr/share/icons/hicolor/scalable/apps/"
install -m 644 "$ROOT/app/assets/finch-256.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/$APP_ID.png"

cat > "$STAGE/usr/share/doc/$PKG/copyright" <<EOT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Finch
Source: https://github.com/webhookstudios/finch

Files: *
Copyright: $(date +%Y) webhookstudios
License: GPL-2+
 On Debian systems, the full text of the GNU General Public License
 version 2 can be found in /usr/share/common-licenses/GPL-2.

Files: fonts (built into the program)
Copyright: 2023 The Young Serif Project Authors; 2015 The Public Sans Project Authors
License: OFL-1.1

Files: libraries (built into the program)
Copyright: their authors
License: MIT, Apache-2.0, MPL-2.0, ISC
 Finch's Credits window (Policies > Credits) lists them. Symphonia's source
 (MPL-2.0) is at https://github.com/pdeljanov/Symphonia.
EOT
chmod 644 "$STAGE/usr/share/doc/$PKG/copyright"

# Sound goes through ALSA (PipeWire and PulseAudio both provide it). The window needs EGL and
# xkbcommon, loaded when Finch starts. The glibc floor is whatever this build machine linked
# against, so official builds are made on an older system (see .github/workflows/release.yml).
GLIBC="$(objdump -T "$STAGE/usr/bin/finch-player" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -1)"
cat > "$STAGE/DEBIAN/control" <<EOT
Package: $PKG
Version: $VERSION
Architecture: $ARCH
Maintainer: webhookstudios <354619278+webhookstudios@users.noreply.github.com>
Installed-Size: $(du -sk "$STAGE/usr" | cut -f1)
Depends: libc6 (>= $GLIBC), libgcc-s1, libasound2t64 | libasound2, libegl1, libxkbcommon0, libwayland-client0 | libx11-xcb1
Recommends: xdg-desktop-portal, pipewire-alsa | pulseaudio
Section: sound
Priority: optional
Homepage: https://webhookstudioapps.netlify.app
Description: Music, podcasts and internet radio
 Finch plays your music library, finds and follows podcasts, and tunes in to
 internet radio. Browse your albums, artists and songs; search for shows or
 see what's popular, subscribe, and get new episodes in one list. Download
 episodes to listen offline, line them up in Up Next, change the speed, and
 pick up where you left off. Browse thousands of radio stations by country
 and genre, and star your favorites.
 .
 Part of the Sedge family of webhookstudios apps.
EOT

mkdir -p "$ROOT/dist"
OUT="$ROOT/dist/${PKG}_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT" >/dev/null
echo "Built $OUT"
