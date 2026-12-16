# Design system

The desktop UI uses one design system. It defines tokens, layers, components and
motion, and every pixel in the app goes through it. [UI](ui.md) covers product
rules (what screens do). This page covers **how to build them**.

Values in the code are authoritative: `crates/kinema-desktop/src/ui/theme/` and
`ui/motion/` contain tests that pin the tables below. If you change a value,
update the test and this page in the same change.

Naming follows shadcn/ui, adapted for a desktop media app. **`primary`** is the
brand orange, **`accent`** is the neutral hover/highlight fill, and
**`selection`** is the brand-tinted selected fill. All sizes are logical px.

## Hard rules

Every hard rule is a **MUST**. The `tests/design_tokens.rs` source scan enforces
most of them.

1. **No raw style literals outside `ui/theme`.** Do not write `px(..)`, `rgb(`,
   `rgba(`, `hsla(`, `Hsla {`, `.opacity(<number>)`, literal `.text_size(` or
   `.font_weight(`, or `Duration::from_*` used as UI timing anywhere in
   `ui/{primitives,blocks,views,motion}`.
2. **No GPUI shorthand sizing or color helpers** (`.p_2()`, `.gap_4()`,
   `.text_xs()`, `.rounded_md()`, `white()`, `black()`, …). Use
   `.p(space::S8)`, `.rounded(radius::MD)`, `.text(TextSize::Sm)` and so on.
3. **Animate only through `ui::motion` presets.** Only `ui/motion` may call
   `Animation::new`, `with_animation`, `with_spring` or `SpringConfig`.
4. **Respect the layer order** (below). Primitives and blocks never import
   `crate::controllers` or `ui::views`. Primitive type names never use domain
   words (poster, stream, episode, watched, library).
5. **Use semantic tokens, not lookalike values.** Pick the token for its
   *meaning* (`muted_foreground` for metadata, `input` for an essential control
   edge), even when another token has the same value today.
6. **Never hand-pick interaction colors.** Derive hover and pressed states with
   `Palette::hover/pressed/primary_hover/primary_pressed` or
   `motion::interaction`.
