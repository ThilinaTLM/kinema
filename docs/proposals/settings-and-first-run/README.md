# Settings page, first run and the player on single-window platforms

**Status:** Accepted (direction, 2026-12-28) · Wireframes approved · **Area:** UI / platform

[wireframes.html](wireframes.html) shows every Settings section and welcome
step. Switch the state, size and theme at the top.

## Problem

- Settings and the embedded player open in windows of their own. Phones,
  tablets and TVs have one window per app.
- New users find Settings hard to follow:
  - **Required and optional look the same.** A fresh install shows four equal
    **Connect** buttons, but only a debrid account is needed to play streams.
  - **Names are not explained.** Cinemeta, Torrentio and "Source" are explained
    only in tooltips, which touch and TV users can't easily reach.
  - **Related settings are apart.** Subtitle languages are in Playback, and
    OpenSubtitles is in Services.
  - **Phones hide the status words** and leave a coloured dot.
- The welcome sheet gives four steps equal weight. It starts with optional TMDB
  and ends with a storage limit that already has a good default.

## Decisions (2026-12-28)

| # | Decision | Why |
| --- | --- | --- |
| S1 | Settings and About are a **page in the main window on every platform** | One version to design, build and test. The cost: Settings can't stay open beside the main window |
| S2 | On desktop the embedded player **keeps its own window** | You can browse while watching |
| S3 | On single-window platforms the player is a **full-screen page in the main window**. Its host is not tied to Android, so a web version could use it | Same player view everywhere |
| S4 | Settings are **grouped by what the user wants to do**, with one visible line of help per row | See [Settings](#settings) |
| S5 | Welcome becomes a **full page with one required question** | See [First run](#first-run) |
| S6 | Web is **not planned now** | libmpv, the keyring, SQLite and the loopback server need browser replacements first |

S1 replaces the Settings half of
[D4](../responsive-and-android-support/README.md#key-decisions-to-make). S4
reverses two current [UI rules](../../architecture/ui.md#transfers-settings-quit):
"no page intros" and "explanations live in tooltips".

## Settings

| Section | Holds | Today |
| --- | --- | --- |
| **Streaming** | Debrid accounts, "Find streams with" (Torrentio or Peerflix) | Services |
| **Catalog** | Cinemeta, TMDB, Main catalog ("Search with"), Personal picks | Services |
| **Playback** | Player choice, player shortcuts | Playback, Shortcuts |
| **Subtitles** | Languages, OpenSubtitles | Playback, Services |
| **Storage** | Usage, limit, folder, export | Storage |
| **Appearance** | Theme, poster size, input, animations | Appearance |
| **About** | Version, setup guide, licenses, TMDB notice | About |

**Rows**

- A row is a name, one short line of help, a status and at most one action. The
  help line is always visible. Longer detail may stay in a tooltip, but nothing
  a user needs may be only there.
- On phones the status words move under the name. They are never only a dot.
- The connect panel lists its steps: open the token page, copy, paste. The
  verify-before-save rules do not change.

**Setup card.** At the top of Streaming, only while something blocks playback:
no debrid account, a rejected token or an unavailable keyring. It shows one
problem at a time and never says that all is fine. The Streaming entry has the
matching dot.

**Layout.** Wide windows show the section list beside the page. Phones show the
list with a summary under each name ("Real-Debrid connected"), then one section
at a time.

**Navigation**

- Settings opens over the current page. Back or Esc closes an open menu or
  connect panel first, then (on phones) returns to the section list, then
  restores the previous page with its scroll and focus. The page underneath is
  kept, not rebuilt.
- Opening Settings from the tray or a player window brings the main window
  forward, or recreates it. A full-screen player leaves full screen. Playback
  is not paused.
- Anything that opens a title or stream list, such as a player's **Choose
  stream**, leaves Settings.
- Leaving drops a half-typed token. A save already sent still completes.
- Typing does not start a Browse search while Settings is open.

Settings keys, stored credentials and `SettingsDestination` callers keep
working. No data migration is needed.

## First run

```mermaid
flowchart LR
  C["Choose<br/>Real-Debrid, AllDebrid<br/>or just browse"] -->|service| K["Connect<br/>open, copy, paste, check"]
  C -->|just browse| E["Extras<br/>TMDB, subtitle language"]
  K -->|connected, player works| E
  K -->|connected, no libmpv| P["Player<br/>install mpv or choose another"]
  K -->|later| E
  P --> E --> B["Start browsing"]
```

- **It is a full page**, not a sheet, so phones and long help text have room.
  The content is centred in the window both ways, with centred headings and
  left-aligned rows. When it is taller than the window it scrolls from the top.
- **The limit is not asked.** 20 GB stays the default, and Storage explains it.
- **The player step appears only** after an account was connected and libmpv does
  not load.
- **"You're ready to watch"** shows only when the account was verified and a
  player works. Otherwise the title is "Ready to browse".
- **Skip setup** is always available. When and how the welcome opens, and what
  it stores (`pending`, `completed`, `skipped`), do not change. Finishing
  through "Just browse" counts as `completed`.
- It keeps using the Settings rows and actions. There is no wizard-only
  credential code.
- Someone who skipped sees the need for an account again when they try to play,
  with a button to Streaming. Back returns to the same stream list.

## Player host

The view already adapts to phone and TV sizes. The work is in its lifetime,
which is tied to a native window today:

| Tied to the window today | Needed for a page |
| --- | --- |
| The registry stores a `WindowHandle<PlayerWindow>` | The player entity plus a host: window or page |
| `on_window_closed` releases the lease, and `on_window_should_close` flushes progress | One "end player" path that both hosts call, still **exactly once** |
| Shortcuts are filtered by window | Active only while the player page is showing |
| Focus, title, full screen and close call the window directly | Requests to the host |

- Back ends playback, as closing the window does, and returns to the page
  underneath.
- One player shows at a time. Starting another ends the first through the same
  path.
- The host is chosen by whether the platform supports several windows, never by
  `target_os`.
- **Build this with the first single-window platform**, not before: no shipped
  desktop feature would use it. How video reaches the screen stays a separate
  decision per platform ([Android](../responsive-and-android-support/android.md#embedded-playback)).

## Steps

1. **Settings as a page.** Move the current view into a main-window route,
   remove the window, and cover Back, focus, tray and player entry points with
   interaction tests.
2. **New sections and rows**, including the setup card.
3. **Welcome page.**
4. **Player host**, with the Android work.

Steps 1 to 3 can ship separately. Each updates
[ui.md](../../architecture/ui.md), [runtime](../../architecture/runtime.md) and
the lab scenes, and is checked at phone, tablet, desktop and TV sizes.

## Follow-up

[Debrid sign-in with a code](../debrid-sign-in.md) would replace the paste step.
The connect panel leaves room for it.
