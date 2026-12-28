# Design system

The desktop UI uses one design system. It defines tokens, layers, components and
motion, and every pixel in the app goes through it. [UI](ui.md) covers product
rules (what screens do). This page covers **how to build them**.

Values in the code are authoritative: `crates/kinema-desktop/src/ui/theme/` and
`ui/motion/` contain tests that pin the tables below. If you change a value,
update the test and this page in the same change.

The visual language is **Lamp**: cinematic surfaces lit like a screening room,
with the compact precision of a native desktop tool. Surfaces separate by
**tone and light**, never by outlines; the brand orange is the one **lamp**
(`accent`). The direction board is
[`docs/proposals/design-language/board.html`](../proposals/design-language/board.html).
All sizes are logical px.

## Hard rules

Every hard rule is a **MUST**. The `tests/design_tokens.rs` source scan enforces
most of them.

1. **No raw style literals outside `ui/theme`.** Do not write `px(..)`, `rgb(`,
   `rgba(`, `hsla(`, `Hsla {`, `.opacity(<number>)`, literal `.text_size(` or
   `.font_weight(`, or `Duration::from_*` used as UI timing anywhere in
   `ui/{primitives,blocks,views,motion}`.
2. **No GPUI shorthand sizing or color helpers** (`.p_2()`, `.gap_4()`,
   `.text_xs()`, `.rounded_md()`, `white()`, `black()`, …). Use
   `.p(space::S8)`, `.rounded(radius::CONTROL)`, `.text(TextRole::Body)` and so on.
3. **Animate only through `ui::motion` presets.** Only `ui/motion` may call
   `Animation::new`, `with_animation`, `with_spring` or `SpringConfig`.
4. **Respect the layer order** (below). Primitives and blocks never import
   `crate::controllers` or `ui::views`. Primitive type names never use domain
   words (poster, stream, episode, watched, library).
5. **Use semantic tokens, not lookalike values.** Pick the token for its
   *meaning* (`ink_2` for metadata, `surface_3` for a control at rest), even
   when another token has the same value today.
6. **Never hand-pick interaction colors.** Hover is one tone step up, pressed
   two (`surface_4`, `surface_5`, or `Palette::hover/pressed` for other
   fills); the lamp uses `accent_hi`/`accent_lo`. Animate them with
   `motion::interaction`.
