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

## Settings window

- **The sidebar's page tabs have empty names** (`page tab ''`), so
  `page tab:Accounts` matches nothing. Use the ref from `tree -i`, or
  `page tab --nth N` in the order General, Accounts, Playback, Keyboard &
  Mouse, Storage, Appearance, About. (confirmed 2026-12-16)
