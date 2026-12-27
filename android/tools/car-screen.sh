#!/usr/bin/env bash
# Opens Google's Desktop Head Unit (a pretend car screen) for a phone on USB.
#
#   tools/car-screen.sh              720p car screen
#   tools/car-screen.sh wide         any layout from the tool's config folder:
#                                    720p, 1080p, wide, 6in, rotary, touchpad ...
#
# On the phone first: Android Auto settings, the menu at the top right,
# "Start head unit server".
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
sdk="$(sed -n 's/^sdk\.dir=//p' "$here/local.properties" 2>/dev/null || true)"
sdk="${sdk:-$HOME/Android/Sdk}"
adb="$sdk/platform-tools/adb"
unit="$sdk/extras/google/auto"
port=5277

if [ ! -x "$unit/desktop-head-unit" ]; then
  echo "The Desktop Head Unit isn't installed. Install it with:"
  echo "  $sdk/cmdline-tools/latest/bin/sdkmanager 'extras;google;auto'"
  exit 1
fi

layout="${1:-720p}"
config=""
for name in "default_$layout" "$layout" "${layout}_720p"; do
  if [ -f "$unit/config/$name.ini" ]; then config="$unit/config/$name.ini"; break; fi
done
if [ -z "$config" ]; then
  echo "No layout called \"$layout\". There are:"
  ls "$unit/config" | sed 's/\.ini$//; s/^/  /'
  exit 1
fi

# It needs libc++, which Ubuntu doesn't install by default. The NDK has a copy.
if ldd "$unit/desktop-head-unit" | grep -q 'libc++.*not found'; then
  libs="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/linux-x86_64/lib/x86_64-unknown-linux-gnu 2>/dev/null | tail -1)"
  if [ -z "$libs" ]; then
    echo "libc++ is missing. Install it with: sudo apt install libc++1 libc++abi1"
    exit 1
  fi
  export LD_LIBRARY_PATH="$libs${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi

# Phones on USB only, so a running emulator is never picked by mistake.
phones="$("$adb" devices -l | awk '/ usb:/ {print $1, $2}')"
if [ -z "$phones" ]; then
  echo "No phone found. Plug it in with a USB cable that carries data, unlock it,"
  echo "and turn on USB debugging in Developer options."
  exit 1
fi
serial="$(awk '$2 == "device" {print $1; exit}' <<<"$phones")"
if [ -z "$serial" ]; then
  echo "The phone is plugged in but hasn't allowed this computer yet."
  echo "Unlock it and tap Allow on the USB debugging question."
  exit 1
fi

"$adb" -s "$serial" forward "tcp:$port" "tcp:$port" >/dev/null
trap '"$adb" -s "$serial" forward --remove "tcp:$port" 2>/dev/null || true' EXIT

echo "Opening the car screen. Keep the phone unlocked for the first connection."
echo "If it closes at once, start the head unit server on the phone again:"
echo "Android Auto settings, the menu at the top right, \"Start head unit server\"."
echo "Type \"screenshot name.png\" here to save a picture, or \"quit\" to close it."

# Sound-system chatter is left out, so real messages can be seen. Pictures
# are saved in dist/car/.
mkdir -p "$here/dist/car"
cd "$here/dist/car"
"$unit/desktop-head-unit" --adb="$port" --config="$config" \
  2> >(grep --line-buffered -vE 'ALSA|[Jj]ack|Cannot connect to server' >&2)