7. **Every interactive primitive meets the [accessibility checklist](#accessibility-checklist).**
8. **Text over artwork always sits on a `scrim` or `art_chip` backing.**
9. **No outlines on surfaces; separate by tone and light.** Cards, menus,
   toasts, buttons, sheets and tooltips get no border. A raised thing is one
   tone above its container, with a `lighting::rim` and at most one lift.
   Lines remain only for separators (`separator`, inset from the edges), the
   inner poster edge, and essential control states (a field's focus ring, an
   invalid field), drawn as inset shadows, not borders. The scan rejects any
   `.border*(` in `ui/primitives`, numeric `border_N()` helpers everywhere,
   and raw `.hover(|..|)` styling (state fills go through `Pressable` /
   `StateFill`).
10. **Interactive primitives go through `Pressable`.** It owns the role,
   name, focus, the halo, hover/pressed fills, blocking, hit slop, secondary
   click and long press.

The single escape hatch is a same-line comment that gives the reason:

```rust
.w(px(0.5)) // token-exempt: sub-pixel seam between GPU surface and chrome
```

The scan reports the number of exemptions. Keep it near zero, and prefer adding
a token. Test code (`#[cfg(test)]` modules, `*tests.rs`, `fixtures.rs`) is exempt.

## Layers

```mermaid
flowchart TD
  T["ui/theme<br/>tokens: color, lighting, type, icon, space, size,<br/>metrics, radius, opacity, layout, motion values"] --> M["ui/motion<br/>presets, AnimateExt, Presence, Tween, springs"]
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

`Palette` is a flat struct of color roles, read with `theme::palette(cx)`. It
has two modes: `Palette::dark()` (primary) and `Palette::light()`.
`Palette::cinema()` is used by the player window and is always dark.

**A control is always one tone above its container**: a `surface_3` button on a
`surface_1` panel, a `surface_5` button in a `surface_3` menu. Hover is one step
up, pressed two.

| Group | Token | Dark | Light | Use for |
| --- | --- | --- | --- | --- |
| Surfaces | `canvas` | `#07080A` | `#F1F1F4` | Window canvas, grid, detail body |
| | `surface_1` | `#0E0F12` | `#F8F8FA` | Panels on the canvas: header groups, sidebars, list panels |
| | `surface_2` | `#14151A` | `#FFFFFF` | Raised: cards, rows, poster placeholders |
| | `surface_3` | `#1B1C22` | `#EAEBEF` | Controls at rest, menus, toasts, skeletons |
| | `surface_4` | `#24262D` | `#E1E2E7` | Hover; controls inside a `surface_3` panel |
| | `surface_5` | `#2E3038` | `#D6D8DE` | Pressed; the active thumb; controls in menus |
| | `well` / `well_hover` | black @ 38 % / 28 % | `#0B0C0E` @ 6 % / 4 % | Sunken inputs and tracks, over the parent tone |
| Ink | `ink_1` | `#F3F3F5` | `#121317` | Titles, body, icons at rest on controls |
| | `ink_2` | `#A9ACB4` | `#464B55` | Facts, body copy, idle icons |
| | `ink_3` | `#81848D` | `#5A5F6A` | Captions, hints, placeholders |
| | `ink_4` | `#4A4D55` | `#9A9EA7` | Disabled ink, decorative marks (no contrast guarantee) |
| The lamp | `accent` | `#FF7A45` | same | Primary action fill, progress, selection marker (scarce: one primary action per context) |
| | `accent_hi` / `accent_lo` | `#FF915F` / `#E8642F` | same | Hovered / pressed `accent` |
| | `accent_ink` | `#1C0D06` | same | Ink on `accent` and its states |
| | `accent_text` | `#FF9B72` | `#9A3A0C` | Orange text and links; the focus halo |
| | `accent_glow` | `#FF7A45` @ 42 % | @ 35 % | Glow around lit things |
| | `accent_wash` | `#FF7A45` @ 12 % | @ 14 % | Selected fill |
| Status | `ok` | `#3ED08A` | `#116640` | Ready, cached, serving |
| | `warn` | `#F4A62A` | `#8A4C00` | Quota, stale, partial |
| | `err` | `#FF5F5F` | `#AE2626` | Failures, danger |
| | `info` | `#8EA6FF` | `#3651C4` | Neutral notices |
| | `ok_wash` … `info_wash` | ink @ 10 % | same | Badge, alert and toast-icon fills |
| Light | `rim` / `rim_strong` | white @ 5.5 % / 10 % | white @ 70 % / 90 % | Key-light rims (`theme::lighting` only) |
| | `shadow` | black | `#121317` @ 35 % | Base of the lifts; its alpha scales each layer |
| | `separator` | white @ 6 % | `#121317` @ 10 % | Separators inside menus and lists, inset from the edges |
| Over art | `backdrop` | black @ 60 % | `#07080A` @ 40 % | Modal dimming; no text-contrast guarantee |
| | `scrim` | `#07080A` @ 92 % | same | Text-bearing scrim over artwork |
| | `art_chip` | `#07080A` @ 72 % | same | Chip backing over artwork |
| | `poster_edge` / `poster_edge_hover` | white @ 5 % / 22 % | black @ 8 % / 22 % | Inner poster edge; it brightens on hover |
| | `rating` | `#F5C451` | `#8A5D00` | Star glyph and score |
| | `rating_on_art` | `#F5C451` | same | Rating on an `art_chip` |
| | `rating_tmdb` | `#01B4E4` | `#00708F` | TMDB score star (filled) |
| | `rating_tmdb_on_art` | `#3CC8E6` | same | TMDB star on an `art_chip` |
| Brand | `brand_wash` | violet h 274° s 40 % l 46 % | same | Second hue of the Browse ambient light (the first is `accent`) |

`ink_3` is the board's `#70737C` lifted to `#81848D`, so captions keep 4.5:1
on every resting surface. `theme::transparent(color)` returns the same hue at
zero alpha; use it for gradient endpoints so fades do not pass through grey.

**Derived states.** `palette.hover(base)` and `palette.pressed(base)` mix a
fill toward `ink_1` by `HOVER_MIX` 0.045 and `PRESSED_MIX` 0.09: one and two
tone steps (`surface_3` lands on `surface_4` and `surface_5`).
`palette.glass()` returns the translucent well material (search field, select) as `(surface_3 @ GLASS,
surface_4 @ GLASS, rim_strong)`.

**Contrast guarantees.** Unit tests in `color.rs` enforce these in both modes,
and for every artwork-tinted palette. New text-bearing tokens must be added to
the tests.

- `ink_1` reaches 7:1, and `ink_2` and `accent_text` 4.5:1, on every surface
  (`canvas` to `surface_5`).
- `ink_3` and the status inks (`ok`, `warn`, `err`, `info`) reach 4.5:1 on the
  resting surfaces (`canvas` to `surface_3`) and on their own wash there;
  `accent_text` does on `accent_wash`.
- `accent_ink` reaches 4.5:1 on `accent`, `accent_hi` and `accent_lo`.
- The focus halo (`accent_text`) reaches 3:1 on every surface.
- `ink_4` is for disabled and decorative marks only.
- Every hex value is pinned by `dark_hex_values_match_the_board` and
  `light_hex_values_are_pinned`.

**Artwork tinting.** `palette.tinted(Option<ArtworkPalette>, Mode)` washes the
six surfaces with the artwork's primary color, then restores each surface's
relative luminance in linear light. Hue and saturation move; the tone ladder
and every contrast ratio stay exact. **Brand stays brand:** ink, the lamp and
status colors are never recolored. `None` returns the palette unchanged.

### Light: `theme::lighting`

Depth is light, not lines. Every function returns `Vec<BoxShadow>` for
`Styled::shadow`; combine layers with `lighting::stack([..])`.

| Fn | Layers | Use |
| --- | --- | --- |
| `rim(p)` | inset 0 1 0 `rim` | Key light on raised surfaces: rows, cards, controls, panels |
| `rim_strong(p)` | inset 0 1 0 `rim_strong` | Floating surfaces: menus, toasts, the segmented thumb |
| `rim_accent()` | inset 0 1 0 white @ 28 % | The primary (lamp) fill |
| `lift_1(p)` | 0 1 2 @ 40 % + 0 4 12 @ 28 % | Raised at rest: posters, cards |
| `lift_2(p)` | 0 2 6 @ 45 % + 0 16 36 @ 45 % | Hover, tooltips |
| `lift_3(p)` | 0 4 10 @ 50 % + 0 28 64 @ 60 % | Floating: menus, popovers, toasts, sheets |
| `halo(p)` | 2 px `accent_text` ring + 18 px `accent_glow` bloom, both outside | Focus on opaque hosts; never moves layout |
| `glow(color)` | 0 6 22 −4 | The primary button on hover, lamp markers |

Lift alphas are multiplied by `palette.shadow`'s alpha (lighter in Light
mode). Inset shadows render inside the bounds and follow the corner radius
(checked in the `tokens` lab scene). GPUI paints an outer shadow as a filled
shape under its element, so `halo` and the lifts need an opaque host; a
transparent host shows the fill through.

