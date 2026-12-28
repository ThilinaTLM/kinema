# Phase 3: Android

Back to the [decision record](README.md).

None of this is built, and nothing here is a support claim. Everything was
found by reading the code (no `cargo check --target aarch64-linux-android` has
been run yet). Milestone 3a turns these findings into compiler evidence.

## Workspace shape

```mermaid
flowchart TB
  subgraph android["Android APK"]
    Shell["kinema-android<br/>(cdylib: android_main, JNI glue)<br/>+ android/ Gradle project, manifest, Kotlin shim"]
    Backend["gpui-android<br/>(Platform, PlatformWindow, dispatcher,<br/>input, IME, a11y; no Kinema knowledge)"]
    Mpv["libmpv.so + FFmpeg<br/>(bundled, see licensing)"]
  end
  Shell --> App["kinema-desktop (lib)<br/>views, controllers, adapters;<br/>cfg(target_os = android) services"]
  Shell --> Backend
  App --> Core["kinema-core"]
  App --> KMpv["kinema-mpv"]
  Backend --> GPUI["gpui-pre 0.3.9 (vendored)<br/>+ gpui-pre-wgpu renderer, cosmic-text"]
  KMpv -. dlopen .-> Mpv
```

## Windows become routes

**D4.** Android has one window per activity. Two of Kinema's three window
kinds become **in-window routes** there:

- **Settings and About:** a full-screen route with its own Back target. The
  welcome sheet is already an overlay in Main.
- **Player:** a full-screen route over Main. It keeps one player per
  session, but Android shows only one at a time.

Desktop keeps separate windows. The views are already `Render` entities, so
the host changes, not the view. The window-specific behavior (the tray,
close-to-background with `hide_window`, the single Settings instance) stays
desktop-only. This changes the UI rule "Settings and About share one separate
window", which needs an update in [ui.md](../../architecture/ui.md) when it
ships.

## Backend location

**D6.** The options:

1. **A first-party workspace crate `crates/gpui-android` (recommended).** It
   implements `Platform`, `PlatformWindow`, `PlatformDispatcher` and
   `PlatformDisplay`, reuses `WgpuRenderer` and `CosmicTextSystem` from
   `gpui-pre-wgpu`, and has no Kinema knowledge. That makes it upstreamable
   later. On Android, the app builds `Application::with_platform(..)`, so
   `gpui_platform` (registry only, with no Android arm) is simply not a
   dependency on Android and needs no vendoring.
2. **A vendored patch to `gpui-pre-platform`** that adds an Android arm. This
   is more patch surface for no gain over option 1.
3. **Adopt a fork** (`itsbalamurali/gpui-mobile`, `longbridge/gpui-mobile`).
   Forks track other GPUI versions, and the first one is offered under GPL,
   AGPL or Apache-2.0. That breaks "one GPUI". We may **study** it (using its
   Apache-2.0 option) as prior art.
4. **Upstream first.** Zed closed Android as not planned, and its mobile work
   lists Android under "Later". We can't wait for it.

**Size:** `Platform` has about 57 required methods, `PlatformWindow` about
42, the dispatcher 5 and the text system 11 (reused). The Linux backend is
about 11.8k LOC across X11 and Wayland. A minimal single-window Android
backend is estimated at **3–5k LOC of Rust plus a small Kotlin or Java
shim**. That is a judgement, not a measurement.

**The `unsafe` rule:** today only `kinema-mpv` may use `unsafe`. Creating a
raw-window handle from an `ANativeWindow` and JNI calls need it, so
`gpui-android` would be the **second crate allowed `unsafe`**, with
`unsafe_op_in_unsafe_fn` denied and FFI in one module. Wrapping the safe APIs
of `ndk` and `jni` keeps this small. This changes an architecture rule; it
was **approved on 2026-12-16** (D10).

## What the backend must do

