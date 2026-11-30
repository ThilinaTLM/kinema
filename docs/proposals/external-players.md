# External player discovery and reconnects

**Status:** Draft · **Area:** playback

## Problem

When an external player reconnects late, for example after a long pause, its
lease may already be gone. Only mpv and VLC are supported by name.

## Current state

- Players are launched with argument lists. Lookup and the Settings view of
  found executables are described in
  [playback](../architecture/playback.md#external-players).
- Kinema never kills external players and never infers their state (see
  [playback](../architecture/playback.md#external-players)).
- The lease ends when the user stops the session or quits Kinema.

## Options

1. **Reconnect grace:** after the last request, keep a lease alive for N minutes
   so the player can seek or resume, then release it.
2. **More players** (IINA, MPC-HC, Infuse via URL scheme), each with its own
   argument template and discovery entries.
3. **Uninstall-entry discovery** on Windows (`InstallLocation` of uninstall
   keys), if App Paths turns out to miss common installs.

## Open questions

- How long should the grace period be? Should it be different for local files
  and remote acquisitions?
