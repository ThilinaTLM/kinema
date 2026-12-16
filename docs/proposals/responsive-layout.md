# Responsive layout

**Status:** Draft · **Area:** UI

## Problem

The UI is laid out for desktop windows of about 1100 px and wider. Below that,
the toolbar collides with itself: the scope button, the Movies/Series tabs, the
search field and the trailing buttons overlap. At phone widths the leading
toolbar items are pushed past the window's left edge. Every interactive target
is sized for a pointer (28–36 px), not for touch or TV (48 dp). These are the
first blockers for [mobile platforms](mobile-platforms.md).

## Current state

Views use fixed metrics from `theme::layout::<view>` and flex layout, with no
notion of window size classes. The
[UI driver](../architecture/development.md#ui-driver) `sweep` checks every
scene at the phone, tablet, TV and desktop profiles and reports overlaps,
cut-off content, small targets and unfocusable elements. It is the acceptance
check for this work.

The accessibility tree is also the driver's view of the UI, so missing
semantics show up as gaps. Known gaps: the Browse scope button has no accessible
name in the lab scene, the Filters chip has no role, and the production Browse
grid scrolls without a `ScrollView` node.

## Options

1. **Window size classes** (compact < 600, medium < 840, expanded, plus a TV
   class chosen by input mode rather than size) as a theme value derived from
   the viewport each frame. Views pick a layout per class: for example, a
   collapsing toolbar (search becomes an icon that expands), a bottom or rail
   navigation on compact, and denser grids on expanded.
2. **Fluid only:** wrap and shrink with flex and min/max sizes, without
   classes. Simpler, but it can't change navigation patterns, and touch and TV
   need different structures, not just different widths.

## Recommendation

Option 1. Add the size class and an input mode (pointer, touch, D-pad) to the
theme, then make the toolbar responsive first because it fails at every size
below desktop. Make the driver sweep for the main scenes free of `overlap`,
`cut-off` and `unlabeled` findings, and free of `small-target` findings for the
touch and TV profiles once the input mode exists.

## Open questions

- Should TV be its own layout or the expanded layout with larger metrics?
- Should the sweep run in CI with a software Vulkan driver, and compare finding
  counts instead of pixels?