### Typography: `theme::typography`

Families (bundled static instances; GPUI ignores variable axes):
`UI_FAMILY` **Mona Sans** (400/500/600/700), `DISPLAY_FAMILY` **Archivo
Condensed** (800, Heavy 850), `WIDE_FAMILY` **Archivo Expanded** (650) and
`MONO_FAMILY` **JetBrains Mono** (400/500). GPUI has no letter-spacing, so the
expanded width stands in for tracking, and no text-transform, so capital roles
pass their text through `typography::caps(..)`.

| `TextRole` | Family · weight | px / line | Use |
| --- | --- | --- | --- |
| `Hero` | Display 850, caps | 64 / 60 | The title over a hero backdrop |
| `Display` | Display 800 | 40 / 42 | Page and detail titles |
| `Headline` | UI 700 | 22 / 28 | Section headlines, sheet and dialog titles |
| `Title` | UI 600 | 15 / 20 | Card, row and group titles |
| `BodyLg` | UI 400 | 15 / 23 | Synopsis and long prose (`ink_2`) |
| `Body` | UI 400 | 13 / 19 | The default reading size (`ink_2`) |
| `BodySm` | UI 400 | 12 / 16 | Dense meta lines, field hints |
| `Label` | UI 500 | 12 / 16 | Buttons, field labels, chips |
| `Caption` | UI 500 | 11 / 14 | Captions and facts (`ink_3`) |
| `Overline` | Wide 650, caps | 10.5 / 13 | Overlines, quality badges (`ink_3`) |
| `Mono` | Mono 400 | 12 / 16 | Paths, file names, codes |

`Weight` (`Regular`, `Medium`, `Semibold`, `Bold`) overrides a UI role's
weight.

`TypeExt` is implemented for any `Styled` element. `.text(role)` sets family,
size, line height and **the role's weight**, so call `.weight(..)`, `.mono()`
and `.tabular()` **after** it. `.text_at(role, &metrics)` applies the
density's `type_step` (TV: each step grows size and line height by a quarter,
rounded); use it in components that already read `theme::metrics(cx)`.
`Metrics::text(role)` returns the resolved `TypeSpec`.

- Use `.tabular()` for every numeric fact (sizes, durations, counts). Every
  bundled face has `tnum`.
- `.clamp_lines(n)` wraps and ends with an ellipsis.
- Capitals only for `Hero`, `Overline` (including `Section::overline`, the headings of poster groups) and quality badges.
- Never shrink text to fit. Wrap it, truncate it with a tooltip, or scroll.
- The faces have no ★ (U+2605): draw ratings with the `star` icon.
- CJK and emoji come from the system fallback (unqualified per OS).

### Icons: `primitives::Icon`, `theme::icon`

Kinema's Phosphor-based set (MIT) in `assets/icons-lamp`: one 256 grid,
filled geometry (each file renders as one alpha mask), every glyph in Light,
Regular, Bold, Fill and two duotone layers. `IconName` has one variant per
glyph.

- **Size:** `Icon::size(..)` takes an `IconSize` (`Xs` 12, `Sm` 16, `Md` 20,
  `Lg` 24, `Xl` 32) or a metric; the default is `Metrics::icon`.
- **Weight** follows size and density unless `.weight(..)` sets it
  (`IconWeight::for_size`): pointer 16 Regular, touch 20 Regular, TV 24 Bold;
  13 px and smaller Bold; 32 px and larger Light.
- **Style** (`IconStyle`): `Outline` by default; `Fill` for "on" states
  (saved, rated, the playing tab; `Button` fills its icon when toggled on,
  `Icon::filled(on)`) and the transport glyphs (play, pause, skip, stop),
  which default to it; `Duotone` for empty states only, drawn as the back
  layer at `opacity::DUOTONE` under the outline. Line glyphs (arrows, carets,
  check, close, plus, minus, more, menu, fullscreen) fill as a boxed tile, so
  `IconName::fills_when_on` keeps them outlined.
