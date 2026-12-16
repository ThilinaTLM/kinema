# Phase 1: responsive layout

Back to the [decision record](README.md).

The goal is that every main view works from 360×780 (phone) to 1440×900 and
up, with no overlap or cut-off. Desktop at its current sizes must look the
same as today. All of this can be built and checked on Linux.

## Current state

- `theme::layout::breakpoints` has `COMPACT` 900, `INSPECTOR` 1040 and `WIDE`
  1100. Their doc comments name constants that no longer exist
  (`COMPACT_ACTIONS_BELOW`, `TRANSFER_DETAIL_MIN_WIDTH`).
- Width decisions read the **window viewport**:
  - The header goes icon-only below `WIDE` (`main_window/mod.rs`, `header.rs`).
  - Search is 180–440 px wide.
  - Detail actions go icon-only below `COMPACT`, and the hero poster is 14 %
    of the width, clamped to 160–240.
  - Streams shows its inspector at a frame of 1040 or more, and a bottom dock
    below that.
  - The Browse grid has `max(2, …)` columns.
  - The player dock and the help overlay lay out from the viewport.
- **Fixed widths that don't fit a phone:**
  - `SHEET_WIDTH` 560, `POPOVER_WIDTH` 380 and the Transfers panel at 352.
  - The Settings sidebar (176) plus label (112) plus control (280).
  - The player's Up-next card (320), help column (300) and diagnostics (360).
- `ACTION_COLUMN` (400) has no production use and can be deleted.
- **Hit targets:** the largest control token is 32 (`CONTROL`). There is no
  44 or 48 token.
- **Windows:** the main window's minimum is 960×600. Settings is 860×600
  (minimum 720×480). The player is 1100×680 (minimum 720×440).

## Size classes and density

**D1.** Responsive layout needs two independent inputs:

| Input | Values | Derived from | Changes |
| --- | --- | --- | --- |
| `SizeClass` | `Compact` < 600, `Medium` < 840, `Expanded` ≥ 840 (width, logical px) | The viewport, each frame | Structure: what is shown, stacked or collapsed |
| `Density` | `Pointer`, `Touch`, `Tv` | The device, at startup (desktop: `Pointer`; Android phone or tablet: `Touch`; Android TV: `Tv`). The lab and the driver force it with `--density` | Metrics: control and row heights, hit slop, type step, insets, focus visibility |

**Options considered:**

1. **Size classes plus density (recommended).** Structure follows space, and
   metrics follow the input device. A tablet in landscape gets the expanded
   structure with touch metrics. A TV at 960×540 logical gets the expanded
   structure with TV metrics.
2. **Fluid only** (flex, min and max widths). This is simpler, but it can't
   change structure, for example collapsing search or turning the Streams
   inspector into a sheet.
3. **Density switched by the last input event.** This would make layout jump
   when a desktop user touches a touchscreen once. We don't do that. A desktop
   touchscreen keeps `Pointer` metrics, and touch still works through the
   gesture mapping.

The `Metrics`, `SizeClass` and adaptive components themselves are built in
the [component library](../component-library.md). This page covers how views
use them.

**Where it lives** (rules of the
[design system](../../architecture/design-system.md)):

- `ui/theme/layout.rs` gains `SizeClass::for_width(Pixels)`, a pure function
  with tests. It replaces the existing `breakpoints`. `INSPECTOR` and
  `WIDE` map onto `Expanded` thresholds, or stay as named view breakpoints
  where a view really needs its own.
- `ui/theme` gains `Density` and a `Metrics` struct (like `Palette`), read
  with `theme::metrics(cx)`. It holds `control`, `control_sm`, `row`,
  `icon_target`, `page_inset`, `toolbar_height`, `min_target` and a type
  step. `Metrics::pointer()` must equal today's values, which a test pins.
  `touch()` and `tv()` use 48 for targets.
- Primitives take their sizes from `Metrics` instead of `size::CONTROL`
  directly. The `design_tokens` scan still applies: the values live in
  `theme`.
- Views read the size class from the viewport for page structure. Nested
  panes (the Streams inspector, the Settings content) use the **width of
  their container**, so a pane inside a split behaves like a narrow window.

