# Finch for Android

Podcasts and internet radio, on the phone and in the car through Android Auto.
One app covers both. It uses the same Rust library as the desktop Finch
(`../crates/finch-core`), with screens made for Android.

## Layout

- `rust/`: the bridge to `finch-core`. One call, `Native.call(method, json)`; every method is in `rust/src/api.rs`.
- `app/src/main/java/.../play/`: playback, the lock screen, and Android Auto (`CarLibrary.kt`, `PlaybackService.kt`).
- `app/src/main/java/.../ui/`: the phone screens (Compose).
- `app/src/main/java/.../work/`: downloads and background checks for new episodes.
  Which downloads to fetch, keep and remove is decided in `rust/src/keep.rs`.
- What only the phone has (playlists, episodes from podcasts nobody subscribed to) is in `mobile.json`, beside the shared library file.
- `tools/icons.py`: makes the icon drawables from Phosphor.

## Build

Needs the Android SDK (API 36), an NDK, and Rust with the
`aarch64-linux-android` and `x86_64-linux-android` targets.

    ./gradlew :app:assembleDebug      # also builds the Rust part
    ./gradlew :app:assembleRelease    # small version, as published

## Test

    (cd rust && cargo test)                               # library, queue, playlists, automatic downloads, voice matching, cut-off downloads
    (cd rust && cargo test --test phone -- --ignored)     # the live directories
    ./gradlew :app:connectedDebugAndroidTest              # on a phone or emulator, as a car would use it

`ListsTest` is playlists and downloads; `CarTest` is an ordinary drive; `TroubleTest` is tunnels, dead stations, long pauses and the
sleep timer, and takes two minutes because it waits for real.

The phone tests use their own library folder and a server on the phone itself.
Gradle removes the app afterwards, so don't run that last one on a phone whose Finch you use.

## Rules to keep

- Downloads is the Shows page with only what's downloaded: the same grid, order and covers, and a podcast's own page inside.
- One tap marks an episode as played, with Undo. Marking a whole podcast stays in its menu and asks first.
- A podcast's page has one Resume at the top: the episode stopped most recently.
- The car shows four tabs at most, so playlists are inside its Shows tab.

## Before a release

- Raise `versionCode` and `versionName` in `app/build.gradle.kts`.
- Published versions are signed with the webhookstudios Android key, read from `~/.config/webhookstudios/android-release.properties`
  (or the file `ANDROID_RELEASE_KEY` names). It isn't in the project. Android only installs an update signed with the same key, so
  it has to be kept. Without it, a build is signed for trying out, and can't replace a published one.
- Publish it as `android-v<version>` in the Finch repository, never as the latest release: that one is the desktop app's, which Grove looks for.
- `PoliciesPage.kt` has to stay in step with the desktop `app/src/policies.rs`.
- Android Auto hides apps from outside the Play Store until "Unknown sources" is on. Settings, In the car explains it.

## See the car screen on the PC

`tools/car-screen.sh` opens Google's Desktop Head Unit for a phone on USB (`wide`, `1080p`, `6in`
and `rotary` give other screens). The tool comes from the SDK package `extras;google;auto`. On the
phone it needs USB debugging, Android Auto's developer mode, "Unknown sources", and
"Start head unit server" from the menu in Android Auto's settings.

## Not here yet

- The desktop's music library.
- A trip in a real car, or the car screen below with a phone plugged in. The emulator has no
  real Android Auto, so the car side is tested through the same media browser a car uses.