| Area | Approach | Risk |
| --- | --- | --- |
| Event loop and dispatcher | `android-activity` main loop; `ALooper` wake for `dispatch_on_main_thread`; a thread pool for background work | Medium |
| Surface and renderer | `ANativeWindow` → `WgpuRenderer::new` (Vulkan, GLES fallback by wgpu). The renderer already handles surface loss on Android `TerminateWindow` and replacement | Medium: the surface is destroyed on every background and recreated on resume |
| Scale and insets | `AConfiguration` density → scale factor; system bars, cutouts and IME → `WindowInsets` | Low |
| Input | `MotionEvent` → `Touch` (the core recognizer turns these into taps, pans, long presses); `KeyEvent` → keys with `is_held` from the repeat count (patch 0012 field); D-pad and remote media keys; Back → `set_back_handler` | Medium |
| Text and IME | **GameActivity**'s `InputConnection` bridge → GPUI `InputHandler` (composition, selection) | High: IME is where ports usually break |
| Fonts | Inter and JetBrains Mono are bundled already, via `add_fonts`. fontdb has no Android system font discovery, so we also need a bundled fallback for CJK and emoji (size and licence to decide) | Medium |
| Lifecycle | `onPause`/`onStop` → `AppLifecyclePhase`; stop rendering without a surface; persist nothing new (state is already in SQLite and settings) | Medium |
| Accessibility | `accesskit_android`, pre-1.0 and on a newer `accesskit` than our lock (0.24 vs 0.25). Requires an `accesskit` bump in vendored GPUI | Medium |
| Kinema patches | 0010/0011 `hide_window` → unsupported (false), 0013 hide cursor → no-op, 0001/0002 GPU-surface paint → see [playback](#embedded-playback) | Low |
| Prompts | `prompt_for_paths` → Storage Access Framework; returns `content://` URIs, not paths (see below) | Medium |

## App shell

**D7.**

- **Activity:** use `android-activity` with **GameActivity**. NativeActivity
  has no IME, and the crate recommends GameActivity for the long term.
- **Build:** use `cargo-ndk` to build the `cdylib` into `jniLibs/`, and a
  plain **Gradle** project (`crates/kinema-android/android/`) to build the
  APK. `cargo-apk` is deprecated, and `xbuild` calls itself unmaintained.
- **Targets:** `aarch64-linux-android` first, then `x86_64-linux-android` for
  the emulator. 32-bit ARM is out of scope.
- **Page size:** build every `.so`, including libmpv and FFmpeg, with 16 KB
  page alignment. Play requires it for updates from 1 February 2027.
- `cargo run -p kinema-desktop --locked` must keep working unchanged on
  desktop. The Android build is an added command, documented in
  [development](../../architecture/development.md) when it ships.

## Platform services in `kinema-desktop`

Every desktop-only dependency gets a `cfg(not(target_os = "android"))` gate
and an Android counterpart. **Milestone 3a** is getting this to type-check.

| Service | Desktop today | Android |
| --- | --- | --- |
| Tray, close-to-background | `tray-icon` (no Android module, **does not compile**) | Not applicable. Leaving Main = background |
| Sleep inhibition | `keepawake` (**`compile_error!`** on Android) | `FLAG_KEEP_SCREEN_ON` while playing |
| Media session | `souvlaki` (compiles to an empty stub) | A `MediaSession` via the Kotlin shim, for notification controls and remote keys |
| Credentials | `keyring` v1 (no Android store) | Android Keystore. Either `android-native-keyring-store` (Keystore + SharedPreferences, needs Kotlin init) or our own small Keystore bridge. Secrets stay in OS secure storage, so the rule holds |
| TLS | `reqwest` → `rustls-platform-verifier` | Needs its JNI initialization (`init_with_env`) at startup |
| Data, cache and media paths | `directories` (falls back to Linux conventions) | `Context.getFilesDir()`, `getCacheDir()`, `getExternalFilesDir()` passed in at startup |
| Open a local file | GPUI `prompt_for_paths` | SAF `ACTION_OPEN_DOCUMENT` → `content://` URI → file descriptor → mpv `fd://`. That is plausible but unverified |
| Reveal in file manager | `xdg-open`, `open`, `explorer` | Hidden |
| External players | `Command` with an argument list | An `ACTION_VIEW` intent with the loopback URL and a MIME type (mpv-android, VLC). The rule "argument lists, never shell strings" holds |
| Loopback media server | `axum` on 127.0.0.1 | Same, plus a **network-security config** that allows cleartext to 127.0.0.1 only. Serving and acquisition while the app is in the background need a **foreground service** (`mediaPlayback` or `dataSync`), or Android kills them |
| Native notifications | GPUI `show_system_notification` | Notification channel through the shim, keeping the same allowlist |
| Reduced motion | Portal, registry, NSWorkspace | `Settings.Global.ANIMATOR_DURATION_SCALE == 0` |

## Embedded playback

**D8.** Today the embedded player renders mpv with the `vo=libmpv` render API
(desktop GL or EGL), shares frames with wgpu through Vulkan external memory,
and **presentation is gated to Intel Mesa**. None of that interop exists on
Android, and `hwdec()` would wrongly return `videotoolbox` there. mpv's
documentation ties `hwdec=mediacodec` to `vo=gpu --gpu-context=android` or
`vo=mediacodec_embed`, which render into an Android `Surface`, not into the
render API.

**Options:**

1. **A video `SurfaceView` under a transparent GPUI surface (recommended).**
   mpv renders with `vo=gpu-next` and the Android GPU context, or with
   `mediacodec_embed`, into its own `SurfaceView`. GPUI draws the chrome on a
   transparent surface above it. This is how mpv-android works, and it gives
   hardware decoding with zero copies. The cost: GPUI does not own the video
   pixels, so chrome over video is composited by Android (fine for scrims
   and the dock), and video can't be drawn inside GPUI layouts (for example
   a mini player).