- The default color is `ink_2`.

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
with `theme::set_density(density, cx)`, which refreshes every window. Settings
› Appearance › Input picks it (`theme::density_for`, applied by
`theme::apply_preferences`); the design lab forces one with `--density`.

**Sizes of controls, rows, chips, icons, targets, the focus ring and the page
and header insets come from `Metrics` only.** Pure helpers take the value as a
parameter (`browse::columns`, `detail::page_inset`); builders whose size the
caller may override store `Option<Pixels>` and resolve `None` at render
(`Icon::size`, `Carousel::inset`, `Toolbar::inset`, `MediaHero::frame`).

| Metric | Pointer | Touch | TV | Use |
| --- | --- | --- | --- | --- |
| `control(ControlSize::Sm)` | 28 | 48 | 48 | Inline and form controls |
| `control(ControlSize::Md)`, `toolbar_control()` | 32 | 48 | 56 | Prominent and header controls |
| `control(ControlSize::Lg)` | 40 | 48 | 64 | Hero actions (detail Play), radius `CONTROL_LG` |
| `row` / `row_tall` | 32 / 56 | 48 / 72 | 56 / 80 | Menu and list rows; two-line rows |
| `chip` | 20 | 24 | 24 | Chips and badges (not targets) |
| `icon` / `icon_sm` | 16 / 14 | 20 / 16 | 24 / 20 | Glyphs |
| `icon_weight` | Regular | Regular | Bold | Default glyph weight |
| `icon_target` | 28 | 48 | 48 | Icon-only buttons and cells |
| `min_target` | 24 | 48 | 48 | Smallest hit target |
| `page_inset` (x / y) | 20 / 20 | 20 / 20 | 48 / 27 | Page sides / top and bottom; TV is the overscan-safe area |
| `header_pad` (top / bottom) | 6 / 6 | 4 / 4 | 27 / 8 | Title-bar padding around the header controls; TV keeps the overscan inset on top |
| `toolbar_top()` = pad top; `toolbar_height()` = pad top + control Md + pad bottom; `page_top()` = inset y | 6, 44, 20 | 4, 56, 20 | 27, 91, 27 | Title-bar header; pages start `page_top()` below it |
| `focus_ring` | 2 | 2 | 3 | Ring width |
| `type_step` | 0 | 0 | 1 | Type steps on TV (`text_at`) |

- `ControlSize` is the height step of sizable controls (`Sm`, `Md`, `Lg`). Add a
  variant only when a component needs one.
- Touch `Sm` equals `Md` until hit areas can exceed the visual control.
- Rings drawn outside a host (`Button`, `Segmented`, `Switch`, `TextInput`) sit
  `space::S2 + focus_ring` out, so they stay layout-neutral at every density.
- **The type step applies through `text_at`.** `TypeExt::text` has no
  context and uses the base step; components move to
  `.text_at(role, &metrics)` as their TV layouts ship.
- Size classes (window width and height) are a separate axis and own page
  margins and structure; density owns targets.
- `Metrics::pointer()` is pinned by a test to the values above.

### Radius

`theme::radius`. A nested corner is its container's radius minus the padding
between them (a 12 px menu with 5 px padding has 7 px rows).

| Constant | px | Use |
| --- | --- | --- |
| `CHIP` | 5 | Badges, chips, checkboxes, keycaps |
| `CONTROL` | 8 | Buttons, fields, segmented items, list and menu rows |
| `POSTER` | 10 | Posters, stills, artwork cards |
| `POPOVER` | 12 | Menus, popovers, toasts |
| `PANEL` | 14 | Panels and grouped lists on the canvas |
| `SHEET` | 20 | Modal sheets |
| `PILL` | 9999 | Pills and circles (instead of `rounded_full()`) |

Focus rings follow their host's radius.

### Opacity: `theme::opacity`

These are named alpha and mix levels in `0..=1`. Each one is documented in
`opacity.rs`. **Snap to an existing level** if the value you need is within a
step of it, and add a new one only for a new meaning. The groups are:

- **State mixes:** `HOVER_MIX`, `PRESSED_MIX`.
- **Surfaces:** `GLASS`, `OVERLAY_HOVER`, `CARD_TRANSLUCENT`, `SELECTED_HOVER`,
  `STATUS_WASH` (the `*_wash` roles), `DUOTONE` (icon back layer).
- **Edges:** `ALERT_EDGE`, `SELECTED_EDGE(_STRONG)`, `EDGE_HOVER_GAIN`,
  `SELECTION_HOVER_GAIN`, `DESTRUCTIVE_EDGE`, `TRACK`.
- **Ink:** `INK_SOFT`, `INK_THUMB`, `INK_FAINT`, `INK_REFRESH`,
  `DISABLED_OVER_ART`, `SCROLLBAR_IDLE`.
