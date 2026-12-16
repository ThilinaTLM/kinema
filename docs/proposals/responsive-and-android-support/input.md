# Phase 2: input models

Back to the [decision record](README.md).

The goal is that every action works by touch alone and by D-pad (arrows,
Enter/OK, Back) alone, as well as by mouse and keyboard today.

## What GPUI 0.3.9 gives us

Everything here is in `vendor/gpui-pre`:

- **Events:** `PlatformInput::Touch` (with id, phase, position and force),
  `LongPress`, `TouchDrag` and `Pinch`. A touch is hit-tested once, when it
  starts.
- **Gesture recognizer** (`gestures.rs`):
  - A **tap is synthesized as a mouse down/up**, so `on_click` works.
  - A pan becomes a `ScrollWheelEvent` with a touch phase.
  - A long press becomes `LongPressEvent`, and a drag becomes `TouchDragEvent`.
  - `ScrollPhysics::android()` exists.
  - **Pinch is not recognized.**
  - `PlatformGestures::native_recognizers()` is declared but never called.
- **Window hooks:** soft keyboard show and hide, text-input state,
  `WindowInsets`, a back handler, and `AppLifecyclePhase` with an Android
  mapping.
- The Linux backend emits no touch events. On Linux, touch is tested through
  **GPUI interaction tests** (`ui-probe-test`), not the driver.

The upstream design note says taps should not synthesize mouse events in the
long run. If upstream changes that, our components would need explicit tap
handlers. Keeping our own touch handling behind primitives limits that cost.

## Touch

| Today (pointer) | Touch equivalent | Where |
| --- | --- | --- |
| Right-click or Menu key opens a context menu (cards, episodes, streams, transfers, inputs) | **Long press** opens the same menu at the touch point. On compact widths, it opens as a bottom action sheet | `menu/context.rs`, a single change in the primitive |
| Double-click a stream row plays | **Tap selects and shows the Play dock**, and the Play button plays. A double tap is not used | `detail/streams.rs` |
| Hover reveals the poster overlay | No reveal on touch. Title and facts are on Detail, one tap away. The Library toggle is always visible already | `blocks/poster_card.rs` |
| Tooltips on icon-only buttons | Long press on an icon button shows the tooltip; that is the Android convention. Accessible names exist already | `primitives/tooltip.rs`, `button.rs` |
| Tooltip with the full stream release name | Two-line rows (phase 1), and the full name in the dock | Streams |
| Hover seek preview in the player | The time bubble shows **while scrubbing** | `player/dock.rs` |
| Click on video toggles pause, double-click toggles fullscreen, right-click pauses | **Tap toggles the chrome.** Double tap on the left or right third seeks −10/+10 s. Play and pause are on a button. Fullscreen is the only mode on Android | `player/window.rs` |
| Pointer auto-hide over video | Chrome hides after `CHROME_IDLE` | `player/controls.rs` |
| Mouse wheel (`SmoothWheel`) | Pan with `ScrollPhysics::android()`. `SmoothWheel` already leaves pixel deltas alone | `motion/wheel.rs` |
| Scrollbar thumb drag (6–10 px) | An overlay scrollbar shows while panning and is not a target. A fast-scroll thumb could follow later | `scroll_area.rs` |
| Volume slider | Hidden on Android, where the hardware volume keys apply | `player/volume.rs` |
| Drag-and-drop of subtitle files | Not available. The "Add file" picker covers it | player |
| Type-to-search | Not available. Search is a button | Browse |

**Rules to add to the design system when this ships:**

- No action may be reachable **only** through hover, a right-click, a double
  click or a shortcut. That has been true for the keyboard, and it now applies
  to touch.
- Every target meets `Metrics::min_target`. The visual can be smaller than the
  hit area; GPUI hit areas are element bounds, so use padding.
- Gesture code lives in primitives (`ContextMenu`, `ScrollArea`, `Slider`,
  `Button`). Views don't handle raw `Touch` events.

## D-pad and spatial focus

**D5.** Today, Tab and Shift+Tab follow registration order, and arrow keys
are handled per view (the Browse grid, season tiles, segmented controls,
menus). From the Browse grid, Up does not reach the header, and stream rows
have no arrow handling at all. A remote has only arrows, OK and Back.

**Options considered:**

1. **Spatial navigation as a fallback (recommended).** When a view does not
   handle an arrow key, move focus to the nearest focusable element in that
   direction, by geometry from the last painted frame. Views that know better
   (the grid's row and column movement, menus) handle the key first and stop
   propagation.
2. **Explicit focus graphs per view.** Precise, but every new control must be
   wired by hand, which is fragile.
3. **Tab order only.** Unusable with a remote.

**Design notes for option 1:**

- A pure scoring function (direction, overlap, distance) lives in
  `ui/focus` with unit tests. It is UI geometry, not domain policy, so it
  stays in `kinema-desktop`.
- Focusable elements record their bounds when painted. That needs a small
  registry fed from prepaint, keyed by `FocusHandle`. **Uncertain:** whether
  GPUI 0.3.9 exposes enough to do this without a vendor patch. Find out first.
- **Focus groups:** the header, the page and an open overlay. Spatial moves
  stay inside an open sheet or menu (the focus trap exists). From the top row
  of the page, Up moves into the header.
- **Scroll into view:** moving focus to an item outside the viewport scrolls
  it fully into view. The grid does this already, and Detail sections and
  Streams need it too.
- **Back:** the Android Back key (`KEYCODE_BACK`, and the TV remote) maps to
  the existing Back action. It closes the top overlay first, then the route.
  On Browse it does what Android expects: it moves the app to the background,
  and never quits while work is active.
- **Media keys** (play/pause, FF/RW on remotes) map to the player's actions.
  The mapping is in phase 3.

## Text input

- Search, Settings fields and the subtitle search need the soft keyboard.
  `TextInput` already implements GPUI's input handler. The Android backend
  routes IME composition into it. Focusing a field shows the keyboard, and
  blurring it hides the keyboard.
- **Insets:** the keyboard covers the bottom part of the window.
  `WindowInsets` is used to keep the focused field and any bottom sheet above
  it.
- On TV, text entry uses the system IME as well. Voice search is out of scope.

## Verification

- GPUI interaction tests (`--features ui-probe-test`) with simulated `Touch`
  sequences cover: a tap on each primitive, a long-press menu, pan scrolling
  without `SmoothWheel` glides, scrub, and Back closing overlays then routes.
- The driver at `--profile tv --density tv` covers a scripted traversal of the
  main flows with arrows, Return and Escape only, checking `[focused]` and the
  visible ring in screenshots at each step.
- `sweep` shows no `not-focusable` findings.