## Per-view layout

| View | Compact (phone) | Medium (tablet portrait, small window) | Expanded (desktop, tablet landscape, TV) |
| --- | --- | --- | --- |
| [Header](#header) | Scope icon · kind · search **icon** · Filters icon · overflow ⋯ | Search field shrinks; global capsule partly in ⋯ | As today |
| Browse grid | 2–3 columns from the poster size; inset 12–16 | Column formula unchanged | Unchanged |
| Discover search | Groups stack; "Show more" full width | Unchanged | Unchanged |
| Detail hero | Backdrop band, then poster (≈ 120) beside title and meta; story column full width below; primary action full width | Poster beside story column | Unchanged |
| Detail sections | Details columns wrap to one; cast and similar grids reflow by min width | Reflow | Unchanged |
| Streams | Filters collapse into one **Filters** sheet; two-line rows (release, then tags and size); play controls in the bottom dock (exists) | Bottom dock (exists) | Inspector at ≥ 1040 (exists) |
| Sheets (welcome, quit, subtitle search) | Full-width sheet, full height on phones | `SHEET_WIDTH` capped to viewport − inset | Unchanged |
| Popovers (Transfers, notifications) | A bottom sheet | Capped width | Unchanged |
| Menus | Anchored, with touch-height rows; a long menu scrolls | Same | Unchanged |
| Toasts | Full width minus inset, below the header | Same | Unchanged |
| Settings | A route: section list → section page (master/detail collapses) | Sidebar + content, label above control | Unchanged |
| Player chrome | One-row dock: time, seek, play, a ⋯ menu for tracks, speed and the rest; help overlay hidden | Dock wraps to two rows | Unchanged |

### Header

**D2.** On compact widths the 52 px floating header keeps one language and one
row:

```
[◎ scope] [Movies|Series]            [🔍] [⚙ Filters•] [⋯•]
```

- Search collapses to an icon button. Activating it expands the field over the
  header's center and trailing slots, with a close button. Esc, Back or
  clearing the field collapses it.
- The global capsule (Open local file, Refresh, Transfers, notifications,
  Settings) folds into the overflow menu. The ⋯ button carries the **combined
  badge** (unread count, active transfers), so status is never lost.
- Detail and Streams: Back, title (clamped to one line) and ⋯.

**No bottom navigation bar or rail.** Kinema has one top-level split
(Discover or Library), which is already the scope chip. A tab bar or rail would
reopen a settled direction for no gain.

Alternative: move the kind control into the Filters sheet on compact. That
saves 128 px, but it hides a primary control. Decide with the wireframe.

### TV

**D3.** TV uses the **expanded structure with `Density::Tv`**:

- 48 dp targets.
- One type step up (TV is read at about 3 m).
- An overscan-safe page inset (Android TV guidance: 48 dp horizontal, 27 dp
  vertical).
- **Focus is always visible.** Today the ring shows only after keyboard input
  (`last_input_was_keyboard`).
- Hover-only reveals become focus reveals. Poster cards already reveal on
  focus.

A separate "10-foot UI" (rows of carousels, as in Leanback) is not proposed.
Carousels are not used in Kinema, and the grid already works with arrow keys.

### Windows become routes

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

### Desktop window minimum

Lower the main window's minimum (today 960×600) to the compact minimum
(proposed 360×480). This makes every layout reachable by resizing on desktop,
so the code paths are used and tested on desktop rather than only on devices.

## Accessibility gaps to fix in this phase

These are known from the driver:

- The kind tab list has no name.
- The Settings sidebar tabs have empty names.
- "Watched status unavailable" is not focusable on TV.
- `detail-live-window-tmdb-movie-streams` does not start in the driver.

## Verification

- `sweep` on every main scene, with the density forced per profile (`touch`
  for phone and tablet, `tv` for TV). The exit criteria are in the
  [README](README.md#exit-criteria-per-phase).
- `diff` of desktop screenshots before and after, for each scene.
- Pure tests for `SizeClass::for_width`, `Metrics::pointer()` equal to
  today's tokens, and the column formulas.
- The driver needs `--density` passed through to `ui-probe`. That is a small
  driver change, covered by `test_uidriver.py`.
