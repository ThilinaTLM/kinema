# Responsive layout, touch and D-pad input, and Android

**Status:** Accepted (direction) · Draft (design) · **Area:** UI / platform

This folder replaces the earlier `mobile-platforms.md` (which set the direction)
and `responsive-layout.md`.

| Page | Covers |
| --- | --- |
| [responsive.md](responsive.md) | Phase 1: size classes, density, layout of each view from phone to TV |
| [input.md](input.md) | Phase 2: touch, D-pad focus navigation, soft keyboard, Back |
| [android.md](android.md) | Phase 3: our GPUI Android backend, the app shell, platform services, playback, packaging, TV |

## Problem

Users want Kinema on Android phones, tablets and Android TV. Kinema is a
desktop app, and three things stand in the way:

1. **The layout only works at desktop widths.** The main window's minimum
   width is 960 px (`main.rs`). Below about 1100 px the Browse toolbar
   overlaps itself, and at phone width its controls collide (see the baseline
   below).
2. **Input assumes a mouse and keyboard.** Controls are 28–32 px, while touch
   and TV need 48 dp. Context menus open only with a right-click or the Menu
   key. Streams play on a double-click. Tooltips and the seek-bar preview
   appear only on hover. Arrow keys move focus inside a view but never between
   views or regions.
3. **GPUI has no Android platform.** `gpui_platform::current_platform` has
   arms only for macOS, Windows, Linux/FreeBSD and wasm. Zed closed its
   "gpui: On Android" issue as not planned (zed#43207, July 2026).

## Decision already taken (direction)

- Target **Android phones, tablets and Android TV**. iOS is out of scope for
  now.
- Build **our own GPUI platform backend** for Android, on the same
  `gpui-pre =0.3.9`. We don't adopt a fork with a different GPUI ("one GPUI"
  is a settled direction).