7. **Every interactive primitive meets the [accessibility checklist](#accessibility-checklist).**
8. **Text over artwork always sits on a `scrim` or `chip_on_art` backing.**

The single escape hatch is a same-line comment that gives the reason:

```rust
.w(px(0.5)) // token-exempt: sub-pixel seam between GPU surface and chrome
```

The scan reports the number of exemptions. Keep it near zero, and prefer adding
a token. Test code (`#[cfg(test)]` modules, `*tests.rs`, `fixtures.rs`) is exempt.

## Layers

```mermaid
flowchart TD
  T["ui/theme<br/>tokens: color, type, space, size, metrics, radius,<br/>elevation, opacity, layout, motion values"] --> M["ui/motion<br/>presets, AnimateExt, Presence, Tween, springs"]
  T --> P
  M --> P["ui/primitives<br/>generic, accessible, animated"]
  P --> B["ui/blocks<br/>media/app compositions"]
  B --> V["ui/views<br/>pages and windows"]
  P --> V
  C["controllers<br/>orchestration, no rendering"] <-- "entities / events" --> V
```

A layer may depend only on the layers above it.

| Layer | May use | Must not |
| --- | --- | --- |
| `theme` | Pure values and functions | Build GPUI elements |
| `motion` | `theme` | Contain literals (it is scanned too) |
| `primitives` | `theme`, `motion` | Use domain vocabulary or types; touch controllers or views |
| `blocks` | primitives, `theme`, `motion`, `crate::artwork`, `kinema-core` types | Touch controllers or view types |
| `views` | Everything above; `theme::layout::<view>` for metrics | Own domain policy (that belongs in `kinema-core`) |
| `controllers` | `ui::theme` preference types only | Render anything |

### Where a new thing goes

```mermaid
flowchart TD
  Q1{"A value: color, size,<br/>alpha, duration?"} -- yes --> TH["ui/theme (right module,<br/>doc comment)"]
  Q1 -- no --> Q2{"An animation?"}
  Q2 -- yes --> MO["existing preset, or a new<br/>preset in ui/motion/transition.rs"]
  Q2 -- no --> Q3{"Generic, with no media words?"}
  Q3 -- yes --> PR["ui/primitives"]
  Q3 -- no --> Q4{"Used by more than one view?"}
  Q4 -- yes --> BL["ui/blocks"]
  Q4 -- no --> VI["that view's module;<br/>metrics in theme::layout::&lt;view&gt;"]
```

## Tokens

### Color: `theme::color::Palette`

`Palette` is a flat struct of semantic tokens, read with `theme::palette(cx)`.
It has two modes: `Palette::dark()` and `Palette::light()`. `Palette::cinema()`
is used by the player window and is always dark.

| Group | Token | Dark | Light | Use for |
| --- | --- | --- | --- | --- |
| Surfaces | `background` | `#0B0C0E` | `#F3F3F5` | Window canvas, grid, detail body |
| | `surface` | `#131418` | `#FFFFFF` | Toolbar, sidebar, action column |
| | `card` | `#1B1D22` | `#FFFFFF` | Raised cards and posters |
| | `popover` | `#202228` | `#FFFFFF` | Opaque menu, popover and sheet surface |
| | `muted` | `#1B1D22` | `#E4E5EA` | Placeholder and skeleton fill |
| Text | `foreground` | `#F2F3F5` | `#111215` | Titles, body |
| | `muted_foreground` | `#B3B8C1` | `#4B505A` | Facts, metadata |
| | `subtle_foreground` | `#8C929D` | `#5E646F` | Hints, captions, disabled ink |
| | `primary_text` | `#FF9B72` | `#A83B12` | Links, selected labels |
| Actions | `primary` | `#FF7A45` | `#B54118` | Brand action fill (scarce: one primary action per context) |
| | `primary_foreground` | `#21130D` | `#FFFFFF` | Ink on `primary` and its states |
| | `secondary` | `#24272D` | `#EAEAEE` | Neutral control fill at rest |
| | `accent` | `#2D3037` | `#E1E2E7` | Neutral hover/highlight fill |
| | `selection` | `#FF7A45` @ 16 % | `#B54118` @ 10 % | Brand-tinted selected fill |
| Lines | `border` | white @ 8 % | `#111215` @ 10 % | Decorative structural edge |
| | `input` | `#646A75` | `#868C97` | Essential control boundary (≥ 3:1) |
| | `ring` | `#FF9B72` | `#B54118` | Focus ring; never derived from artwork |
| Status | `success` | `#46C98A` | `#1B7045` | Ready, cached, serving |
| | `warning` | `#F2A33A` | `#9A5400` | Quota, stale, partial |
| | `destructive` | `#FF6B6B` | `#B32626` | Failures, danger |
| Effects | `shadow` | black @ 32 % | `#111215` @ 14 % | Soft shadows (through `elevation` only) |
| | `overlay` | black @ 60 % | `#0B0C0E` @ 40 % | Modal and backdrop dimming; does not guarantee text contrast |
| Media | `scrim` | `#0B0C0E` @ 92 % | same | Text-bearing scrim over artwork |
| | `chip_on_art` | `#0B0C0E` @ 80 % | same | Chip backing over artwork |
| | `poster_edge` | white @ 6 % | black @ 8 % | 1 px inner poster edge |
| | `rating` | `#F5C451` | `#8A5D00` | Star glyph and score |
| | `rating_on_art` | `#F5C451` | `#F5C451` | Rating ink on a dark chip over artwork |
| Brand | `brand_wash` | violet h 274° s 40 % l 46 % | same | Second hue of the Browse brand wash (the first is `primary`) |

`theme::transparent(color)` returns the same hue at zero alpha. Use it for
gradient endpoints so fades do not pass through grey.

**Derived states.** Hover and pressed colors are not stored. They are mixed in
sRGB with levels from `theme::opacity`:

| Method | Mix | Level |
| --- | --- | --- |
| `palette.hover(base)` | `base` → `foreground` | `HOVER_MIX` 0.05 |
| `palette.pressed(base)` | `base` → `foreground` | `PRESSED_MIX` 0.10 |
| `palette.primary_hover()` | `primary` → `foreground` | `PRIMARY_HOVER_MIX` 0.15 |
| `palette.primary_pressed()` | `primary` → black | `PRIMARY_PRESSED_MIX` 0.20 |

`palette.glass()` returns the translucent header material as `(fill, hover fill,
edge)`.

**Contrast guarantees.** Unit tests in `color.rs` enforce these in both modes.
New text-bearing tokens must be added to the tests.

- `foreground`, `muted_foreground` and `primary_text` reach 4.5:1 on
  `background`, `surface`, `card`, `popover` and `muted`.
- `success`, `warning` and `destructive` reach 4.5:1 on those surfaces. This
  holds for artwork-tinted palettes and on a 10 % status wash.
- `primary_foreground` reaches 4.5:1 on `primary` and on its hover and pressed
  states.
- `input` is the essential control boundary (≥ 3:1). `border` is decorative only
  and must never be the only thing that shows a control's edge.
- Every hex value is pinned by `dark_hex_values_match_the_token_table` and its
  Light counterpart.

**Artwork tinting.** `palette.tinted(Option<ArtworkPalette>, Mode)` washes the
four surfaces with the artwork's primary color, using clamped lightness. It sets
`selection` from the artwork's secondary color. **Brand stays brand:**
`primary*`, `primary_text` and `ring` are never recolored from artwork. `None`
returns the palette unchanged.

### Typography: `theme::typography`

Families: `UI_FAMILY` Inter and `MONO_FAMILY` JetBrains Mono (both bundled).

| `TextSize` | px / line | Typical use |
| --- | --- | --- |
| `Xs` | 11 / 14 | Captions, chips, counters |
| `Sm` | 12 / 16 | Facts, metadata, shortcuts; mono file names |
| `Base` | 13 / 18 | Body, button labels; `Semibold` for row titles |
| `Md` | 14 / 21 | Prose, synopsis |
| `Lg` | 15 / 20 | Headings, card hover title |
| `Xl` | 18 / 24 | Titles, sheet titles |
| `Xxl` | 30 / 36 | Display, detail title (`Bold`) |

`Weight`: `Regular` 400, `Medium` 500, `Semibold` 600, `Bold` 700.

`TypeExt` is implemented for any `Styled` element. `.text(TextSize)` sets the
size, line height and family, and **resets the weight to Regular**, so call
`.weight(..)`, `.mono()` and `.tabular()` **after** it.

- Use `.tabular()` for every numeric fact (sizes, durations, counts).
- `.clamp_lines(n)` wraps and ends with an ellipsis.
- Use uppercase only for `SERIES` and quality chips.
- Never shrink text to fit. Wrap it, truncate it with a tooltip, or scroll.

### Space and size

- `theme::space`: `NONE`, `S2`, `S4`, `S6`, `S8`, `S12`, `S16`, `S20`, `S24`,
  `S32`, `S48`. The number is the px value. Use only this scale for padding and
  gaps.
- `theme::size`: dimensions that do not depend on density.

| Group | Constants |
| --- | --- |
| Lines | `HAIRLINE` 1, `SUBPIXEL` 0.5 |
| Panels | `SHEET_WIDTH` 560, `POPOVER_WIDTH` 380, `ACTION_COLUMN` 400 |

- `theme::metrics`: everything that sizes interactive or page chrome (see
  below).

### Metrics and density: `theme::metrics`

`Density` (`Pointer`, `Touch`, `Tv`) is how the user points. It is chosen at
runtime, never by compile target, and selects one `Metrics` value. Read it with
`theme::metrics(cx)` (a `Copy`; never cache it across renders) and change it
with `theme::set_density(density, cx)`, which refreshes every window. The
shipped app always uses `Pointer`; the design lab takes `--density`.

**Sizes of controls, rows, chips, icons, targets, the focus ring and the page
and header insets come from `Metrics` only.** Pure helpers take the value as a
parameter (`browse::columns`, `detail::page_inset`); builders whose size the
caller may override store `Option<Pixels>` and resolve `None` at render
(`Icon::size`, `Carousel::inset`, `Toolbar::inset`, `MediaHero::frame`).

| Metric | Pointer | Touch | TV | Use |
| --- | --- | --- | --- | --- |
| `control(ControlSize::Sm)` | 28 | 48 | 48 | Inline and form controls |
| `control(ControlSize::Md)`, `toolbar_control()` | 32 | 48 | 56 | Prominent and header controls |
| `row` / `row_tall` | 32 / 56 | 48 / 72 | 56 / 80 | Menu and list rows; two-line rows |
| `chip` | 20 | 24 | 24 | Chips and badges (not targets) |
| `icon` / `icon_sm` | 16 / 14 | 20 / 16 | 24 / 20 | Glyphs |
| `icon_target` | 28 | 48 | 48 | Icon-only buttons and cells |
| `min_target` | 24 | 48 | 48 | Smallest hit target |
| `page_inset` (x / y) | 20 / 20 | 20 / 20 | 48 / 27 | Page sides / top and bottom; TV is the overscan-safe area |
| `toolbar_top()` = inset y; `toolbar_height()` = top + control Md; `page_top()` = height + inset y | 20, 52, 72 | 20, 68, 88 | 27, 83, 110 | Floating header |
| `focus_ring` | 2 | 2 | 3 | Ring width |
| `type_step` | 0 | 0 | 1 | `TextSize` steps added on TV |

- `ControlSize` is the height step of sizable controls (`Sm`, `Md`). Add a
  variant only when a component needs one.
- Touch `Sm` equals `Md` until hit areas can exceed the visual control.
- Rings drawn outside a host (`Button`, `Segmented`, `Switch`, `TextInput`) sit
  `space::S2 + focus_ring` out, so they stay layout-neutral at every density.
- **The type step is not applied yet.** `TypeExt::text` has no context;
  `Metrics::text(TextSize)` (`TextSize::stepped`) resolves it and will be used
  when TV layouts ship.
- Size classes (window width and height) are a separate axis and own page
  margins and structure; density owns targets.
- `Metrics::pointer()` is pinned by a test to the values above.

### Radius

- `theme::radius`: the base `RADIUS` is 8.

| Constant | px | Use |
| --- | --- | --- |
| `SM` | 4 | Chips, badges |
| `MD` | 6 | Controls, inputs, menu items, list-row hover |
| `LG` | 8 | Cards, posters |
| `XL` | 12 | Sheets, popovers, menus |
| `FULL` | 9999 | Pills and circles (instead of `rounded_full()`) |

Focus rings follow their host's radius.

### Elevation: `theme::elevation`

`sm`, `md`, `lg` and `xl` are functions of `&Palette` that return `Vec<BoxShadow>`.
They all have zero spread and use `palette.shadow`. **Separate layers by tone
first, and add a shadow only to raised things.**

| Fn | Offset / blur | Use |
| --- | --- | --- |
| `sm` | 0/2 · 8 | Raised surface at rest |
| `md` | 0/4 · 14 | Card hover |
| `lg` | 0/6 · 20 | Menus, popovers |
| `xl` | 0/12 · 36 | Sheets |

### Opacity: `theme::opacity`

These are named alpha and mix levels in `0..=1`. Each one is documented in
`opacity.rs`. **Snap to an existing level** if the value you need is within a
step of it, and add a new one only for a new meaning. The groups are:

- **State mixes:** `HOVER_MIX`, `PRESSED_MIX`, `PRIMARY_HOVER_MIX`, `PRIMARY_PRESSED_MIX`.
- **Surfaces:** `GLASS`, `OVERLAY_HOVER`, `CARD_TRANSLUCENT`, `SELECTED_HOVER`, `BADGE_WASH`.
- **Edges:** `ALERT_EDGE`, `SELECTED_EDGE(_STRONG)`, `EDGE_HOVER_GAIN`,
  `SELECTION_HOVER_GAIN`, `DESTRUCTIVE_EDGE`, `TRACK`.
- **Ink:** `INK_SOFT`, `INK_THUMB`, `INK_FAINT`, `INK_REFRESH`,
  `DISABLED_OVER_ART`, `SCROLLBAR_IDLE`.
- **Imagery and scrims:** `DIM_*`, `STATIC_PULSE`, `PULSE_MIN`, `SKELETON_*`,
  `POSTER_SCRIM_PEAK`, `PLAYER_SCRIM`, `HEADER_SCRIM`, `HERO_*`, `AMBIENT_*`,
  `ART_WASH_*`, `BRAND_WASH_*`, `CONTENT_FADE_MIN`.

### Layout: `theme::layout`

View-specific metrics are grouped by owner. Module-local `const` sizes in views
are not allowed. Write derived values as arithmetic of other tokens, for example
`layout::browse::SEARCH_GROUP_GAP = space::S24`.

| Group | Contents |
| --- | --- |
| `layout::GRID_GAP` | Poster grid and carousel gap |
| `layout::breakpoints` | Size-class boundaries: `MEDIUM` 600, `EXPANDED` 840 (width), `COMPACT_HEIGHT` 480 |
| `layout::thresholds` | Desktop-tuned view thresholds that predate size classes: `DETAIL_ACTIONS_COMPACT_BELOW` 900 (window), `STREAMS_INSPECTOR_MIN_FRAME` 1040 (content frame), `HEADER_COMPACT_BELOW` 1100 (window) |
| `layout::detail` | Page max width, hero, facts, episodes, seasons, similar, cast, Streams and stream-row metrics |
| `layout::browse` | Search widths, scrim ramp |
| `layout::settings`, `layout::transfers` | Window and popover sizes; Settings form control and list widths |
| `layout::player` | Window, dock, top bar, timeline, volume, help and diagnostics metrics |
| `layout::controls` | Primitive metrics that are not component sizes (choice tile, carousel slop, scrollbar, menu min width, indicator, toast width, accent, visible and log limits, count badge, switch track, notification list height) |
| `layout::overlay` | Overlay placement: `MARGIN` 8 (window edge clearance), `GAP` 6 (trigger to popover), `SHEET_TOP_CLEARANCE` 48 |

**Size classes.** `SizeClass { width, compact_height }` is the pure class of a
window or container. `WidthClass` is `Compact` (< 600), `Medium` (< 840) or
`Expanded` (≥ 840), and `compact_height` means a height below 480 (landscape
phones). Build it with `SizeClass::for_size(size)`, or `SizeClass::for_width(w)`
when height does not matter. New responsive decisions ask for a class, not a
width:

- **Page structure** follows the window: `layout::window_class(window)`, which
  reads `viewport_size()` (never `visual_viewport_bounds()`, which shrinks with
  a soft keyboard).
- **Pane structure** follows the pane: `primitives::adaptive(|container,
  window, cx| ..)` builds its content for the size its parent gave it, in the
  same frame, and passes `Container { size, class }`. It fills its parent
  (style it like a `div` to size it otherwise), and its content cannot size it,
  so never use it for shrink-wrapped content. The content is built in
  prepaint: work that must follow it (focusing a handle it creates) goes inside
  the closure. Tab order, hit-testing, keyed state and accessibility nodes
  work as for any child. A view builds its content in the closure through a
  `WeakEntity` it captures (`this.update(cx, |this, cx| ..)`). The Streams page
  (inspector versus dock) is built this way.

`layout::thresholds` keep today's desktop layout; a view moves from its
threshold to a size class when its responsive layout ships. The `adaptive` lab
scene shows the window class and panes of fixed widths.

### Motion values: `theme::motion`

| Group | Values |
| --- | --- |
| `duration` | `FAST` 90 ms, `NORMAL` 180 ms, `SLOW` 280 ms |
| `Ease` | `Linear`; `Out` (cubic, no overshoot); `InOut` (cubic, emphasized) |
| `delay` | `STAGGER` 30 ms (per successive row), `INTENT` 60 ms (hover intent) |
| `distance` | `SM` 4, `MD` 8, `LG` 12 px |

`theme::motion::timing` holds **interaction timings**. These are not animations,
and reduced motion does not affect them. They include `TOOLTIP_DELAY` 500 ms,
`SEARCH_DEBOUNCE` 300 ms, `SCROLLBAR_IDLE` 600 ms, `TYPEAHEAD_RESET` 700 ms,
`SKELETON_DELAY` 150 ms, `PULSE_PERIOD` 1600 ms, `COPIED_FEEDBACK` 1500 ms,
`SPIN_PERIOD` 1000 ms, `CHROME_IDLE` 2500 ms, `TOAST_TIMEOUT` 5 s,
`TOAST_ACTION_TIMEOUT` 10 s, and the
player and transfer sampling intervals. Any `Duration` that drives UI behavior
belongs here.

## Motion

### Presets: `ui::motion::transition`

A preset is `Transition { duration, ease, delay, effect }`, where `Effect` is one
of `None` (the caller drives the visual), `Fade`, `Rise(d)`, `Slide(axis, d)` or
`Lift(d)`. **Every animation uses one of these presets.**

| Preset | Duration · ease · delay | Effect | Use |
| --- | --- | --- | --- |
| `FEEDBACK` | FAST · Linear | None | Hover/pressed fills, toggles |
| `HOVER` | NORMAL · Out | Lift(SM) | State layers, card lift |
| `DISCLOSE` | NORMAL · Out | Fade | Disclosure panels, artwork fade-in |
| `POPUP_IN` / `POPUP_OUT` | NORMAL / FAST · Out | Rise(SM) | Popover, menu, tooltip |
| `CONTENT` | NORMAL · Out · STAGGER | Rise(MD) | Detail content landing after navigation |
| `COLUMN` | NORMAL · Out | Slide(X, LG) | Episodes ⇄ Streams, carousel paging |
| `CROSSFADE` | SLOW · Out | Fade | Backdrop changes, placeholder → content |
| `SHEET` | SLOW · Out | Rise(LG) | Modal sheet and scrim |
| `FLIGHT` | SLOW · InOut | None | Shared poster flight (geometry driven by the caller) |
| `CARD_OVERLAY` / `_OUT` | SLOW · Out · INTENT / NORMAL · Out | Rise(MD) | Poster-card scrim and rows |
| `WHEEL` | NORMAL · Out | None | One mouse-wheel notch gliding to its destination |

Under reduced motion, `motion::resolve(preset, cx)` returns zero duration and
zero delay. A test enumerates every preset to check this, so **add every new
preset to the test's `ALL` list.**

### Runtime: `ui::motion`

- `motion::reduced(cx)`, `motion::resolve(preset, cx)` and
  `motion::duration(preset, cx)` are the queries.
- **`AnimateExt`** on elements: `.animate_enter`, `.animate_exit`,
  `.animate_with(id, preset, cx, |el, t| ..)` for custom properties,
  `.animate_stable` (keeps element identity across states) and `.animate_loop`
  (pulses and sweeps; static under reduced motion). The result can no longer be
  styled, so apply styles first.
- **`Presence`** is the one open → closing → closed lifecycle for Popover, Menu,
  Sheet and Tooltip. Its exit timer is keyed by generation, so reopening during
  an exit cancels the stale close. Hosts keep the overlay mounted while
  `is_visible()`.
- **`interaction`**: `state_fill` (an interruptible keyed spring for rest → hover),
  `StateStyle` (rest/hover/pressed/focus-visible/disabled), `focus_ring(palette)`
  and `lerp_shadows`.
- **`Tween`** is one interruptible eased value for frame-driven animation.
  **`CardHover`** is the poster-card choreography.
- **`SmoothWheel`** smooths notched mouse wheels (`ScrollDelta::Lines`). GPUI
  applies each wheel event as one jump. A scroller keeps one `SmoothWheel` per
  handle, attaches `listener(handle, axis, ..)` with `on_scroll_wheel` on the
  element that tracks the handle, and paints `probe(handle)` in the same frame.
  The probe records the offset before GPUI scrolls. The listener runs right
  after GPUI's handler, undoes the jump and glides with `WHEEL`. Each reported
  line travels `layout::controls::WHEEL_LINE` (100 px per usual three-line
  notch, like Chrome on Windows) in every view; GPUI's own jump depends on the
  painting element's line height. Notches in one direction stack onto the
  destination, a reversal starts from the current offset, and destinations
  clamp to the scroll range. Touchpad (pixel) deltas, keyboard, scrollbar and
  programmatic scrolling stay direct; any of them moving the offset mid-glide
  makes the glide yield. Reduced motion applies the same distance at once.
  `ScrollArea`, `Carousel`, `Menu`, the Browse grid and Settings use it; new
  scrollers should too.
- Reduced motion is `Always` from Settings, or the OS preference under `System`
  (`theme::resolve_reduce_motion`). GPUI does not expose the OS preference, so
  `theme::watch_os_motion` (started once in `main`, never in tests) reads it on
  the background executor through `desktop_integration::reduced_motion` and
  applies readings on the UI thread with `theme::set_os_reduce_motion`. Linux
  asks the XDG desktop portal (`org.freedesktop.appearance` `reduced-motion`,
  or GNOME `enable-animations` = false) and follows `SettingChanged` live.
  Windows (`UISettings.AnimationsEnabled`) and macOS
  (`accessibilityDisplayShouldReduceMotion`) are read once at startup and are
  compile-checked only, not qualified. A failed or missing reading means "not
  reduced" and is logged once at debug level.

## Component conventions

- Builders are `#[derive(IntoElement)]` `RenderOnce` structs. Use an `Entity`
  only when the component owns state (TextInput, Menu, Popover, ScrollArea,
  Presence hosts). Element IDs are stable. Inputs are explicit. Callbacks are
  `Rc<dyn Fn(..)>` and slots are `AnyElement`.
- Variants follow shadcn naming:

| Component | Variants |
| --- | --- |
| `Button` | `Primary`, `Secondary`, `Ghost`, `Outline`, `Destructive`; sizes `Sm`, `Md` (`ControlSize` heights), `Icon`; `.square(true)` gives the icon form; `.selected(bool)` gives the toggled state (`selection`); busy keeps its width and label and blocks repeats |
| `Badge` | `Neutral`, `Primary`, `Success`, `Warning`, `Destructive`, `OnArt`; `.strong(true)` gives the info look |
| `Alert` | `Info`, `Success`, `Warning`, `Error`, `Empty`; each tone is paired with a distinct icon; at most one action. Inline only, for content that belongs on the page (confirmations, workflow phases) |
| `Toast` | `AlertTone` tones on a `popover` card (radius `XL`, `lg` elevation, like the header panels): the tone icon on a `BADGE_WASH` circle, a semibold label, a muted description clamped to three lines, at most one action under the text, and a close button. The notification panel reuses the same tone mark. `ToastHost` (one per window) takes derived `ToastSpec`s, enters with `POPUP_IN`, leaves with `POPUP_OUT`, and keeps the session's activity log (`log`, `unread_count`, `open_log`). The header `NotificationBell` block shows the unread badge. Product rules are in [UI › Toasts](ui.md#toasts) |
| `Popover` | `on_open` runs each time the panel opens (click, key or handle); `.align(Start/End)`; `.presentation(..)` forces a [presentation](#overlays-uiprimitivesoverlay) |
| `adaptive` | Not a variant set: content built for its container's `SizeClass` (see [Layout](#layout-themelayout)) |

- Every component implements all of its states: rest, hover, pressed,
  focus-visible and disabled, plus busy where relevant.
- **Disabled** means `subtle_foreground` ink on an unchanged fill. Never fade the
  whole control. The only exception is over artwork, which uses
  `opacity::DISABLED_OVER_ART`.
- **Selection is never shown by color alone.** Add a marker or check. Keep
  keyboard focus and semantic selection independent.
- **Status is never shown by color alone.** Pair the tone with an icon or label.

### Layout primitives: `ui::primitives::layout`

Use these instead of hand-built flex `div`s when they say what the layout is.
Gaps, widths and bounds are inputs from the tokens; the primitives hold no
sizes of their own.

| Builder | Lays out | Inputs |
| --- | --- | --- |
| `Stack::vertical(gap)` / `::horizontal(gap)` | A flex line | `.align(Align)`, `.justify(Justify)` |
| `Cluster::new(gap)` | A wrapping row (chips, facts, headings with notes) | `.row_gap(gap)`, `.align`, `.justify` |
| `Split::new(side_width)` | Children in a main pane that takes the free width, `.side(..)` beside it | `.placement(Start/End)`, `.collapsed(bool)` stacks the side panel below (above for `Start`); `.gap(..)` spaces the panes |
| `ResponsiveGrid::new(width, GridSpec)` | A wrapping row of equal-width items | `.row_gap(gap)`; read `.columns()` and `.item_width()` to size items and limit rows |

- `Stack`, `Cluster` and `ResponsiveGrid` forward `Element` to their `div`:
  they take `.id`, `.role`, listeners, `Styled` calls and children like a
  `div`, add no element to the tree, and carry no role. Call their own
  setters (`row_gap`, `align`) before `.id(..)`.
- **All column math is `grid_columns(width, GridSpec)`**: the fewest columns
  whose items are at most `max` wide, never so many that they get narrower
  than `min`, never fewer than `min_columns`, items sharing the width minus
  gaps (whole px unless `.fractional()`). Browse posters use
  `GridSpec::preferred(width, GRID_GAP).min_columns(2).fractional()`; the
  Detail grids use `GridSpec::new(min, max, gap)`. Do not write another
  column formula.
- The grid width and the `Split` collapse rule are caller inputs for now:
  `container_query` cannot size to content, so a grid cannot measure itself.

The `layout` lab scene shows each builder and the grid rule at several widths.

### Overlays: `ui::primitives::overlay`

Every floating overlay (popover, select and context menus, the header
overflow menu, the player's track menus) is placed by **`Anchored`**. Do not
call GPUI's `anchored()` or `deferred()` for an overlay.

```rust
div().relative().child(trigger).child(
    Anchored::parent("sort-menu")
        .placement(Placement::BOTTOM_END)
        .presentation(menu.read(cx).presentation())
        .child(menu),
)
```

- **Anchor:** `Anchored::parent(id)` uses the bounds of the element it is a
  child of, in the same frame; `Anchored::point(id, p)` a window point (the
  pointer, a corner of the chrome).
- **Placement** is logical: `Placement { side: Top/Bottom/Start/End, align:
  Start/Center/End }` (`BOTTOM_START` by default; `Start` is left, as GPUI has
  no right-to-left layout). `.offset(..)` is the distance from the anchor
  (`layout::overlay::GAP` by default).
- **One rule, `overlay::place`** (pure, tested): the content goes on the
  preferred side, moves to the opposite side when only that side fits, and is
  clamped inside the window minus `layout::overlay::MARGIN` (plus the
  client-decoration inset). Content limits itself to `overlay::max_size` (the
  window minus the margin on each side) and scrolls beyond it.
- **Layers:** the overlay is deferred; `Layer::Popover` paints below
  `Layer::Menu` so a select inside a popover opens above it.
- The content keeps its own size (laid out as if nothing were around it), so
  give a panel its width. `overlay::surface(presentation, ..)` draws the
  `popover` card (radius `XL`, hairline `border`, `lg` elevation).
- The content owns its lifecycle and focus: `Presence` plays enter and exit,
  and Esc or a press outside dismisses it and returns focus to the trigger.

**Presentation.** `Presentation::Anchored` or `Presentation::BottomSheet`.
`overlay::presentation_for(SizeClass, Density)` is `BottomSheet` only for a
compact width at touch density; desktop (pointer) and TV are always anchored.
`Popover` and `Menu` resolve it from the window (`overlay::presentation`)
unless forced (`Popover::presentation`, `Menu::presented`); hosts pass
`menu.presentation()` to `Anchored`. A bottom sheet fills the window width at
its bottom edge over the `overlay` scrim (`CROSSFADE`), never comes closer
than `SHEET_TOP_CLEARANCE` to the top, rises with `SHEET`, and traps Tab.
In a sheet a menu's open submenu replaces its parent list. A width set on the
content should add `.max_w_full()` so it fits a phone-wide sheet.

**No per-window `OverlayHost`.** Each overlay already restores focus to the
element that held it and keeps its `Presence` beside the state that opens it,
and deferred layers already give window-wide paint order and hit testing. A
host would add a mount point per window and a registry of open overlays; the
one cross-overlay rule (one open context menu per window) stays in the menu.

The `overlays` and `overlays-menu` lab scenes show the placements, a flip and
an open popover or menu; with `--density touch` at phone size they show the
bottom sheets.

## Accessibility checklist

This applies to every interactive primitive. Record deviations in the component's
module doc, and test behavior where GPUI test support allows.

- **Role** is set with `.role(..)`.
- **Name** comes from a label, or from `aria_label` or a tooltip for icon-only
  controls.
- **State** (`aria_selected`, `aria_expanded`, `aria_toggled` and values) stays
  in sync.
- **Keyboard:** the control is reachable by Tab, and Enter/Space activate it.
  Segmented, Menu and Select support arrows and Home/End. Menu and Select support
  type-ahead.
- **Focus ring** is visible on `focus_visible` and never removed. It follows the
  host radius and never shifts layout.
- **Overlays:** Esc closes the overlay and returns focus to the trigger. An
  outside click dismisses non-modal panels. A Sheet traps focus.
- **Contrast** uses only the palette pairs listed above.
- **Motion** goes through a preset.

Known GPUI limits are documented, not worked around:

- There is no `disabled` attribute and no `aria-modal`. Disabled controls drop
  their tab stop and click action instead.
- Tests cannot read the accessibility tree.
- The OS reduced-motion signal is qualified only on Linux (portal); see Motion.

This checklist is not a screen-reader certification.

## Extending the system

**Adding a token**

1. Put it in the right `ui/theme` module, with a doc comment that says what it is
   for. Reuse an existing value if it is within a step.
2. For a color, add the `Palette` field, set it in `dark()` and `light()`, add it
   to the hex-pinning tests, and add contrast assertions if it carries text.
3. Update this page. If the token is visual, add it to the `tokens` scene in the
   [design lab](development.md#ui-probe-and-design-lab); a metric goes into
   every `Metrics` constructor and the `density` scene.

**Adding a motion preset**

Build it from `theme::motion` values in `ui/motion/transition.rs`, add it to the
test's `ALL` list, and add a row to the presets table.

**Adding a component**

1. Choose the layer with the decision chart above.
2. Build it from tokens only. Put layout constants in `theme::layout::<owner>`.
3. Implement all states and the accessibility checklist.
4. Animate through presets. Overlays use `Presence` and `overlay::Anchored`.
5. Add a focused test for its pure decisions, add a design-lab scene, and run
   `cargo test -p kinema-desktop --test design_tokens --locked`.

## Change risk

- **Medium: token values and primitives.** Changes spread to every screen.
  Update the pinned tests, this page and the lab scenes together.
- **Low: new tokens, presets and components** that follow the extension rules.