- **Imagery and scrims:** `DIM_*`, `STATIC_PULSE`, `PULSE_MIN`, `SKELETON_*`,
  `POSTER_SCRIM_PEAK`, `PLAYER_SCRIM`, `HERO_*`, `AMBIENT_*`,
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
| `layout::detail` | Page max width, hero, facts, episodes, seasons, similar, cast, and Streams page metrics |
| `layout::browse` | Search widths, search groups |
| `layout::header`, `layout::window_frame` | Title-bar header: logo, unread dot, count badge, slot gaps, the rule before the window controls (`CONTROLS_RULE`), the scroll-edge ramp; frame inset and macOS traffic lights |
| `layout::settings`, `layout::transfers` | Page and popover sizes; Settings form control and list widths |
| `layout::player` | Window, dock, top bar, timeline, volume, help and diagnostics metrics |
| `layout::controls` | Primitive metrics that are not component sizes (choice tile, carousel slop, scrollbar, menu min width, indicator, toast width, accent, visible and log limits, count badge, switch track, notification list height) |
| `layout::overlay` | Overlay placement: `MARGIN` 8 (window edge clearance), `GAP` 6 (every trigger to its popover, menu or select), `SHEET_TOP_CLEARANCE` 48 |
| `layout::streams` | Stream cards: `CARD_GAP`, column widths (`ACCOUNT_WIDTH`, `SIZE_WIDTH`, `HEALTH_WIDTH`), the quality plate (`PLATE_*`), the hover `PLAY_DISC`, health bars (`HEALTH_BAR_*`), the inspector `FACT_KEY_WIDTH`, `CARD_COMPACT_BELOW` 620 (list width) and `CARDS_PAGE` 60 (cards before "Show more") |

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

**Springs are the motion tokens.** `Spring { response, damping_ratio }`
becomes a GPUI spring with `k = (2π/response)²` and `c = 4πζ/response` (unit
mass), so a retarget keeps its velocity. No preset is linear.

| `Spring` | Response | ζ | Settles (0.004) | Use |
| --- | --- | --- | --- | --- |
| `SNAP` | 70 ms | 1 | ≈ 85 ms | Fills, press feedback, exits |
| `QUICK` | 120 ms | 0.9 | ≈ 120 ms | Popovers, menus, tooltips, hover light |
| `SMOOTH` | 220 ms | 1 | ≈ 270 ms | Sheets, columns, pages, crossfades, wheel glides |
| `LIVELY` | 180 ms | 0.75 | ≈ 220 ms | Segmented thumb, switch knob (light bounce) |

| Group | Values |
| --- | --- |
| `tolerance` | `EFFECT` 0.004 (opacity, color, 0..1 progress), `SPATIAL_PX` 0.25 px |
| `entry` | `FROM` 0.3: entries are visible from their first frame |
| `reduced` | `MAX_FADE` 100 ms: the longest crossfade reduced motion keeps |
| `delay` | `STAGGER` 20 ms per group, at most `STAGGER_GROUPS` 2 |
| `distance` | `SM` 4, `ENTRY` 6 (starts about 4 px low from `entry::FROM`), `MD` 8, `LG` 12 px |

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

A preset is `Transition { spring, delay, effect, from, reduced }`. `Effect` is
one of `None` (the caller drives the visual), `Fade`, `Rise(d)` or
`Slide(axis, d)`; nothing lifts. `from` is where an entry starts (0.3, so the
first frame is visible). `reduced` says what reduced motion keeps.
**Every animation uses one of these presets.**

| Preset | Spring · delay | Effect · from | Reduced | Use |
| --- | --- | --- | --- | --- |
| `FEEDBACK` | SNAP | None | Fade | Hover/pressed fills, press |
| `HOVER` | QUICK | None | Fade | Hover light: card edges, sheens, lifts (nothing moves) |
| `DISCLOSE` | SMOOTH | Fade | Fade | Disclosure panels, artwork fade-in |
| `POPUP_IN` / `POPUP_OUT` | QUICK / SNAP | Rise(ENTRY) · 0.3 / Rise(SM) | Fade | Popover, menu, tooltip |
| `CONTENT` | SMOOTH · STAGGER | Rise(MD) · 0.3 | Fade | Detail content landing after navigation |
| `COLUMN` | SMOOTH | Slide(X, LG) | Instant | Episodes ⇄ Streams, carousel paging |
| `CROSSFADE` | SMOOTH | Fade | Fade | Backdrop changes, placeholder → content |
| `SHEET` | SMOOTH | Rise(LG) · 0.3 | Fade | Modal sheet and scrim |
| `FLIGHT` | SMOOTH | None | Instant | Shared poster flight (geometry driven by the caller) |
| `CARD_OVERLAY` / `_OUT` | QUICK / SNAP | Rise(SM) · 0.3 / Fade | Fade | Poster-card scrim and facts |
| `TOGGLE` | LIVELY | None | Instant | Segmented thumb, switch knob |
| `WHEEL` | SMOOTH | None | Instant | Mouse-wheel glides (keep velocity across notches) |

**Reduced motion keeps crossfades of 100 ms or less and drops movement and
loops.** `motion::resolve(preset, cx)` turns a `Fade` preset into a `SNAP`
crossfade (≈ 85 ms) without travel, and an `Instant` one into zero duration.
Loops render their static frame. A test enumerates every preset to check
this, so **add every new preset to `transition::ALL`** (the motion lab scene
lists it too).

