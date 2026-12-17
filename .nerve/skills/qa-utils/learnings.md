# qa-utils learnings

Confirmed quirks of specific scenes and windows. Read "Driver" and your scene's
section before you start a session. What belongs here, and the size budget, is
in `SKILL.md` under "Improve this skill".

Entry format: one bullet under the scene it concerns (start a section if
needed): **what happens**, then what to do, then `(confirmed YYYY-MM-DD)`.
Update the date when you confirm an entry again, and fix or delete an entry
that no longer matches what you see.

## Driver

- **Clicking or typing into a window that `note:` said opened does nothing to
  it:** the new window stays inactive. Run `window <id or title>` first.
  (confirmed 2026-12-16)
- **Escape does not close the Settings window**, and it stays the active window.
  Later selectors for main-window elements then fail with `no element
  matches`. Run `window main`. (confirmed 2026-12-16)

- **Measuring frame cost:** start with `KINEMA_LAB_FRAMES=1` in the
  environment (the driver passes it through) and the lab prints
  `lab-frames: N frames in 2.0 s, cpu median/p95/max` to stderr every two
  seconds, in `/tmp/kinema-uidriver-<session>-*/app.log`. CPU is render to
  paint of the `Lab` view only. Use 1024x640 so Xvfb does not cap the rate.
  (confirmed 2026-12-17)

## `components` (the Lamp gallery)

- **The open menu is a pinned specimen** (`Menu::pinned`): it ignores Esc and
  outside clicks and its rows report `hidden not-focusable` until scrolled
  into view. Each section is a cached view of fixed height: a section that
  outgrows its height overlaps the next one, so adjust the `*_HEIGHT`
  constants in `design_lab/gallery.rs`. (confirmed 2026-12-17)

## Lab scenes without `-live` (`browse`, `detail`, `components`, …)

- **The header's Settings button opens nothing** in these scenes; only its
  tooltip appears. Use a main-window `-live` scene (`browse-live`,
  `library-live`, `detail-live-window-*`) for flows that open Settings.
  (confirmed 2026-12-16)
- **Clicking a poster card in `browse` replaces the grid with the detail
  view in the same window**, with a `Back` button. No new window opens.
  (confirmed 2026-12-16)

## `browse-live`

- **Card names follow `Title N, year, kind, IMDb rating`**, for example
  `The Quiet Orbit 1, 2024, Movie, IMDb 8.1`. Titles repeat with different
  numbers, so match with the number: `button:Quiet Orbit 1,`.
  (confirmed 2026-12-16)
- **Every card has a `Library status unavailable … Retry` button**, because the
  fixture's Library status fails on purpose. It doubles the Tab stops and adds
  `small-target` findings on touch and TV profiles. (confirmed 2026-12-16)
- **Tab reaches only the cards that are on screen**, then wraps to the toolbar.
  Arrow keys move through the grid and scroll it. Test remote navigation with
  arrow keys, not Tab. (confirmed 2026-12-16)

## `detail-live-local-*`

- **Personal state lives in a throwaway SQLite store** behind the real catalog
  worker (except `-failed` scenes, whose reads fail on purpose), so `click
  button=Refresh` re-reads the same Library, watched and progress values: a
  `diff` before and after shows only the focused Refresh button. Provider
  metadata is offline, and these scenes show no toasts (the main window owns
  them), so a refresh failure is not visible here. (confirmed 2026-12-17)

## Settings window

- **The `settings-*` scenes open their own 920×640 window** (Services scenes
  920×900, `settings-services-phone` 390×760), so `--profile` and `--size` at
  `start` do not size it; run `resize 360x780` (etc.) after `start`. Services
  fixtures connect, disconnect and Save without checking offline (the status
  updates); Check again does nothing. At phone width the page has a `button 'Back to Settings'` that
  returns to the section list (`page tab:Storage` opens a section). There is
  no drag command: drag a subtitle row with `xdotool mousedown`/`mousemove`/
  `mouseup` on the session's display (`status` prints it). (confirmed 2026-12-17)
