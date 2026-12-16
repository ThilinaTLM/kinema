# Mobile platforms

**Status:** Accepted (direction) · **Area:** platform

## Problem

Users want Kinema on Android phones, tablets and Android TV. Kinema is a desktop
app today.

## Current state

The UI is GPUI, which has no supported Android backend. Embedded playback
depends on desktop GPU interop (see [playback](../architecture/playback.md)).
`kinema-core` is pure Rust and could be reused. GPUI already has the pieces a
port would build on: AccessKit semantics, touch input events
(`PlatformInput::Touch`, `LongPress`, `TouchDrag`) and a `Platform` trait.

## Decision

Target **Android and Android TV** with our own GPUI platform implementation.
iOS is out of scope for now. Build in this order, so that each step can be
checked on Linux before any device work:

1. **Responsive layout** of the current UI, from phone to TV sizes, checked
   with the [UI driver](../architecture/development.md#ui-driver). See
   [responsive layout](responsive-layout.md).
2. **Input models:** touch targets and gestures, and D-pad focus navigation
   for TV (every action reachable by focus, with visible focus).
3. **An Android platform backend** for GPUI (window/surface, input, text
   input, lifecycle, AccessKit's Android adapter), plus embedded playback on
   Android.

## Open questions

- Is the Android backend a vendored patch, a separate crate, or upstream work?
- Embedded playback on Android: libmpv with a `SurfaceView`, or the platform's
  media stack?
- Packaging, signing and store distribution.