### Runtime: `ui::motion`

- `motion::reduced(cx)`, `motion::resolve(preset, cx)` and
  `motion::duration(preset, cx)` are the queries.
- **`AnimateExt`** on elements: `.animate_enter`, `.animate_exit`,
  `.animate_with(id, preset, cx, |el, t| ..)` for custom properties,
  `.animate_stable` (keeps element identity across states) and `.animate_loop`
  (sheens and sweeps, phase-locked with `repeat_synced`; static under reduced
  motion). The result can no longer be styled, so apply styles first.
- **`.animate_loop_throttled(id, period, fps, ..)`** is `animate_loop` with
  `with_max_fps` (`theme::motion::rate`: the skeleton sheen at 30, the toast
  timer at 20); **`.animate_countdown`** runs once, linearly, for a timer line.
- **Animate in small, cached views.** GPUI has no paint-only invalidation: an
  animation frame (`request_animation_frame`) notifies the view that asked
  for it and dirties every ancestor, and an uncached view always re-renders
  with its parent. A leaf entity alone therefore does not save its page. The
  lever is caching the heavy *siblings*: embed independent regions with
  `AnyView::cached(style)` (a definite size: a cached view is not measured
  from its content). The `components` gallery caches each section; a running
  spinner then re-renders one section, not the page. Use one loading
  animation per region, not one per card.
- **Sliding indicators** (the segmented thumb, the tab underline) never
  relayout: `primitives::indicator::gliding_row` measures the options in
  prepaint and paints the indicator from a `Glide` (two `Tween`s, x and
  width) on the `TOGGLE` spring.
- **`Presence`** is the one open → closing → closed lifecycle for Popover, Menu,
  Sheet and Tooltip. Its exit timer is keyed by generation, so reopening during
  an exit cancels the stale close. Hosts keep the overlay mounted while
  `is_visible()`.
- **`FocusReveal`** scrolls a page to a newly focused control. `Pressable`,
  `Segmented` and `TextInput` mark where they are; the page adds `start()` before
  its content and `end(&scroll)` after it. Use it on every scrolling page of
  controls: GPUI moves focus without scrolling.
- **`interaction`**: `state_spring` (a keyed GPUI spring for rest → hover
  that keeps velocity on reversal),
  `state_spring_free` (unclamped, for `LIVELY` overshoot: the switch knob, the
  check scale-in), `StateFill` (rest/hover/pressed), `focus_halo` and
  `lerp_shadows`. The old inset `focus_ring` remains only for views that have
  not moved to the halo yet.
- **`Tween`** is one interruptible spring for frame-driven values, stepped
  analytically on a caller clock: a retarget keeps position **and
  velocity**. **`CardHover`** is the poster-card choreography: posters never
  move; the hover light, scrim and facts start at once (no intent delay), the
  four rows come in two groups 20 ms apart, and everything settles in about
  200 ms.
