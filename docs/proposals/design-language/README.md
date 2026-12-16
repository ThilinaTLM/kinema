# Design language: Lamp

**Status:** Draft · **Area:** UI

The visual direction is **[board.html](board.html)**. Open it in a browser;
it works offline. The board has toggles for the UI and display fonts, a live
motion comparison, and the Browse, Detail, Player and TV screens drawn in
the proposed language.

## Problem

The UI looks old, inconsistent and like a web app. Reviewing the component
gallery (2026-12-16) found:

- **Borrowed look.** Components follow shadcn/ui: a 1 px border plus a tone
  step plus a soft shadow on cards, buttons, menus, toasts, sheets and
  tooltips. Radii are 4/6/8/12. That combination is what reads as "web".
- **Typography.** Inter is a neutral UI default, and nothing in the type ramp
  is cinematic. Titles over artwork look like headings in a document.
- **Loading.** Skeletons are flat grey blocks pulsing their opacity. The
  indeterminate bar moves a block with `left`, and the "spinner" is a
  bordered square with one colored edge.
- **Motion feels laggy.** Causes found in the code (measurements pending, see
  [Motion](#motion)):
  - Every animation frame notifies the whole owning view.
  - Lift, Rise and the progress sweep animate layout properties.
  - Poster hover stacks delays: intent 60 ms + overlay 280 ms + 30 ms per row,
    so the last row settles after about 430 ms.
  - Fills use linear ramps.
- **Icons** are a stock Lucide subset with no weights, no filled states and no
  size-specific tuning.

The user wants the theming, tokens and design language rebuilt from the
ground up: **cinematic, modern and compact**, native on desktop, mobile and
TV, not web.

## Decisions taken (2026-12-16)

- **References:** a blend of Apple TV's cinematic, artwork-led surfaces with
  the compact, crisp chrome of Linear and Raycast.
- **Brand:** keep the logo and the orange (`#FF7A45`); rebuild everything else.
- **Themes:** dark first. Light stays, designed second.
- **Process:** HTML mockups first ([board.html](board.html)), then the native
  build.
- **Board review:** the direction is right. The UI font is **Mona Sans** and
  the display font is **Archivo Condensed**. Poster cards **don't move on
  hover**: the edge brightens and the facts appear in place.

## Current state

- Tokens, layers and rules: [design system](../../architecture/design-system.md).
- Product character, including "compact density, 1 px hairlines, restrained
  radii" and "Inter and JetBrains Mono bundled": [UI](../../architecture/ui.md).
  This proposal replaces those visual rules. The product rules stay.
- The component structure is being rebuilt in parallel by the
  [component library](../component-library.md): `Metrics`/`Density`,
  `SizeClass`, layout primitives, `Pressable` and overlays. Lamp is the
  visual layer on top of that structure.

**GPUI constraints**, read from `vendor/gpui-pre` and `gpui-pre-wgpu`:

| Effect | Status |
| --- | --- |
| Blurred, spread and **inset** box shadows | Yes |
| Linear gradients, including Oklab interpolation | Yes |
| Per-sprite opacity and grayscale | Yes |
| Sprite transforms (rotation) | Yes, so spinners rotate without re-rasterizing |
| Radial gradients | **No**. Use baked images or shadows |
| Backdrop blur | **No**. "Glass" is baked from blurred artwork; the artwork cache already blurs off-thread |
| Transforms on a `div` (scale) | **No**. TV focus growth is a size change |
| Variable-font axes | **Ignored**: faces load at `NORMAL`. Ship static instances |
| Letter-spacing | **None**. The type ramp uses width and weight instead of tracking |
| OpenType features (`tnum`, `ss01`, …) | Yes |
| SVG icons | Rendered as one tinted alpha mask. Duotone means two stacked layers |
| Window materials | Mica on Windows only. macOS and Linux unverified |

## Direction: Lamp

Lamp means cinematic surfaces lit like a screening room, with the precision
of a native desktop tool. Its principles:

1. **Light, not lines.** Surfaces separate by tone steps and a key-light
   **rim**, a 1 px inset top highlight drawn as an inset shadow. Raised
   things get one soft shadow. There are no outlines on cards, menus, toasts
   or buttons.
2. **One lamp.** Orange is light. It is used for the primary action,
   progress, focus and the selection marker, with a glow. Everything else is
   neutral ink on near-black. Artwork supplies the rest of the color through
   ambient washes and baked blur.
3. **Titles are cinema.** Condensed display capitals for titles over artwork,
   a crisp grotesk for everything you read, and tabular numbers.
4. **Compact, not cramped.** Pointer controls stay 28–32 px on a 4 px rhythm.
   Touch and TV scale through `Metrics`, never through a redesign.
5. **Respond first, then move.** Feedback lands in the first frame, and
   movement uses short, interruptible springs. There are no stacked hover
   delays and no linear fades.
6. **Our own glyphs.** A Kinema icon set on one grid, with a weight per size,
   filled states for "on" and duotone only for empty states.

The research also considered "Glass Chrome" (native materials) and
"Editorial Dense" (Linear-like flatness):

- **Glass Chrome** depends on per-OS materials GPUI doesn't offer. It
  survives as the baked-blur header.
- **Editorial Dense** is less cinematic and weaker on TV. It survives as the
  pointer metrics.

## Token families (from scratch)

The values are the ones on the board. They become `ui/theme` modules, pinned
by tests, replacing today's `Palette` tables.

| Family | Proposal |
| --- | --- |
| **Surfaces** | `canvas` #07080A, `surface-1`…`surface-5` (#0E0F12 → #2E3038, cool, low chroma), and `well` (black at 38 % over the parent tone, for inputs and tracks). **A control is always one tone above its container.** |
| **Ink** | `ink-1` #F3F3F5, `ink-2` #A9ACB4, `ink-3` #70737C, `ink-4` #4A4D55 (disabled) |
| **Brand** | `accent` #FF7A45, `accent-hi` and `accent-lo` (hover and pressed), `accent-ink` #1C0D06, `accent-text` #FF9B72, `accent-glow` (42 %), `accent-wash` (12 %, selected) |
| **Status** | `ok` #3ED08A, `warn` #F4A62A, `err` #FF5F5F, each with a 10 % wash. Never shown by color alone |
| **Light** | `rim`, `rim-strong` (inset top highlights); `lift-1`…`lift-3` (paired soft shadows); `halo` (focus: 2 px `accent-text` plus a glow); `scrim` (text over artwork) |
| **Materials** | `solid`, `tinted` (artwork wash), `scrim`, `chrome-baked` (pre-blurred artwork strip for headers). `window-mica` is a later, Windows-only option |
| **Type** | Mona Sans for UI (static 400/500/600/700, width 100). Archivo for display (800/850 at width 75, and 650 at width 125 for overlines). JetBrains Mono (400/500). Ramp: hero, display, headline, title, body, label, caption, overline. `tnum` for every number. TV applies `type_step` |
| **Shape** | `r-control` 8, `r-poster` 10, `r-panel` 14, `r-sheet` 20, `pill` |
| **Space** | 4 px rhythm (4…48). Pointer controls 28/32, rows 36 |
| **Motion** | Springs as tokens (`spatial.fast/default/slow`, `effect.fast/default`), each with stiffness and damping. No preset is linear. Reduced motion stays instant |
| **Icons** | `IconSize` 12/16/20/24/32; `IconWeight` Light, Regular, Bold (chosen per size and density); `IconStyle` Outline, Filled ("on"), Duotone (empty states) |

## Typography

- **UI: Mona Sans** (OFL, GitHub), chosen 2026-12-16. It is crisp and
  slightly technical, and it has the widths.
- **Display: Archivo Condensed** (OFL), chosen 2026-12-16: condensed capitals for titles and expanded
  capitals for overlines and quality badges. The expanded width stands in for
  the tracking GPUI lacks.
- **Mono: JetBrains Mono**, kept. Add 500.
- **Not chosen:**
  - Inter, Geist, Manrope and Figtree read as web defaults.
  - Satoshi and General Sans are not OFL.
  - SF Pro can't be bundled.
- **Fallback:** CJK and emoji come from the system font through explicit
  `Font.fallbacks`. Their behavior per OS is unqualified.
- **Size:** 1.18 MB of static TTFs (see [Assets](#assets)). The variable
  Latin subsets in `assets/fonts/` next to this page are for the board only.

## Icons

- Fork **Phosphor** (MIT) into a Kinema-owned set. A build script writes the
  SVGs we use, in Light, Regular, Bold and Fill, plus duotone as two layer
  files.
- Phosphor glyphs are filled geometry, so each renders as one alpha mask.
  Stroke weight doesn't scale linearly with size; the weight is chosen per
  size bucket instead.
- Redraw the few Kinema-specific glyphs: the logo mark, transfers and quality
  marks.
- **Density mapping:** pointer 16 Regular, touch 20 Regular, TV 24 Bold.
  "On" states (saved, watched, the playing tab) use Fill.
- Keep attribution in `NOTICE` and Settings › About. Lucide goes away with the
  old set.

## Assets

Phase 0 (2026-12-16) staged the fonts and icons; the foundation step (below)
loads them. Regenerate from the repository root
(the scripts download pinned sources into `target/lamp-asset-cache/` and
check SHA-256 first):

```sh
python3 -B packaging/generate-lamp-fonts.py   # needs fontTools
python3 -B packaging/generate-lamp-icons.py   # stdlib only
python3 -B packaging/test_assets.py
```

Both scripts are deterministic: a rerun writes identical bytes.

**Fonts** (`crates/kinema-desktop/assets/fonts/`):

| File | Family / style | Weight, width | Size | Source |
| --- | --- | --- | --- | --- |
| `MonaSans-{Regular,Medium,SemiBold,Bold}.ttf` | Mona Sans | 400–700, 5 | 141–144 KB each | Unmodified upstream static, v2.0.27 |
| `ArchivoCondensed-ExtraBold.ttf` | Archivo Condensed / ExtraBold | 800, 3 (wdth 75) | 112 KB | Instance of Archivo[wdth,wght] |
| `ArchivoCondensed-Heavy.ttf` | Archivo Condensed / Heavy | 850, 3 (wdth 75) | 112 KB | Instance |
| `ArchivoExpanded-SemiBold.ttf` | Archivo Expanded / SemiBold | 650, 7 (wdth 125) | 113 KB | Instance |
| `JetBrainsMono-Medium.ttf` | JetBrains Mono / Medium | 500, 5 | 274 KB | Unmodified 2.304 release (Regular is already bundled) |

- **Mona Sans ships unmodified.** Its OFL reserves the name "Mona". The OFL
  FAQ (2.6) counts instancing and subsetting as modification, and a Modified
  Version may not use a Reserved Font Name. The upstream static TTFs keep the
  name legally. They are also newer (2.027 against 2.000) and hinted.
- **Archivo** has no Reserved Font Name, so the instances are renamed
  "Archivo Condensed" and "Archivo Expanded". The name table follows Inter's
  static convention: nameID 1/2 are the legacy family and style, 16/17 the
  typographic family and style, nameID 10 records the source. 850 has no
  standard style name, so it is called "Heavy" (`usWeightClass` 850).
  Overlaps are kept with the TrueType overlap flag (no `skia-pathops`).
- **Subset:** Archivo keeps Latin, Latin-1, Latin Extended-A/B and
  Additional, IPA, combining marks, Greek, punctuation, currency, arrows, math
  and geometric shapes. That keeps 807 of 834 glyphs and drops only glyph
  names. All GSUB/GPOS features stay; the test checks `tnum` in every
  proportional face (JetBrains Mono is tabular by construction).
- **JetBrains Mono** comes from the 2.304 release rather than google/fonts,
  whose variable font is the older 2.211.
- **Coverage gaps:** no Lamp face has ★ (U+2605); use the `star` glyph. Mona
  Sans also lacks µ, soft hyphen, Ŏŏ, ĸ, ŉ and ſ, which come from the system
  fallback.

**Icons** (`crates/kinema-desktop/assets/icons-lamp/`): Phosphor core 2.1.1
(the npm package, pinned by SHA-256 and npm SHA-512; the board's glyphs match
it byte for byte). There are 61 glyphs: every current `IconName` plus the
board's extras, in `<name>.{regular,light,bold,fill}.svg` and
`<name>.duotone-{bg,fg}.svg`, 366 files totalling 132 KB. The README there has
the Kinema → Phosphor table, the `IconName` → file table and the redraw TODOs
(logo mark, transfers, quality marks). `BookmarkOff`, `BookmarkFilled` and
`StarFilled` become styles of one glyph.

## Components in Lamp

The board shows each of these. The behavior comes from the component
library's `Pressable`; Lamp is the face.

| Component | Lamp treatment |
| --- | --- |
| Buttons | Tone plus rim; hover is one step lighter, pressed two. The primary is the lamp, with a top highlight and a glow on hover. Ghost buttons are ink only |
| Segmented | A well track with a **sliding thumb** (spring) |
| Tabs (scope, seasons) | Ink-only text tabs, with a lamp underline that glows |
| Fields | Wells. On focus, the well brightens and gets a 1.5 px `accent-text` inset ring plus glow. No border at rest |
| Toggles | Switch with a spring knob; checkbox with the check scaling in |
| Badges | Never outlined. Quality badges in expanded display capitals; status badges as a wash plus an icon |
| Menus, toasts | `surface-3`, `rim-strong`, `lift-3`. Separators are 6 % ink lines inset from the edges. Toasts carry a 2 px timer line |
| Lists | The hover tone is raised. Selection is `surface-3` plus a glowing 3 px lamp marker |
| Posters | `r-poster` 10, an inner 5 % edge, `lift-1`. Hover **never moves the card**: the edge brightens (22 % ink ring), a top sheen fades in, `lift-2`, and the facts appear over a scrim at once (no intent delay). TV focus is a size step plus a white halo |
| Focus | `halo` everywhere. It never moves layout |

## Loading and progress

- **Poster placeholders** carry the artwork's palette color, which we already
  extract, with a slow diagonal **sheen** instead of a grey pulse. Text
  skeletons use the same sheen. The sheen moves a gradient, not layout.
- **Determinate progress** is a thin 3 px lamp bar with a glowing head.
  Downloads, episode progress and the play-preparation panel all use it.
- **Indeterminate progress** is a short comet sweeping the bar.
- **Spinners** are rotating arcs, which are SVG sprite rotations in GPUI (no
  relayout). A determinate ring is for small spaces.
- **Player buffering** is a white arc over the video, shown only after
  300 ms.

## Motion

The frame-pacing investigation (2026-12-16) used real-display frame logging
plus the lab. Its results, in order of impact:

1. **Every animation frame re-renders the whole window.**
   - `request_animation_frame` notifies the calling view, and that dirties its
     ancestors. Kinema caches no views.
   - A poster hover rebuilds 40 views and 684 layout nodes per frame
     (2–3.5 ms in release, 4–6 ms in debug).
   - Looping skeletons keep the window redrawing at the display rate.
   - A spike with `.cached()` poster cards cut a hover frame to 6 views and
     174 nodes. Cached views used to **drop out of the accessibility
     tree**; vendored patch 0015 now replays their nodes, focus and actions
     on reuse (phase 0, see `vendor/patches/README.md`).
2. **Debug builds are slow twice over.** `kinema-desktop` builds at
   opt-level 0, and debug turns on Vulkan validation (+0.8 ms per present).

   | Build (Intel iGPU) | Frame (median) |
   | --- | --- |
   | Debug | 4.5–5.2 ms |
   | Debug at opt-level 1 | 3.7 ms |
   | Release | 3.1 ms |

   At 165 Hz the debug build drops every other frame; release holds the
   frame budget.
3. **The lab under-represented motion.** Unfocused Xvfb windows are capped at
   30 fps, which gave about 20 distinct frames per second in recordings.
   Fixed in phase 0: the UI driver focuses the lab window. A 280 ms crossfade
   at 1024×640 went from 20–22 to 53–60 distinct frames/s, and a menu opening
   from 17 to 48–60 (`frames VIDEO --rate`). At 1440×900 the Xvfb present path
   on the reference laptop still limits it to about 30 (it was 20), so judge
   smoothness at 1024×640 or smaller.
4. **The presets feel slow.**
   - Poster facts are readable only after 430 ms.
   - Popups start at opacity 0, so their first frame is invisible.
   - `Tween` restarts at zero velocity on every retarget, so wheel glides
     surge.
   - The spring tolerance (0.001) keeps animating for about 1.5× its
     duration.
   - Loops are not phase-locked.

**Fixes:**

- **Animate in leaf views only.** Keep page render lean. Cache heavy
  siblings (grid rows, header) once the a11y-replay patch lands. Use one
  loading animation per region, not one per card.
- **Spring tokens that keep velocity.** Use GPUI `SpringAnimation`, and
  `step_ramp` for moving targets. With `k = (2π/response)²` and
  `c = 4πζ/response`:

  | Preset | Response | ζ | Use |
  | --- | --- | --- | --- |
  | `snap` | 70 ms | 1 | Fills, press |
  | `quick` | 120 ms | 0.9 | Popovers, menus, tooltips; exits about 90 ms |
  | `smooth` | 220 ms | 1 | Sheets, columns, pages |
  | `lively` | 180 ms | 0.75 | Segmented thumb, switch |

  Tolerance is about 0.004 for color and opacity, and 0.25 px for position.
- **A visible first frame.** Entries start at opacity 0.3 and 4 px, or from
  the input time. Poster hover is immediate: no intent delay, at most two
  rows staggered by 20 ms, done in about 220 ms.
- **Reduced motion** keeps crossfades of 100 ms or less and drops movement
  and loops.
- **Loops** use `repeat_synced()`. Use `with_max_fps` only for slow ambient
  sheen.
- **Loading primitives by cost:**
  - **Spinner:** one SVG arc rotated with `with_transformation`. It is
    rasterized once, so it is the cheapest.
  - **Shimmer:** a two-stop `linear_gradient` band per region, phase-locked
    and offset by x.
  - **Comet bar:** two quads.
  - **Determinate ring:** a canvas path. It adds a 4× MSAA pass, so use it
    sparingly.
- **Dev profile (done, phase 0):** opt-level 1 for `kinema-desktop` and
  `kinema-core`. A one-line edit rebuilds the app and lab in 4.7–5.0 s
  (4.6–4.8 s before); a clean rebuild of the two crates takes 35 s (19 s).
- **Vulkan validation (done, phase 0)** is opt-in (`WGPU_VALIDATION=1`),
  vendored patch 0014.
- **Platform (unconfirmed):**
  - On X11, the refresh timer uses the first monitor's rate, not the
    window's monitor's.
  - Animations sample the clock at render, not at presentation.
  - Uneven compositor pacing was seen on a hybrid-GPU laptop.

## Rules that change

When this ships, update these architecture pages:

- `ui.md` › Product character: replace "1 px hairlines, restrained radii"
  and "Fonts are bundled (Inter, JetBrains Mono)".
- `design-system.md`: all token tables, the contrast guarantees (recomputed
  for the new palette), motion presets, and a hard rule: "no outlines on
  surfaces; separate by tone and light".
- `brand.md`: the type and icon attributions.

## Plan

```mermaid
flowchart LR
  A["Board review<br/>(this proposal)"] --> B["Tokens v2<br/>palette, light, type, shape,<br/>springs, icon tokens"]
  B --> C["Fonts + icon pipeline<br/>static instances, Phosphor fork"]
  B --> D["Motion fixes<br/>view isolation, springs"]
  C --> E["Primitives re-skinned<br/>on Pressable / overlays"]
  D --> E
  E --> F["Blocks and views:<br/>Browse, Detail, Streams, Player,<br/>Settings, sheets, toasts"]
  F --> G["Light theme, TV and touch passes"]
```

**Foundation shipped (2026-12-16):** tokens v2 (palette roles, `lighting`,
the type ramp, shape, spring presets, icon tokens), the fonts and icon
pipeline wired into the app, and the motion fixes (velocity-keeping `Tween`
and wheel glides, visible first frames, no hover intent, synced loops). Their
rules are in the [design system](../../architecture/design-system.md). Next:
primitives re-skinned on Pressable and overlays, then blocks and views.

The [component library](../component-library.md) structure work (Pressable,
overlays, API consistency) continues underneath. Its visual choices follow
this proposal once it is accepted.

## Open questions

- **Corner radii:** are poster 10 and control 8 right, or should posters be
  sharper (6) for a more "film" feel?
- **Ambient brand light:** should the faint orange and violet light on the
  Browse canvas stay, or should Browse be pure black and leave color to
  posters?
- **Window materials:** is Mica on Windows worth a platform-specific
  material later?
