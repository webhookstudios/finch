# Finch

Music, podcasts and internet radio for Linux, Windows and Mac.

## Download

Get the newest version from the **[latest release](https://github.com/webhookstudios/finch/releases/latest)**:

| System | File | How to install |
|---|---|---|
| Windows 10/11 | `Finch-<version>-windows-x64-setup.exe` | Open it and follow the steps. |
| Mac (Apple Silicon or Intel) | `Finch-<version>-mac-universal.dmg` | Open it and drag Finch to Applications. |
| Linux (Ubuntu 22.04 or newer) | `finch-player_<version>_amd64.deb` | Open it with your software installer, or `sudo apt install ./finch-player_<version>_amd64.deb`. Grove also installs and updates it. |

The Windows and Mac files aren't signed yet, so the first time you open them your system asks you to confirm.
On Windows choose **More info**, then **Run anyway**. On a Mac, open Finch once, then go to
**System Settings › Privacy & Security** and choose **Open Anyway**.

## How it's built

- `crates/sedge-kit` — the shared Sedge look for egui apps (themes from sedge-design's
  themes.json, Young Serif + Public Sans, Phosphor icons, theme picker). Fireside's Rust
  version is meant to use it too.
- `crates/finch-core` — feeds, Apple podcast search/charts, Radio Browser, library + settings.
  Reads and writes the same `library.json` / `settings.json` as Finch 1.x, with the same
  episode ids, so existing libraries carry over.
- `crates/finch-audio` — pure-Rust playback: symphonia decoding (MP3, AAC/M4A, Ogg Vorbis,
  FLAC, WAV), cpal output, pitch-keeping speed change, streaming with Range seeks, ICY titles.
- `app` — the egui app (binary `finch-player`).

No GStreamer, mpv or other system media libraries are needed. On Linux the only runtime
library is ALSA's `libasound2`, which every desktop already has.

## Develop

    cargo run -p finch

Test without touching a real library: `FINCH_DATA_DIR`, `FINCH_CONFIG_DIR`, `FINCH_CACHE_DIR`.
Screenshot mode: `FINCH_SHOT=<dir> FINCH_SHOT_PAGES="new,discover,radio,play:0,radio-play"`.

`.cargo/config.toml` points pkg-config at `.devshim/` because this PC lacks `libasound2-dev`;
delete both once that package is installed.

## Build and package

- Linux: `./build-deb.sh` → `dist/finch-player_<version>_<arch>.deb`. The glibc it needs is
  that of the build machine, so release builds come from CI on Ubuntu 22.04.
- Windows and Mac: `.github/workflows/release.yml` builds them on GitHub (Inno Setup installer;
  `.app` in a `.dmg` per Mac chip). A `v*` tag puts every file in a draft release.
- Icons: `cargo run -p render-icon -- app/assets/finch.svg packaging/icons all`.

The Mac app is ad-hoc signed only, and the Windows installer is unsigned, so both show the
system's "unknown developer" step until they're signed (Apple Developer ID + notarization; a
Windows code-signing certificate).