2. **The render API into a GPUI texture** through `AHardwareBuffer` interop.
   This keeps one path across platforms. It needs a new GLES ↔ Vulkan interop
   per GPU vendor (Adreno, Mali), and whether mediacodec hwdec stays
   zero-copy under the render API is unknown. Highest risk.
3. **Copy-back** (`mediacodec-copy` plus CPU upload). Simple, but it
   contradicts the settled "no CPU-readback fallback" rule and costs battery.
   It is acceptable **only as a bring-up spike**, never shipped.
4. **Media3/ExoPlayer.** It would lose mpv's subtitle rendering, track
   handling and the shared playback code. That means two players to maintain.

Option 1 reopens the settled direction "embedded playback uses the
GPU-surface renderer only" **for Android only**. It was **decided on 2026-12-16**
(D8): option 1, on Android only. When it ships, the rule moves into
[playback](../../architecture/playback.md).
HDR on Android is out of scope, as on desktop.

## libmpv and licensing

**D9.**

- Android has no system libmpv, so the APK **must bundle** `libmpv.so` and
  FFmpeg, for example from mpv-android's build scripts.
- The development rule says never to bundle libmpv until the licensing review
  in [desktop releases](../desktop-releases.md) is done. Kinema is Apache-2.0,
  and mpv is GPLv2+ (LGPLv2.1+ with `-Dgpl=false`, which turns some features
  off).
- **Phase 3 can build and test on devices without distributing anything.**
  Publishing an APK waits for the review.

## Android TV

- **Manifest:** the `LEANBACK_LAUNCHER` intent filter, a 320×180 banner, and
  `android.hardware.touchscreen` and `android.software.leanback` both with
  `required="false"`, so one APK serves phones and TV.
- `Density::Tv` is chosen when `UiModeManager` reports television. Phase 2
  makes everything reachable by D-pad, as TV requires.
- Remote media keys go to the player. Back follows the
  [input rules](input.md#d-pad-and-spatial-focus).

## Milestones

Each milestone needs native evidence: a named device or emulator, the Android
version, a capture, and the steps.

| # | Milestone | Evidence |
| --- | --- | --- |
| 3a | `cargo check --target aarch64-linux-android -p kinema-core -p kinema-desktop` with the cfg gates; then in CI | CI job |
| 3b | `gpui-android` renders a design-lab scene in the emulator, with touch, rotation, background and resume | Emulator capture |
| 3c | The app shell: Browse, Detail and Streams on a phone, with the keyring, paths, TLS and SAF working | Device run |
| 3d | Embedded playback (D8) with hwdec on one Adreno and one Mali device; progress and resume | Device run, per GPU |
| 3e | TV: install on Android TV or Google TV hardware; D-pad traversal of the main flows; remote media keys | Device run |
| 3f | Packaging and distribution, after D9 and the distribution decision | Release review |

## Open questions

- **Spatial focus:** can bounds be collected without a GPUI patch? (See
  [input](input.md#d-pad-and-spatial-focus).)
- **Font fallback:** which CJK and emoji fallback fonts, what APK size, and
  which licences?
- **Background work:** will Android's background limits let acquisition keep
  running while the user watches in an external player, or must that
  always be a foreground service with a visible notification?
- **Storage:** is the managed media folder in app-specific external storage
  (deleted on uninstall, no permission needed) or chosen by the user through
  SAF? This interacts with the
  [media storage options](../media-storage-options.md).
- **CI:** will we have an emulator job (x86_64, software GPU) for 3b, or only
  manual device runs?