- Work in this order. Phases 1 and 2 are checked on Linux with the
  [UI driver](../../architecture/development.md#ui-driver) and GPUI
  interaction tests, and they improve the desktop app too. Device work starts
  only in phase 3.

```mermaid
flowchart LR
  CL["Component library<br/>(separate proposal,<br/>all platforms)"] --> P1["1 · Responsive layout<br/>per-view layouts"] --> P2["2 · Input models<br/>touch gestures, D-pad<br/>focus, soft keyboard, Back"]
  P2 --> P3["3 · Android<br/>GPUI backend, app shell,<br/>platform services, playback, TV"]
  P0["3a · Cross-compile gate<br/>(cfg-gate desktop-only deps)"] -.-> P3
```

Phase 1 builds on the [component library](../component-library.md)
proposal. That is a platform-wide effort, desktop first, to make Kinema's
primitives reusable, composable and adaptive. It also holds the mobile- and
TV-specific components this work needs (bottom and action sheets, the route
host, the overlay scroll indicator).

Step 3a (making the workspace type-check for `aarch64-linux-android`) has no
UI dependency. It can start in parallel, as an early warning for dependency
problems.

## Current state

- **Layout:** there are three width breakpoints (`COMPACT` 900,
  `INSPECTOR` 1040, `WIDE` 1100 in `theme::layout::breakpoints`), all read
  from the window viewport. There is no size class, input mode or density
  concept. The compact Detail path (< 900) can't run on desktop because the
  window minimum is 960.
- **Touch in GPUI 0.3.9:** the core already has `PlatformInput::Touch`,
  `LongPress`, `TouchDrag` and `Pinch`, a gesture recognizer (a tap is
  synthesized as a mouse down/up, and a pan becomes a `ScrollWheelEvent` with a
  touch phase), `ScrollPhysics::android()`, soft-keyboard, inset, back-handler
  and lifecycle hooks on `PlatformWindow`. No pinch recognizer exists. The
  Linux backend emits no touch events.
- **Accessibility:** GPUI publishes AccessKit trees on Linux, Windows and
  macOS. `accesskit_android` exists, but it is pre-1.0 and on a newer
  `accesskit` than our lockfile.

### Baseline sweep (2026-12-16)

These are `uidriver sweep` findings on current `main`. They are review
evidence, not a baseline file.

| Scene | phone | phone-land. | tablet | tablet-land. | tv | desktop |
| --- | --- | --- | --- | --- | --- | --- |
| `browse-live` | 29 (11 overlap) | 21 (5 overlap) | 36 (4 overlap) | 30 | 23 (1 overlap) | 1 |
| `detail-live-window-tmdb-series` | 19 (4 overlap, 1 cut-off) | 15 | 20 | 20 | 16 (1 not-focusable) | 0 |

- The remaining findings are `small-target`, which is expected until touch
  metrics exist.
- On Browse, the toolbar search field overlaps the kind tabs, Filters and the
  global capsule.
- On Detail, Back overlaps the global capsule, and a toast is cut off at phone
  width.
- The kind tab list (`Movies`/`Series`) has no accessible name at any size.
- On TV, "Watched status unavailable" can't take focus.

The `detail-live-window-tmdb-movie-streams` scene would not start in the
driver. That needs a look in phase 1.

## Key decisions to make

Each one is discussed on its page. The recommendations are summarized here.

| # | Decision | Recommendation | Page |
| --- | --- | --- | --- |
| D1 | How views adapt | **Window size classes** (compact < 600, medium < 840, expanded) plus a separate **density** (pointer, touch, TV) chosen by device, not by size | [responsive](responsive.md#size-classes-and-density) |
| D1a | How components get sizes and pane widths | Through the [component library](../component-library.md): a **`Metrics` global** per density, a **`Pressable` base**, and **`container_query`** (already in GPUI 0.3.9) for panes | [component library](../component-library.md#recommendation-steps) |
| D2 | Compact navigation | **No bottom bar or rail.** The scope stays a header chip. That keeps the settled "no tab bars, no left rail" rule | [responsive](responsive.md#header) |
| D3 | TV layout | The **expanded layout with TV density** (larger type, 48 dp targets, overscan-safe inset, always-visible focus), not a separate UI | [responsive](responsive.md#tv) |
| D4 | Settings and player on single-window platforms | **Decided (2026-12-16):** in-window routes on Android only; desktop keeps separate windows | [responsive](responsive.md#windows-become-routes) |
| D5 | D-pad navigation | **Spatial focus navigation** as a fallback below each view's own arrow handling | [input](input.md#d-pad-and-spatial-focus) |
| D6 | Where the backend lives | A **first-party workspace crate** (`gpui-android`) with no Kinema knowledge. The app calls `Application::with_platform` on Android, so `gpui_platform` needs no patch | [android](android.md#backend-location) |
| D7 | Activity model | **GameActivity** via `android-activity`, for IME support | [android](android.md#app-shell) |
| D8 | Embedded playback on Android | **libmpv rendering into an Android `SurfaceView`** under a transparent GPUI surface, with `hwdec=mediacodec`. Android only: Linux, Windows and macOS keep the GPU-surface renderer unchanged. Awaiting confirmation | [android](android.md#embedded-playback) |
| D10 | `unsafe` in `gpui-android` | **Decided (2026-12-16):** allowed, with the same rules as `kinema-mpv` | [android](android.md#backend-location) |
| D11 | Desktop main-window minimum | **Decided (2026-12-16):** lower it from 960×600 to about 360×480 | [responsive](responsive.md#desktop-window-minimum) |
| D9 | Shipping libmpv | Android has no system libmpv, so the APK must bundle it. **Blocked on the licensing review** in [desktop releases](../desktop-releases.md) | [android](android.md#libmpv-and-licensing) |

## Exit criteria per phase

- **Phase 1:** `sweep` on the main scenes (Browse, Library, search, Detail
  movie and series, Streams, Settings, sheets and the player dock) has no
  `overlap`, `cut-off` or `unlabeled` findings at any profile. Under the touch
  and TV densities (a lab flag), there are no `small-target` findings either.
  Desktop screenshots at 1440×900 are unchanged (`diff`).
- **Phase 2:** GPUI interaction tests cover tap, long-press menus, pan
  scrolling, scrub and Back. On the `tv` profile, every action in the main
  flows (Browse → Detail → Streams → Play, Settings, Library toggles) is
  reachable with arrows, Enter and Back only, focus is always visible, and
  there are no `not-focusable` findings.
- **Phase 3:** each milestone in [android.md](android.md#milestones) has
  native evidence from a named emulator or device. A compiling APK is not
  support.

## Open questions

- Should the crate `kinema-desktop` be renamed (`kinema-app`) once it also
  builds the Android app, or should it keep its name?
- Distribution: sideloaded APK, F-Droid or Google Play? Play requires 16 KB
  page-size support for app updates from 1 February 2027, and it has content
  policies on debrid or torrent apps that need a read.
- Should the driver's sweep run in CI (software Vulkan), comparing finding
  counts rather than pixels?
- Do we want HTML wireframes for the compact header, Detail and Streams before
  building phase 1? The [proposal rules](../README.md#html-wireframes) allow
  them in this folder.