- **`SmoothWheel`** smooths notched mouse wheels (`ScrollDelta::Lines`). GPUI
  applies each wheel event as one jump. A scroller keeps one `SmoothWheel` per
  handle, attaches `listener(handle, axis, ..)` with `on_scroll_wheel` on the
  element that tracks the handle, and paints `probe(handle)` in the same frame.
  The probe records the offset before GPUI scrolls. The listener runs right
  after GPUI's handler, undoes the jump and glides with the `WHEEL` spring; a
  notch landing mid-glide retargets it and keeps its velocity. Each reported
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
| `Button` | `Primary` (the lamp: `accent` with a white top highlight, glows on hover), `Secondary` (`surface_3` + rim), `Ghost` (ink only until hovered), `Quiet` (`surface_2`), `Destructive` (secondary with `err` ink), `Disc` (a round white disc with dark ink: the player's play/pause); sizes `Sm` 28, `Md` 32, `Lg` 40 (`ControlSize`), `Icon` (`Md` square); `.square(true)` gives the icon form; `.selected(bool)` gives the toggled state (`accent_wash`), and a toggled-on icon is drawn filled; `.in_panel(true)` steps a secondary one tone above a raised panel (toasts, menus). Disabled is `surface_2` with `ink_4` (a dimmed lamp for the primary). Busy keeps its width, hides the label under a `Spinner` and blocks repeats. A labelled button is never narrower than it is tall, so a short label still meets the touch and TV target |
| `Segmented` / `Tabs` | Segmented: a `well` track with a gliding `surface_4` thumb (`rim_strong`); `.icons`, `.counts`, `.size(ControlSize)`, `.icon_only(bool)` (glyphs only, names kept; segments stay at least `min_target`), `.label(..)` (the group's accessible name, required). Tabs: text tabs with a gliding lamp underline that glows. `Tabs::scrollable()` lets a strip shrink and scroll sideways, keeping the selected tab in view. Both are one tab stop with arrow keys (`segmented::navigate`) |
| `Switch` / `Checkbox` / `Radio` | Switch: a 34×20 sunken `surface_5` track that blends to the lamp, a white knob springing across (`TOGGLE`, with overshoot). With a hidden label its hit area is still at least `min_target`. Checkbox: an 18 px `surface_4` box with a rim that fills with the lamp while the check scales in from 0.6. Disabled dims the indicator to `DISABLED_LAMP` and the label to `ink_4` |
| Fields (`TextInput`, `SearchField`, `field::Field`) | A sunken `well` with `lighting::field`; hover lifts it, focus brightens it to `surface_2` with a 1.5 px `accent_text` inset ring and a glow (`field_focus`), invalid draws the ring in `err`. `Field` stacks a label, the control and a hint or error. `Kbd` is the keycap hint (fields, menu rows, tooltips) |
| `Badge` | `Neutral`, `Primary`, `Success`, `Warning`, `Destructive`, `OnArt`; never outlined. Labels are capitals in the wide display face (`Overline`); `Badge::status(label, tone)` adds the tone's wash and filled glyph; the rating chip is the UI face with a star per source (`Badge::rating(score, source)` / `Badge::score(Option<CardScore>)`): IMDb is the filled gold `rating` star, TMDB is the filled star in `rating_tmdb` (blue); the accessible label names the source; `.strong(true)` raises a neutral badge |
| `Menu` | `surface_3`, radius 12, 5 px padding, `rim_strong` + `lift_3`; 30 px rows (`Metrics::menu_row`) with a 15 px `ink_2` glyph and a `surface_5` highlight; separators are inset 6 % ink lines; `MenuItem::Header` is an overline; `.shortcut(..)` draws a `Kbd`; `.danger(true)` uses `err` |
| `ListRow` | Transparent at rest, `surface_2` on hover; selected is `surface_3` with a glowing 3 px lamp marker. Semibold title, `ink_3` facts (`.subtitle` or rich `.detail`). Group rows in a `Card` with 4 px padding |
| Loading | `Spinner`: an SVG arc over a faint track, rotated as a sprite (no relayout). `Progress`: a 3 px bar with a `lamp_head` bead and glow; indeterminate is a comet. `Skeleton`: the content's tint (`.tint(..)`) with a top light and a diagonal sheen sweep, synced across the window and throttled |
| `Alert` | `Info`, `Success`, `Warning`, `Error`, `Empty`; a `surface_2` tone (status tones add their wash) with a rim and a distinct icon; at most one action. Inline only, for content that belongs on the page (confirmations, workflow phases) |
| `Toast` | `AlertTone` tones on a `surface_3` card (radius `POPOVER`, `rim_strong` and `lift_3`, like the header panels): the tone glyph on a 28 px tile of its status wash, a semibold label, a muted description clamped to three lines, at most one action under the text (one tone above the card), a quiet close button, and for timed toasts a 2 px lamp timer line along the bottom (hidden under reduced motion). The notification panel reuses the same tone mark. `ToastHost` (one per window) takes derived `ToastSpec`s, enters with `POPUP_IN`, leaves with `POPUP_OUT`, and keeps the session's activity log (`log`, `unread_count`, `open_log`). The header `NotificationBell` block shows the unread badge. Product rules are in [UI › Toasts](ui.md#toasts) |
| `Popover` | `on_open` runs each time the panel opens (click, key or handle); `.align(Start/End)`; `.presentation(..)` forces a [presentation](#overlays-uiprimitivesoverlay); `.untriggered(focus)` has no trigger of its own: a menu entry opens it through its handle, and closing returns focus to `focus` |
| `StreamCard` (block) | One release on the Streams list: a `QualityTile` plate (resolution over the dynamic range, em dash when unknown), a source · codec headline with `CardChip`s (audio, languages, cam, pack, combined episodes), the mono release name, a `CardAccount` badge ("In <service>" or "Checking", never "cached"), size with bitrate, and a `HealthMeter` (bars plus a word, never colour alone). Radius `POSTER`; selected is `surface_3` with the 3 px lamp marker; a hover/selected play disc at pointer density (touch and TV play from the dock or inspector). Domain-free inputs; the view supplies every word |
| `window_frame` (block) | `WindowFrame` (inset, resize edges, `radius::PANEL` rim and `lighting::window_lift`; full-bleed when tiled), `DragRegion`, `WindowControls` (quiet icon buttons, Close hovers `err`). Rules in [UI › Window frame](ui.md#window-frame) |
| Artwork edge | `lighting::inner_edge(poster_edge)`: a 1 px line inside posters, stills and photos that follows the radius; never a border |
| `adaptive` | Not a variant set: content built for its container's `SizeClass` (see [Layout](#layout-themelayout)) |

- Every component implements all of its states: rest, hover, pressed,
  focus-visible and disabled, plus busy where relevant.
- **Disabled** means `ink_4` ink on a quieter fill (`surface_2`). Never fade
  the whole control. The exceptions: over artwork
  (`opacity::DISABLED_OVER_ART`), and toggle indicators, which dim to
  `opacity::DISABLED_LAMP`.
- **Focus is the halo** (`lighting::halo`: a 2 px `accent_text` ring and a
  glow outside the edge), drawn by `Pressable` and never moving layout. GPUI
  fills an outer shadow under the whole element, so the halo is a shadow only
  on opaque hosts; transparent hosts (ghost buttons, text tabs, rows at rest)
  get `interaction::focus_halo`, the same light as rings, as their last child
  (the host must not clip). Fields show focus with their inset ring instead.
- **A control is one tone above its container**: `surface_3` on panels,
  `surface_5` inside `surface_3` floating panels (`Button::in_panel`).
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
| `WindowedRows::new(count, width, gap, row)` | Equal-height rows in a page that scrolls as a whole; builds only those near the clip | `.keep(rows)`: the rows holding focus or an open menu, which stay built with their neighbours |

- `Stack`, `Cluster` and `ResponsiveGrid` forward `Element` to their `div`:
  they take `.id`, `.role`, listeners, `Styled` calls and children like a
  `div`, add no element to the tree, and carry no role. Call their own
  setters (`row_gap`, `align`) before `.id(..)`.
- `WindowedRows` (`ui::primitives::windowed_rows`) builds rows during prepaint,
  and only built rows are in the accessibility tree: give items
  `.aria_position_in_set` and `.aria_size_of_set`. Focusing the handle of an
  item that is not built works if its row is passed to `.keep` on the next
  render.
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
  pointer, a corner of the chrome). An overlay that opens from a trigger
  (popover, select, the header's Transfers, notifications and ⋯ menus) is a
  child of a wrapper that hugs the trigger and anchors to it as the parent,
  never to a point computed from the chrome.
- **One gap:** every trigger opens its overlay `layout::overlay::GAP` (6 px)
  away. `.offset(..)` exists only for point anchors (zero at the pointer, a
  clearance from a chrome corner) and debug-asserts on a parent anchor.
- **Placement** is logical: `Placement { side: Top/Bottom/Start/End, align:
  Start/Center/End }` (`BOTTOM_START` by default; `Start` is left, as GPUI has
  no right-to-left layout). Triggers near the right edge (header panels and
  menus) use `BOTTOM_END`.
- **One rule, `overlay::place`** (pure, tested), inside the window minus
  `layout::overlay::MARGIN` (plus the client-decoration inset):
  - The content goes on the preferred side and never covers its trigger.
    When it is longer than the room there, it moves to the opposite side only
    if that side has `layout::overlay::FLIP_ROOM_RATIO` (1.5) times the room;
    otherwise it stays, `GAP` from the trigger, capped to the room.
  - Across the side it is capped to the window width (height for side
    placements) minus the margins.
  - A `Start` or `End` alignment that does not fit swaps to the anchor's
    other edge when that one fits (a start-aligned select at the right edge
    lines up with the select's right edge); only then is it clamped.
- **Fitting:** `Anchored` lays its content out on its own in prepaint, places
  it, and when it got less than its natural size lays it out again in the
  capped size. Content that can be cut scrolls inside (`overflow_y_scroll`
  with an id, as `Popover` and `Menu` do), and a fixed-width body inside a
  panel adds `.max_w_full()` so it narrows with the panel on small windows.
  Content may still limit itself to `overlay::max_size` (the window minus the
  margin on each side).
- **Layers:** the overlay is deferred; `Layer::Popover` paints below
  `Layer::Menu` so a select inside a popover opens above it.
- The content keeps its own size (laid out as if nothing were around it), so
  give a panel its width. `overlay::surface(presentation, ..)` draws the
  floating card (`surface_3`, radius `POPOVER`, `rim_strong` and `lift_3`).
- The content owns its lifecycle and focus: `Presence` plays enter and exit,
  and Esc or a press outside dismisses it and returns focus to the trigger.

**Presentation.** `Presentation::Anchored` or `Presentation::BottomSheet`.
`overlay::presentation_for(SizeClass, Density)` is `BottomSheet` only for a
compact width at touch density; desktop (pointer) and TV are always anchored.
`Popover` and `Menu` resolve it from the window (`overlay::presentation`)
unless forced (`Popover::presentation`, `Menu::presented`); hosts pass
`menu.presentation()` to `Anchored`. A bottom sheet fills the window width at
its bottom edge over the `backdrop` (`CROSSFADE`), never comes closer
than `SHEET_TOP_CLEARANCE` to the top, rises with `SHEET`, and traps Tab.
In a sheet a menu's open submenu replaces its parent list and starts with a
Back row. A modal `Sheet` keeps a margin to the window; its body scrolls
while the title and actions stay in view. A width set on the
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
- **Focus ring** is visible on `focus_visible` (at TV density, whenever the
  control has focus) and never removed. It follows the
  host radius and never shifts layout.
- **Overlays:** Esc closes the overlay and returns focus to the trigger. An
  outside click dismisses non-modal panels. A Sheet traps focus.
- **Contrast** uses only the palette pairs listed above.
- **Motion** goes through a preset.

Known GPUI limits are documented, not worked around:

- There is no `disabled` attribute and no `aria-modal`. Disabled controls drop
  their click action and, except at TV density, their tab stop.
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

Build it from a `theme::motion::Spring` and the other `theme::motion` values in
`ui/motion/transition.rs`, choose its `Reduced` behavior, add it to
`transition::ALL`, and add a row to the presets table.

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
