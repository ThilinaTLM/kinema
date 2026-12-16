# Kinema component library

**Status:** Draft · **Area:** UI

## Problem

Kinema's UI is built from in-house primitives and blocks on GPUI, under a
strict [design system](../architecture/design-system.md). The tokens and the
rules are good. The components themselves grew one at a time, so they don't
compose well:

- sizes are fixed constants inside each primitive
- there are four ways to do hover and pressed states, and three focus rings
- variants are passed as booleans
- views hand-roll controls that a primitive should own
- there are no layout primitives
- each overlay is placed by hand

This proposal turns `ui/primitives` and `ui/blocks` into **Kinema's own
component library**: reusable, composable, adaptive, and faithful to the
design system. **It is for every platform, desktop first.** Every step is
useful on desktop by itself.

The same foundation is what makes the
[responsive and Android work](responsive-and-android-support/README.md)
possible. Density, size classes and touch become one change in the library,
not about 95 edits across views. The mobile- and TV-specific components that
work needs live here too
([adaptive components](#adaptive-components)).

The proposal is based on:

- an audit of `ui/`
- a study of Zed's `ui` crate and gpui-kit (formerly `gpui-component`)
- the Android, Compose and Flutter guidance

We study those libraries for patterns only. Adopting gpui-kit or
`gpui-component` as a dependency stays ruled out.

## Current state


The design system is already strong:

- tokens, a motion layer and the `design_tokens` scan
- `RenderOnce` builders with stable ids and accessibility roles
- `StateView` for page states
- `Popover`, built on keyed state
- `detail/layout.rs`, a pure and tested layout policy

The gaps, from the audit (counts are greps):

| Gap | Evidence |
| --- | --- |
| **Sizes are constants, not inputs.** | `Button` picks `size::CONTROL_SM` or `CONTROL` itself (`button.rs`). About 95 direct references to control and page tokens exist (`CONTROL*`, `ROW*`, `CHIP`, `ICON_TARGET`, `PAGE_INSET`, `TOOLBAR_*`) |
| **Responsiveness reads only the window.** | About 14 `window.viewport_size()` sites. `container_query` is unused. Measuring bounds with `canvas` gives a one-frame lag (`detail/hero.rs`) |
| **Four ways to do hover and pressed** | `state_fill`/springs, `StateStyle` (used only by `ListRow`), hand-rolled `on_hover` with keyed state, and raw `.hover(..)` colors (15 sites, not animated) |
| **Three ways to draw the focus ring** | Inset `focus_ring`, a border-width swap, and `border_2()`. The scope chip, the Detail back button and the popover trigger set no base border, so focus probably adds 2 px (this needs a runtime check) |
| **Variants as booleans and raw pixels** | `Segmented::toolbar(bool)`, `compact(bool)` on three toggles and chips, `Icon::size(Pixels)`, `Progress::size(Pixels)` |
| **Inconsistent callbacks** | `ChoiceCard` drops the `ClickEvent`, so it can't tell keyboard from pointer. `on_close` has two signatures in `toast.rs`. `Card::on_click(id, h)` takes the id, unlike the other primitives |
| **Hand-rolled controls in views** | Settings sidebar tabs, season tiles (a radio group built from divs), the scope chip, the Detail back button, notification rows and the Settings form row |
| **Overlays placed by hand** | Five `deferred(anchored())` sites with the same anchor, offset and snap logic: popover, context menu, select, main-window menu, player chrome |
| **No layout primitives** | `div().flex().flex_col().gap(..)` repeated everywhere. Column math is in three places (`browse.rs` `columns`, `detail.rs` `GridFit`, `episodes.rs`) |
| **Container traits are rare** | Only 5 types implement `Styled` and 6 implement `ParentElement`, so views wrap primitives in extra `div()`s |
| **Scan blind spots** | `border_1()`/`border_2()` (15 sites) and raw `.hover(..)` pass the token scan |

## What GPUI 0.3.9 already gives us

These are all in `vendor/gpui-pre`, and most are unused:

- **`container_query(|size, window, cx| ..)`**
  (`elements/container_query.rs`). It is the CSS container query: the element
  takes its size from its parent's layout, then builds its children for that
  size in the same frame, with no lag. Its contents can't change its own
  size, which is right for panes and wrong for shrink-wrapped content.
- `Styled`, `ParentElement` and `StyleRefinement`/`Refineable`, which let
  custom components accept style and children like a `div`.
- `tab_index` and `tab_group` (scoped tab order), `tab_stop(false)` on
  containers, and `focus_visible`.
- Gesture output:
  - `ClickEvent::Touch { long_press }`
  - `LongPressEvent`
  - tooltips shown on long press (`div.rs`)
  - `ScrollPhysics::android()`
- Accessibility setters we don't use yet: `aria_numeric_value` (sliders),
  `aria_orientation`, `aria_row_index`.
- `Entity::cached`, `list` and `on_children_prepainted`.

## Patterns worth adopting

| Pattern | From | How it fits here |
| --- | --- | --- |
| **One base with capability traits.** `ButtonLike` holds click, disabled, toggle, width, `tab_index` and focus; `Button` and `IconButton` wrap it. Traits: `Clickable`, `Disableable`, `Toggleable`, `FixedWidth` | Zed `ui` | A `Pressable` base in primitives (see below) |
| **Tri-state toggle type** (`Unselected`, `Indeterminate`, `Selected`, with `From<bool>`) | Zed | Replaces `Option<bool>` in `WatchedToggle` and the checkbox |
| **Density resolved from context**, each step an explicit triple | Zed `DynamicSpacing`, `UiDensity` | Our `Metrics` global. Zed's density changes **spacing only**; ours must change targets too |
| **`Size` enum on sizable components** (`XSmall`…`Large`) | gpui-kit `Sizable` | A `ControlSize` enum resolved through `Metrics`. We don't copy its `Size(Pixels)` escape hatch or its shorthand ladder, which break our token rules |
| **`selected` separate from `open`** on triggers | gpui-kit `Selectable` | Header chips and the scope chip: the current scope versus an open menu |
| **Logical overlay placement** (top, bottom, start, end) | gpui-kit `Sheet` | A popover becomes a bottom sheet on compact widths with one placement change |
| **A window-level root** that hosts overlays and restores focus on close | gpui-kit `Root` | Not adopted: `Presence` and each overlay's own focus return already cover it (step 6) |
| **Page classes from the window, pane classes from the container** | Compose `WindowSizeClass`, Flutter `MediaQuery` vs `LayoutBuilder` | `SizeClass` for page structure; `container_query` for nested panes |
| **Check height too** (landscape phones are compact in height, < 480) | Android size classes | `SizeClass` gets a height axis; the player and the header use it |
| **48 dp minimum interactive size, reserved in layout** | Compose `minimumInteractiveComponentSize` | `Metrics::min_target`; the hit area may exceed the visual |

## Pitfalls to avoid

- **Density by compile target.** gpui-kit's `is_mobile()` is a `const fn` on
  the target OS. A tablet with a keyboard, or a desktop touchscreen, then gets
  the wrong metrics. Our density is chosen at runtime.
- **Copying Zed's density literally.** Zed's density is experimental, changes
  only spacing, and its button heights stay fixed. It also scales with rems,
  while our tokens are px. `WithRemSize` would not reach them.
- **`visual_viewport_bounds()` for layout.** It shrinks when the soft keyboard
  opens. Use `viewport_size()` for classes and `WindowInsets` for the
  keyboard.
- **Assuming density scales text.** Flutter's `VisualDensity` does not. Our
  TV type step is a deliberate choice, so keep it explicit in `Metrics`.
- **`container_query` for content that must size itself.** It cannot
  shrink-wrap. Use it only for panes whose size comes from the parent.
- **Claiming mobile readiness from a library README.** gpui-kit itself says
  only a few components were checked on mobile.

## Options

1. **Incremental refactor of `ui/primitives` and `ui/blocks` into a library
   (recommended).** The steps below run in dependency order. Each is small,
   keeps desktop pixel-identical (checked with `diff` of lab screenshots), and
   ships on its own.
2. **A separate `kinema-ui` crate.** It would give clean boundaries and
   faster builds for UI work, but the layer rules and the token scan already
   give the boundaries. Moving files first would add churn without changing
   behavior. Reconsider once the APIs settle.
3. **Adopt an external kit** (gpui-kit). Ruled out by project rules. Its
   version (`gpui-pre` 0.3.16) doesn't match our patched 0.3.9 anyway.

## Recommendation: steps

These steps run in dependency order. Each one is small, keeps desktop
pixel-identical (checked with `diff` of lab screenshots), and ships on its
own.

1. **`Metrics` and `Density` in `ui/theme`.** Shipped; the rules are in
   [design system › Metrics and density](../architecture/design-system.md#metrics-and-density-thememetrics).
   - A global next to `Theme`, read with `theme::metrics(cx)`.
   - It holds `control(ControlSize)`, `row`, `row_tall`, `chip`,
     `icon_target`, `min_target`, `page_inset`, `toolbar_height` and
     `type_step`.
   - A test pins `Metrics::pointer()` to today's values.
   - Primitives switch from `size::CONTROL*` to `metrics.control(..)`. The
     page and toolbar tokens follow.
2. **`SizeClass` in `ui/theme/layout.rs`.**
   - A pure `SizeClass::for_size(Size<Pixels>)` with a width class (compact,
     medium, expanded) and a compact-height flag, with tests.
   - It replaces the stale `breakpoints` and their comments.
   - **Pane-level** decisions use `container_query`: the Streams inspector
     versus the dock, and the Settings content. Before relying on it, add one
     `ui-probe-test` case confirming that focus, tab stops, hit-testing and
     the accessibility tree work for children built in prepaint.
3. **`Pressable` base primitive.** Shipped; the rules are in
   [design system › Component conventions](../architecture/design-system.md#component-conventions).
   Button, ListRow, ChoiceCard/Chip/Tile, Card, Checkbox/Switch/Radio,
   Segmented and Tabs items, the Select and Popover triggers and the toast
   close button are thin wrappers. Focus is the Lamp `halo` (a shadow on
   opaque hosts, `interaction::focus_halo` rings on transparent ones), never
   an inset ring or a border swap. Context menus also open on a touch long
   press through the same listener.
4. **API consistency.** Mostly shipped:
   - `ControlSize` replaces `toolbar()` on `Segmented`, `Tabs` and
     `TextInput::set_size`; `ButtonSize` maps onto it. `SearchField` and
     `Select` still take `toolbar_style()` for the header glass (left: one
     `Material`/size pair).
   - `ToggleState` is the tri-state.
   - Container primitives with `Styled` + `ParentElement`: `Card`, `Field`,
     `Section`, `Skeleton` (styled only). ListRow, Sheet and Popover content
     are still slot-based (left).
   - `MenuItem::action(..)` with modifiers replaces struct literals.
5. **Layout primitives.**
   - Thin builders over `div` that read spacing from tokens: `Stack`
     (vertical or horizontal), `Cluster` (wrapping row) and `Split` (side
     panel that collapses by container width).
   - A `ResponsiveGrid` whose column math is one pure, tested function,
     replacing `columns`, `GridFit` and the episode grid formula.
6. **`OverlayHost` and `Anchored` placement.** Shipped as
   `overlay::Anchored` and `Presentation`, without an `OverlayHost`; the rules
   are in [design system › Overlays](../architecture/design-system.md#overlays-uiprimitivesoverlay).
   - One primitive for the five anchored overlays, with logical placement and
     viewport clamping.
   - On compact widths, menus and popovers can present as bottom sheets.
7. **Move the hand-rolled controls onto primitives.**
   - Settings tabs → `Segmented` (vertical), or a list.
   - Season tiles → `ChoiceTile`.
   - The scope chip and the Detail back button → `Button`.
   - Notification rows → `ListRow`.
   - The Settings form row → a `FormRow` block that stacks the label above
     the control on narrow containers.
8. **Make the token scan stricter.** Shipped for `border_N()` and raw
   `.hover(|..|)` (everywhere scanned) and any `.border*(` in primitives
   (Lamp: tone and rim, never borders). Left: `aria_numeric_value` on the
   player sliders (views).

```mermaid
flowchart LR
  M["1 · Metrics + Density"] --> P["3 · Pressable"]
  S["2 · SizeClass + container_query"] --> L["5 · Layout primitives"]
  P --> A["4 · API consistency"]
  P --> O["6 · Anchored overlays"]
  A --> V["7 · Views onto primitives"]
  L --> V
  O --> V
  V --> AD["9 · Adaptive components"]
  AD --> R["Responsive and Android work:<br/>per-view layouts"]
  X["8 · Stricter scan"] -.-> V
```

### 9. Adaptive components

These are components whose presentation depends on density or size class.
Views ask for the intent (a menu, a picker, a side panel), and the library
picks the form.

| Component | Pointer, expanded | Touch or compact | TV |
| --- | --- | --- | --- |
| `Menu` / `ContextMenu` | Anchored menu; right-click or Menu key | Long press; a bottom **action sheet** on compact | Anchored menu, focus starts on the first row |
| `Popover` (Transfers, notifications) | Anchored panel | A bottom **sheet** | Anchored panel |
| `Sheet` | Centered, `SHEET_WIDTH` | Full width, full height on phones | Centered |
| `Split` (Streams inspector, Settings) | Side panel | Stacked, or a route | Side panel |
| `SearchField` in the header | Field | Icon that expands over the header | Field; system IME |
| `ScrollArea` | Thin scrollbar, wheel glide | Overlay indicator while panning, Android physics | Focus-driven scrolling |
| `Tooltip` | Hover | Long press | Focus (TV) |
| `RouteHost` | — (desktop opens windows) | Full-screen Settings and player routes with Back | Same as touch |
| Focus ring | `focus_visible` only | `focus_visible` only | Always visible, plus a focus scale on cards |

Mobile-specific components (action sheet, bottom sheet, route host, overlay
scroll indicator) are part of the library like any other component. They are
not an Android fork of it, and the design lab shows them on desktop with
`--density touch`.

The per-view layouts that use these components are in the
[responsive proposal](responsive-and-android-support/responsive.md#per-view-layout).

## Design-system changes when this ships

- [design-system.md](../architecture/design-system.md):
  - `Metrics`, `Density` and `SizeClass` under Tokens.
  - `Pressable`, the layout primitives and `Anchored` overlays under Components.
  - The callback and `ControlSize` conventions.
  - New hard rule: interactive primitives go through `Pressable`.
  - New hard rule: no raw `.hover(..)` or `border_N()`.
- The design lab gets a **density switch** (`--density`) and scenes for the
  new primitives at each density.
- `ui.md` loses nothing; product rules stay there. The library's API
  conventions go in the design system.

## Open questions

- **`container_query` and focus (answered).** Building children in prepaint
  keeps them intact. `primitives::adaptive`'s `ui-probe-test` cases show that
  `focus_next`/`focus_prev` reach the content, clicks hit it, the size
  arrives in the same frame, and `use_keyed_state` keeps one entity across
  frames and across a class change. GPUI pushes accessibility nodes during
  prepaint, so the content's nodes nest under their ancestors. The test
  platform has no accessibility adapter, so the `adaptive` lab scene confirms
  the tree with the QA driver. One caveat: the content is built after the
  render pass, so work that must follow it (applying pending focus) moves into
  the closure. Step 2 builds the Streams page this way.
- **One density per app.** Is that enough? It is, if density follows the
  device. It isn't, if a desktop ever wants a TV-density player window.
- **Component metadata.** Should lab scenes carry it (status, scope), like
  Zed's `Component` registry? The design lab covers the gallery role today.
- **Spatial focus.** Can bounds be collected for it without a GPUI patch?
  The audit found no public API besides `on_children_prepainted`. See
  [input](responsive-and-android-support/input.md#d-pad-and-spatial-focus).
- **Crate split.** Should the library move into a `kinema-ui` crate once its
  APIs are stable (option 2)?
