# UI

Desktop v3 is Kinema's only UI. It is built directly on GPUI with in-house
components. This page covers product rules: what screens do and how they behave.
How to build them (tokens, layers, components, motion) is in the
[design system](design-system.md), and those rules are strict.

## Product character

Kinema is a **media browser, not a dashboard.** These principles are in priority
order:

1. **Artwork first.** The chrome is near-black and quiet so posters carry the
   color, and brand orange is the only lamp in the room. Dark is the default
   theme regardless of the OS setting, and Light is available.
2. **One screen, one job.** Home → Detail → Streams → play. There are no
   dashboards, no tab bars and no left rail. Back restores the exact previous
   context.
3. **Strong defaults, few knobs.** Every setting has to earn its place.
   Settings apply immediately, with no Save/Revert bar and with errors shown per
   field.
4. **Desktop native, cinematic.** Compact density (pointer controls 28–32 px on
   a 4 px rhythm). Surfaces separate by tone and light, never by 1 px boxes;
   titles over artwork are set in condensed display capitals. Hover,
   right-click, Menu or Shift+F10, and the keyboard work everywhere. Settings
   and About are a page in the main window on every platform; only players have
   windows of their own.
5. **Respond first, then move.** Feedback lands in the first frame; movement
   uses short, interruptible springs and shows where things come from and where
   they go. Posters never move on hover. Nothing animates decoratively, and
   reduced motion keeps only short crossfades.

The visual language is Lamp ([design system](design-system.md)). Fonts (Mona
Sans, Archivo Condensed and Expanded, JetBrains Mono) and the icon set
(Phosphor-based) are bundled, so rendering is the same on every OS.

## Navigation and screens

```mermaid
flowchart LR
  B["Home<br/>Discover | Browse | My Kinema"] -->|"poster: click / Enter"| D["Detail"]
  D -->|"Play (movie) / episode"| S["Streams"]
  S -->|"Back / Esc"| D
  D -->|"Back"| B
  S -->|"Play"| P["Player window"]
  B & D & S <-->|"Settings / Back"| G["Settings"]
  B -. "toolbar ⇅" .-> T["Transfers popover"]
```

### Toolbar

There is one header language for every main-window view, and only the
contents of its slots change. The header is the window's **title bar**: a solid
`surface_1` band `toolbar_height()` tall (44 px on pointer, 56 touch; TV keeps
the overscan inset above its controls) with a hairline `separator` along its
bottom edge and the frame's top corners. Pages are laid out **below** it and
never scroll under it; there is no scrim or translucency. Once the page has
scrolled, the bottom edge firms up toward `rim_strong`
(`toolbar::scroll_edge`, read at paint time). Header controls are
`toolbar_control()` high (`ControlSize::Md`). Settings has the Detail header with
its title beside Back, and drops the Settings button.

| Slot | Home | Detail / Streams |
| --- | --- | --- |
| Leading | Logo mark, **Discover / Browse / My Kinema** text tabs (lamp underline), kind segmented control (All/Movies/Series; each page keeps its own choice) | Back (a quiet icon button) |
| Center | Search, 180–440 px (112 px minimum when the header also holds window controls) | — |
| Trailing | **Filters** chip with an active-count badge (not on Discover or Overview), then the global capsule, a vertical rule, then the [window controls](#window-frame) | Global capsule, rule, window controls |

The global capsule holds the transfers status, the
[notifications](#toasts) bell, Settings and the overflow menu (Open local file,
Refresh, About, Quit). **Filters** is the only home for
advanced options, so the header never grows. Facets are never faked: if the
primary provider can't filter server-side, Kinema offers only "sort loaded
results" and says why. The header is always
one row. What it shows is one pure decision, `main_window::header_fit(width,
metrics, frame)`; as room runs out it takes these steps in order:

1. **Glyphs.** The logo is hidden, the kind control shows glyphs only
   (`Segmented::icon_only`) and chips become icon-only. Always below 1100 px
   (`HEADER_COMPACT_BELOW`).
2. **Folded tools.** Transfers, notifications and Settings move to the top of
   the ⋯ menu. A dot on ⋯ and its accessible name report unread
   notifications and running transfers. Both panels then open from ⋯.
3. **Search button.** Search becomes a button that opens the field over the
   row, with a Close button. A non-empty search keeps the field open; leaving
   it empty closes it.
4. **Phone** (below 600 px). Page and kind are chips that open menus, and
   Close is the only window control drawn. If the row still doesn't fit
   (touch or TV targets beside the window's own buttons, or a filter count),
   the page chip becomes a glyph with its caret, the gaps shrink and the rule
   before Close goes. At 360 px every control stays inside the window in every
   frame and density.

Detail, Streams and Settings keep the global tools until phone width. Every control keeps
its accessible name in every form. There is no bottom bar.

### Form factors

One UI serves phone, tablet, laptop, desktop and TV sizes. Two independent
inputs decide the layout ([design system](design-system.md#layout-themelayout)):

- **Size decides structure.** Views follow the window's `SizeClass` or measured
  width, live, so every layout can be reached by resizing. The main window's
  minimum is 360×480 (`layout::main_window`).
- **Input decides sizes.** Settings › Appearance › **Input** (Mouse, Touch or
  TV) sets the density: targets, type, page insets and focus visibility. Mouse
  is the default. It is an explicit choice because a desktop OS cannot tell a
  TV from a monitor, and switching on the last input event would make the
  layout jump.
- At TV density focus is always visible, disabled controls can take focus (a
  remote cannot hover for the reason), and pages keep the overscan-safe inset.

Arrow keys do not yet move focus between regions of a page, and touch gestures
beyond tap and scroll are not designed; see
[input models](../proposals/responsive-and-android-support/input.md).

### Window frame

Main and Player windows ask for **client-side decorations**
(`window_frame::client_decorated`), and the header row becomes the title bar.
The `ui::blocks::window_frame` block owns all of it; views only place
`WindowFrame`, `DragRegion` and `WindowControls`.

| Frame (`FrameKind`) | When | Header |
| --- | --- | --- |
| `Native` | The platform kept server decorations | Unchanged, no controls (never a double title bar) |
| `Client(tiling)` | Linux, decorations granted | Drag region + Minimize, Maximize/Restore, Close; resize edges |
| `Caption` | Windows | Drag region + drawn caption buttons |
| `TrafficLights` | macOS | Native traffic lights (`appears_transparent`), leading inset `TRAFFIC_LIGHTS` |

- **Dragging.** Pressing empty header space and moving starts
  `start_window_move`; a double click runs `titlebar_double_click`; a right
  click opens `show_window_menu` (Linux). The drag layer sits behind the slot
  contents, and every control is occluded, so pressing a control never moves
  the window. The drag region has no a11y node and no tab stop.
- **Controls** always sit at the far right, filtered by `window_controls()`
  (the desktop's button layout is not followed), set apart from the app
  actions by a short vertical `separator` rule. They are quiet icon buttons
  with role Button and names Minimize, Maximize or Restore, and Close; Close
  hovers `err`. In the player they replace the close button.
- **Frame.** An untiled client frame is inset by `FRAME_INSET` (room for the
  `window_lift` shadow and the resize edges, with the matching cursors),
  rounded to `radius::PANEL` with a rim. Maximized, fullscreen or tiled edges
  are full-bleed. Full-bleed layers (canvas, player, settings) round
  with `rounded_to_frame`; the header takes the top corners
  (`header_corners`) and a page below it only the bottom ones
  (`page_corners`), so nothing under the header is rounded, and layout measures `content_size`, not the
  viewport, because the surface includes the inset.

### Discover

- Without titles in [Continue watching](#my-kinema), the app opens on Discover when
  TMDB is active, else on Browse. The first settings decide this once; later changes never move the user.
- **Rows, in order:** Top picks for you, up to three "Because you watched /
  started / saved X", Trending this week, and up to two "New in \<genre\>". How
  they are chosen is in [providers](providers.md#discover-feeds). A heading
  states the real reason.
- Each row is **one line** of as many posters as fit. **Show more** reveals the
  rest below it. There are no carousels. Cards, keyboard movement and artwork
  loading are those of grouped search.
- **Each row has its own state:** skeletons, an inline error with Retry, or
  titles. A row with nothing to show is dropped. If every row failed, the page
  shows one error.
- **MUST: cards stay put.** Answers only fill rows that were empty. The page is
  rebuilt when it is opened, or when everything has answered and the user has
  not scrolled or focused a card. A saved title therefore leaves at the next
  visit.
- **Not interested** in the card menu removes the card at once, with Undo in the
  toast. Elsewhere the menu of such a title offers **Show in Discover again**.
- Discover has no search. Typing opens Browse with that text.
- Without TMDB the page explains this and offers **Connect TMDB** and **Open
  Browse**. Without any activity it shows Trending and a hint.

### Browse grid

- **Cards are poster-only.** At rest a card shows a rating chip (top-left: the IMDb score with a filled gold star, or the TMDB
  score with a blue star when IMDb is unknown; the card's
  accessible name says which source, and the Rating sort uses the shown score), a
  Watchlist toggle (top-right) and a TV icon beside the rating on shows. Hover
  or focus lifts the card and reveals the title, facts, genres and two lines of
  synopsis over a scrim. The artwork never zooms.
- Poster width is S/M/L = 140/172/212. The gap is `GRID_GAP`, the inset is
  the horizontal `Metrics::page_inset` and the aspect is 2:3. Columns are
  `max(2, floor((W+g)/(P+g)))`.
- **All, Movies or Series** filters the grid; All is the default. All asks the
  provider for one page per kind and shows them alternating (movie, series, …),
  each in the provider's order, once both have answered. If one kind fails, the
  other's titles show with a toast and Retry. Only genres that both kinds have
  can be chosen under All.
- The grid is **virtualized by row** with 2 rows of overscan. Stable media keys
  own focus and selection, so a resize keeps the anchor title.
- **Infinite scroll** asks for the next page within 2 rows of the end. While it
  loads, skeleton cards complete the partial last row and fill 2 more rows in
  the same column geometry, so the scroll position and focus never jump.
  Skeletons are never selectable and never count toward artwork or paging
  thresholds. A failed page keeps the cards that already loaded and shows the
  **Couldn’t load all titles** toast with Retry.
- **Keyboard:** arrows move by cell or row, Home/End go to row edges, Ctrl/Cmd
  with Home/End go to the loaded edges, PageUp/PageDown move by viewport, Enter
  opens, and Menu opens the context menu. Typing printable characters focuses
  search.
- Each scope (Discover, Browse, My Kinema) keeps its own search, filters, sort, scroll and
  focus. They all use a fixed brand-wash backdrop, never one derived
  from artwork (see the [title backdrop proposal](../proposals/browse-backdrop.md)).

### Search

- A non-empty Browse query searches **both kinds**. The primary provider
  gets one request per kind, issued together on the catalog worker's per-kind
  search slots. Each kind is a **group** with its own generation, so a late
  answer for an old query, or for the other kind, is never applied.
- Results are shown grouped, **Movies then Series**, each under a header with
  its count. The kind control **filters the groups**: Movies or Series shows
  only that group, All shows both. Both kinds are always searched, so switching
  is instant and never re-runs the search.
- **Each group has its own state** (`kinema_core::search_groups`): skeleton
  row while loading, an inline error with Retry on a service failure, a quiet
  "No series match" line on an empty answer, and its titles otherwise. A
  failure is never shown as empty, and one group's failure never hides the
  other's results. Only when all shown groups agree does the page collapse to one
  state: one empty state with **Clear search**, or one error with Retry.
- **Paging is per group and explicit.** The first page of each kind loads;
  **Show more** fetches the next one when the provider has more (TMDB). Cinemeta
  search has one page. A failed further page keeps the loaded titles and
  offers Retry in place. Search has no infinite scroll.
- Sort applies within each group. The grouped page is not virtualized (it is
  bounded by the loaded pages); artwork and card enrichment still follow only
  the rows on screen. Keyboard movement crosses groups row by row.

### Detail

- A single scrolling page with a 2400 px maximum frame and the shared page inset.
  The hero starts right under the header with the page inset above it; its
  poster and story column are top-aligned and its height follows its content,
  with the backdrop behind it (no empty band above the title). Titles of up
  to 24 characters are `Hero` capitals; longer ones step down to `Display`,
  past 60 to `Headline`, and wrap (`layout::hero_title_role`); narrow windows
  start at `Display` and phones use `Headline`.
  The hero holds the poster and, in one left-aligned story column: title, meta
  line, a key-facts row (ratings, status, network, air dates; wraps when
  narrow), tagline, overview and actions. Nothing sits in a right-hand panel.
  It is followed by a borderless **Details** block, a cast grid and similar
  titles. Carousels are not used.
- **The hero adapts** (`detail::layout::hero_arrangement`). On a phone the
  poster sits beside the overline, title and meta line only; facts, story and
  actions run the full width below, the primary action fills its row, and Copy
  title joins the action row. In short windows and at TV density the actions
  come right after the meta line and the overview is shorter, so the primary
  action shows without scrolling.
- **Details** are caption-over-value columns that wrap with the width (no
  cards or group titles). They list only facts the hero does not already show:
  movies show writers, studios and countries; series show creators, writers,
  studios, countries, episode length and language. Empty facts are dropped,
  and an empty block is not rendered.
- **Series order:** hero → Episodes (season tabs, or wrapping season tiles
  with progress for long series, a next-up highlight, and **Continue S1 E3**
  in the hero) → About → Cast → Similar.
- **Only the episode rows near the viewport are built** (`WindowedRows`),
  because a season can hold hundreds of episodes. Tab still visits every
  episode in order from any scroll position.
- **Season header:** the season tabs' labels and lamp underline sit on the
  content's left edge (the tab padding hangs into the gutter). Under them
  the season overview across the full content width, clamped to two lines;
  **More/Less shows only when the text really wraps past two lines**
  (measured with `typography::wrapped_lines` at the content width). Then one
  action row: on the left the same watched toggle as the hero (**Mark
  watched** / **Watched**) and **IMDb** (the season's IMDb episode list; not for
  Specials or titles without an IMDb id); on the right the meta line
  (`2014–2015 · 16 episodes · 3 of 16 watched`). On narrow widths the meta
  line wraps below the buttons.
- The hero has **one primary action**: **Play**, **Resume** (movie) /
  **Resume S1 E3**, **Continue S1 E3** or **Episodes**. A saved position is
  written in the overline (`Movie · Stopped at 24:18`) and the accessible
  name (`Resume from 24:18`), never in the label. Watchlist, Favorites, watched and other
  actions are secondary buttons from the same family.
- Detail actions are **the same from every entry point** (Discover, Browse, My Kinema,
  search, recommendations). Only the Back target differs.
- **Saved (Local) titles show the same sections as Browse.** The saved
  canonical record keeps no cast or crew, so Detail fills its gaps (cast, crew,
  certification, backdrop, Cinemeta episodes) from the provider details the
  route already fetched for the title's stored IMDb/TMDB identity and kind,
  never by name. Saved values win; a failed fetch leaves the saved facts.
  Similar titles use the stored TMDB id while TMDB is usable.
- **Continue and Resume play without the stream list** when Kinema remembers
  what you watched (see [playback](playback.md#choosing-the-neighbours-stream)):
  progress and failures show in an inline play panel below the hero: a bounded
  card (not full width) titled with the episode ("Resuming S1 E3 · Name"),
  **Choose stream** in its header, and the steps beside a natural-width Cancel.
  `PlaySession::inline` gives this row layout; the Streams inspector keeps the
  stacked full-width one. The hero has the same **Choose stream** button beside
  Continue, and episode menus offer **Play** and **Choose stream**. Clicking an
  episode card still opens its stream list. A stream picked from the list is
  remembered like any other.
- Enrichment arrives asynchronously, is checked by generation, and never moves
  focus.
- **Refresh reloads the whole page** (`Detail::refresh`, used by the hero
  **Refresh**, the header menu's Refresh and every metadata/episodes
  **Retry**, so they cannot drift). Provider data bypasses cache freshness:
  title details (with cast and credits), the open season's episodes (TMDB
  and Local), page 1 of similar titles and, on the Streams page, the stream
  list. Personal state is re-read from storage: collections, watched
  state, show and season tallies, the open season's episode marks and saved
  progress, plus a Local title's saved projection. Artwork misses are
  retried. Each loader cancels its obsolete request and rejects late replies
  by generation; what is shown stays until its replacement lands. A failure
  is reported (a toast beside the last good provider data, or a Failed
  personal toggle), never shown as empty or as success. A bulk season change whose snapshot read the reload
  abandoned is asked again. The Refresh button is busy while any of these
  loads is in flight (`Detail::refresh_busy`).

### Streams

- A separate route reached from Detail with the `COLUMN` slide. Esc or Back
  returns to Detail with focus restored.
- When the list is opened for a remembered release (no stream to play
  directly) or for a player window's Next/Previous, it is ordered by closeness
  to that release, says "Closest matches first", marks the top rows **Best
  match** / **Close match**, and selects the first. Sort preferences do not apply
  while it is ranked. Back or Esc from a player window's list returns that
  window's control to Enabled; picking a stream there plays into that window.
- **Short windows** (`detail`/`streams` layout tokens) spend their height on
  the list. Below 600 px high the hero is one line and the play dock sits under
  the list instead of floating over it. Below 480 px high the title and filter
  row scroll away with the list, and quality moves into Filters.
- **Layout.** A compact hero, then one filter row: **filters on the left**
  (quality tabs with counts, the **Filters** popover, the active filters as
  removable chips, and Clear when there are several), **the count and Sort on
  the right** ("57 of 231 streams", or "231 streams · Torrentio" unfiltered).
  The list and the inspector start on the same line under it. Below a
  720 px frame (`thresholds::STREAMS_QUALITY_TABS_MIN_FRAME`) quality moves into
  Filters as its first section and shows as a chip when set. The list is a
  column of `StreamCard`s. Each card has a quality plate, a source · codec
  headline with audio, language and cam/pack chips (and an "N episodes" chip
  when the indexer's file holds several episodes, which the inspector explains
  as "Episodes 23–24 in one file", playback starting at the first), the
  release name (in the
  UI face, not mono), an account badge, size, and a health meter. The selected
  card is raised and its **quality plate is lit** (the lamp), with no side
  marker. Scroll columns keep `controls::SCROLLBAR_LANE` so the thumb never
  touches a card.
- **Inspector**, top to bottom: what the release is (plate, source · codec;
  range, audio and named languages), why it is suggested, three fact tiles
  (Size with bitrate, Seeders with the health word, and the account: "In
  account" / "Not in account" / "Checking…"), the release name with Copy and
  "Found on <provider> · tracker · Group", Show file, then the play footer:
  Play/Resume and one line "with <service> · in <player>" (a service switch
  appears above Play only with two accounts). Nothing repeats the title.
- **Facts come from one parser**, `kinema_core::release::ReleaseFacts`. A fact
  the release name doesn't state stays unknown and shows as unknown (an em
  dash, "size unknown", "seeders unknown"). A filter never matches an unknown
  fact, and a size cap hides unknown sizes. Bitrate shows only when the runtime
  is known. The health meter pairs its bars with a word (Healthy, Fair, Few
  seeders, No seeders), never colour alone.
- **Account presence is not a cache or readiness check.** The badge says
  "In <service>", "Checking" or nothing. It never says "cached" or "instant".
- **Suggested is the default sort.** Under Suggested only, a **Suggested** pin
  heads the list with its reasons (`kinema_core::stream_choice::suggest`: in an
  account, healthy, quality, source, range). Cams, packs when episode releases
  exist, and dead releases outside an account are never suggested. A ranked
  list shows no pin.
- **Filters popover**, by weight: Quality (narrow frames only), **Source**
  (provider with counts and refresh), **Show** (the switches that decide what
  can play: "Only releases in <service>", with how many are in the account and
  "Not a readiness check"; "Hide season packs" for episodes), Name, Size, then
  three folds — **Picture** (codec, dynamic range), **Sound** and
  **Language** — each showing its selection ("HEVC", "Any · 9 named") while
  folded. Languages are only those named in the loaded releases, most common
  first, six shown and the rest behind "Show all"; a release that names none is
  unknown, never "not that language". At touch phone size the popover is a
  bottom sheet.
- **Remembered vs per visit.** Provider, quality, sort, the account filter and the
  Filters facets (range, codec, audio, size cap, hide packs) are remembered in
  settings ([data](data.md#settings-file)). The name search and language last
  for one visit.
- **States**, each honest: loading skeleton cards; account check pending
  (badges say "Checking"); ranked closest matches; empty after filters with
  **Clear filters** / **Show all**; nothing found, offering the other provider
  with its count; failure with **Retry**.
- **Keyboard and a11y.** The list is one tab stop (the selected card); arrows
  move the selection, and Tab reaches the inspector and Filters. Each card's
  accessible name summarizes its facts. Copying the release name copies the
  name only, never links or credentials.
- **Cost and first view.** Facts are parsed once per list generation and
  cached. The list first shows **only the cards that fit** above "Show more"
  (no scrollbar on arrival), measured from the last frame's card bounds and
  extrapolated by the card pitch (`streams_page::cards_that_fit`; it settles
  within two frames and follows resizes). "Show N more" then adds
  `layout::streams::CARDS_PAGE` cards and the list scrolls; arrows past the
  last drawn card extend it the same way. Changing a filter, quality or sort
  goes back to what fits.
- **Single-click selects. Double-click, Enter, the card's play disc (pointer density only) or the
  Play button prepares inline.** There is no modal Play sheet. A frame ≥ 1040 px gets a side
  inspector with the play controls, and narrower windows get a bottom play dock.
  Starting another stream, or leaving the page, cancels the preparation.

### Transfers, Settings, quit

- The **Transfers popover** lists sessions and the cache line. Copy is truthful:
  "Launch requested", never "Playing". Stop releases the session and does not
  kill the player. Cleanup reports freed and protected bytes. At TV density
  selecting a session row plays it again, because a remote has no secondary
  click.
- **Settings covers the current page** (`main_window/settings.rs`). The route
  underneath stays mounted, so leaving returns to the same page with its scroll
  and focus.
  - **Back** and Esc close one thing at a time: an open menu or connect panel,
    then on phones the section (back to the list), then Settings.
  - A request from the tray or a player brings the main window forward. The
    player the user is in leaves full screen and keeps playing; a full-screen
    player elsewhere is left alone.
  - Opening a title, a stream list or search (`Ctrl+K`) leaves Settings. A
    half-typed token is dropped; a save already sent still completes.
  - Type-to-search and Refresh do nothing while it is open. It does not open
    over the welcome page or a sheet (collection name, quit).
- The **Settings page** has a sidebar with an icon per section, grouped by what
  the user wants to do: Streaming (default), Catalog, Playback, Subtitles,
  Storage, Appearance and About. At phone width the sidebar is a full-width list
  with a summary under each name, and a section opens full width, with its name
  in the header. Opened from the menu it shows Streaming (the list on phones); a
  destination (`SettingsDestination`) opens its section and focuses its row.
  At TV density Right moves from the sidebar into the page and Left back, Up
  and Down walk its controls, and the page scrolls to the focused one; long
  static content (About, open Player shortcuts) scrolls with the arrow keys.
- **Rows** (`settings/rows.rs`). A row is a name, one short line of help, a
  status (dot + words) and at most one action.
  - The help line is **always visible**, because touch and TV have no hover. A
    tooltip or ⓘ may add detail, never something the user needs. The help is also
    the accessible description.
  - At phone width the status words move under the help; they are never only a
    dot. Wide controls move under the text.
  - Only the status dot is coloured, except error text. Problems show as a banner
    (what is wrong, what it means, at most one action) at the top of the section
    that can fix them, with a warn or error dot on its entry
    (`SettingsView::attention`). There is no "all fine" message.
  - One plain line under the headline says what the section is for. No "GiB",
    "PATH" or implementation words in the copy.
- **Streaming:** Real-Debrid and AllDebrid, and "Find streams with" (segmented
  Torrentio | Peerflix). The debrid in use (`Settings::debrid`) has an **In use**
  tag. While none is connected the banner is "Finish setup: connect a debrid
  account"; it names no service, because the choice is the user's.
- **Catalog:** Cinemeta (`Ready`), TMDB, "Main catalog" (segmented Cinemeta |
  TMDB; it puts the choice first in the metadata priority and shows the effective
  primary; TMDB is disabled until a token is saved) and Personal picks.
- **Playback:** player cards Kinema, mpv, VLC and Other with a status
  (`Ready`, `Found`, `Not found`, `Choose…`; Kinema says `Needs libmpv` when
  libmpv does not load). A line under the cards says what the chosen player does
  or still needs. Other opens the native file picker and stores the program as
  the custom player (rules in
  [playback](playback.md#external-players); a macOS `.app` bundle stores the
  program inside it). The refresh button looks for players and libmpv again.
  **Player shortcuts** opens the keycap reference in its row.
- **Subtitles:** the languages, then OpenSubtitles. Languages are ordered rows
  (grip, rank, name, **Move up**, remove): the button works with touch and a
  remote; dragging, Alt+Up/Down on a focused row and the context menu also move
  a row. The last one cannot be removed; **Add language** offers only unchosen
  languages.
- **Storage:** a usage card (`8.0 of 20 GB`, a meter of downloaded and
  reserved space, Clean up), Limit presets 10/20/50/100 GB plus Custom (a GB
  field applied on Enter or blur), the media Folder with **Open** (the
  platform opener, no shell), and **Export my data**: a native save prompt,
  then the outcome in the row and as a toast; see
  [data](data.md#portability-export). An unreadable total says so; it is
  never shown as an empty cache.
- **Appearance:** Theme (Dark, Light, System), Poster size, [Input](#form-factors)
  and Reduce animations; with it off, motion follows the OS, and its help says
  what the OS currently asks for. All apply live.
- **About:** the mark, version and OS with **Copy**, Setup guide › **Run
  again** (reopens the [first-run page](#first-run)), Licenses and the TMDB
  attribution line with its logo.
- **Service rows** (`settings/services.rs`) are the same in every section.
  - Logos are the full-colour marks in `assets/logos/` drawn with `img(..)`, used
    only to identify the service. OpenSubtitles' mark is white, so it is drawn in
    the theme's ink to show on Light too.
  - **Status** comes from keyring presence (the coordinator's snapshots; for
    OpenSubtitles this view's on-demand read) and the coordinator's cached
    `CredentialCheck` (`services::service_state`): `Ready` (Cinemeta), the
    account text when verified (`tlm · Premium to Mar 2027`, `tlm · 18
    downloads left today`) else `Connected`, `Checking` (spinner), `Not
    checked` (warn), `Token rejected` / `Sign-in rejected` (error, red text),
    `Couldn't reach <service>` (warn), `Check failed` (warn), `Not connected`,
    `Unavailable` (keyring). Never `Connected` for a key that was not verified.
    OpenSubtitles is one row: the key decides connected; a saved login's check
    (which proves the key) speaks for it unless the key was refused.
  - Present credentials are checked when a section with services (or the welcome)
    shows, through `check_credential(target, false)`: at most once per
    credential generation. **⋯ › Check again** forces it.
  - **Action:** not connected → **Connect**; rejected → **Fix** (primary);
    keyring unavailable → none; otherwise **⋯** with `Use for streams` (debrid
    not in use), `Check again`, `Replace <token>`, `Sign out` (OpenSubtitles
    login), `Get <token> ↗` (the provider's key page), `Disconnect`
    (destructive; OpenSubtitles removes the login too).
  - **Connect panel** under the row (the row is raised while open, its action
    hidden): three numbered steps (a link to the provider's key page, copy,
    paste), a masked field, **Connect** (`SaveCredential { verify: true }`, status
    `Checking`) and Cancel. OpenSubtitles adds optional username and password; the
    key is saved first, then the login. A refused paste shows one error line under
    the field and keeps it (nothing is stored). When the service could not be asked,
    the line says so, Connect becomes **Try again** and **Save without checking**
    (`verify: false`, status `Not checked`) appears. Fields clear only when the save
    succeeds; Cancel, another row or another welcome step drops what was typed.
    After a save, focus goes to the row's action.
  - **Banner**, one at a time per section: keyring unavailable (error, how to fix
    it, **Check again** forces every check), a rejected token (error,
    "<Service> rejected its token", **Fix**), no debrid connected (warn).
- Lab scenes: `settings-streaming` (all set), `-streaming-fresh`,
  `-streaming-rejected`, `-streaming-keyring`, `-streaming-connect`,
  `-streaming-connect-error`, `-streaming-phone`, `settings-catalog`,
  `-catalog-fresh`, `settings-playback`, `-playback-custom`,
  `-playback-shortcuts`, `settings-subtitles`, `-subtitles-connect`,
  `settings-storage`, `settings-appearance`, `settings-about`,
  `settings-list-phone`.
- The **player window** shrinks to 360×240 with one timeline row and one
  control row. Controls that do not fit fold into a **More** menu, least
  needed first (`player::responsive`, pure and tested); play and both skips
  always show. Volume joins More when its slider has no room.
- The player's **subtitle search sheet** (subtitle menu → **Search online**) is a
  `Sheet` over the video: language filter, optional title field, ranked results
  with badges, the remaining allowance, and one distinct state per outcome
  (searching, empty, failed, offline, rate limited, limit reached, key or
  sign-in problems with **Open Settings**). Rules live in
  [playback](playback.md#online-search). Lab scenes: `player-search`,
  `player-search-loading`, `-empty`, `-quota`, `-no-key`, `-key`, `-text`.
- The **quit sheet** appears only when sessions or launches are active. Cancel is
  focused first, and Esc cancels.
- Whether libmpv loads (the Kinema card) and the media folder (Storage) are
  resolved on the background executor when the view opens, and again from the
  Playback refresh button.

### Incompatible data at startup

- When the [startup check](data.md#incompatible-data) finds data this build
  cannot use, a window of its own (`views/data_cleanup.rs`, 640×600, the app's
  frame) opens **instead of** the main window; `controllers::startup` runs the
  check and the deletion. With nothing found the main window opens directly.
- It names the problem ("Kinema can't use some existing data"), then one group
  per reason with a heading, one plain sentence and every item (a path, or
  what a keyring entry is) in mono. A catalog on the list adds a warning alert
  that the collections, watch history and resume progress will be deleted; an old
  KWallet folder adds that KWallet may ask for the wallet password.
- Only two actions: **Exit** (first focus; also Esc and the window's close
  button; changes nothing) and **Delete and continue** (destructive). While it
  deletes, both are blocked and Delete shows its spinner. Items left behind are
  marked **Not deleted**, an error alert explains, and the action becomes
  **Try again**. On success the main window opens and the dialog closes.
- Accessibility: a `Dialog` named by the headline; each group is a named
  `Group` and each item a `Label` whose value is its text.
- Lab scenes: `data-cleanup` (C++ app files and sign-ins), `-newer` (a newer
  catalog and unreadable settings, with the warning), `-failed`.

### First run

- The **welcome page** (`settings/welcome.rs`) replaces the main window's header
  and page. It asks one required question and then only what the answer needs:
  1. **Choose:** "How do you want to watch?" Real-Debrid, AllDebrid or just
     browse. A service that is already connected is not asked for again.
  2. **Connect:** the connect panel for that service, which becomes the one in
     use. **Do this later** goes to the extras.
  3. **Player:** only after connecting, and only when the chosen player cannot
     start: what is missing, the player cards and **Check again**.
  4. **Extras:** TMDB (with its notice) and the subtitle language; both optional.
- "You're ready to watch" shows only when the account in use was verified and
  the player can start. Otherwise the title is "Ready to browse".
- The column is **centred in the window both ways**, with centred headings and
  left-aligned rows; content taller than the window scrolls from the top.
- The storage limit is not asked; the default stays and Storage explains it.
- **One implementation.** The page is a `SettingsView` in welcome mode and uses
  the Settings pieces and actions, so keys still go only to the OS keyring. Do
  not add wizard-only credential or settings logic.
- It opens **by itself only on a fresh install**: on the first settings
  snapshot of a start, while `welcome` in `settings.toml` is `pending`. Only a
  missing settings file starts pending. An existing file without the key
  predates the welcome and counts as already set up (`completed`), so existing
  users never see it unasked. Settings saved before the page closes keep it
  `pending`. **Start browsing** stores `completed`, **Skip setup** stores
  `skipped`; after that it opens only from Settings › About › Setup guide ›
  **Run again**. The state lives in the TOML settings, never in SQLite.
- Start browsing leaves for the titles, and stays with the error when the save
  cannot be submitted. Skip always closes and returns to the page underneath.
- Back and Esc close an open extra, then return to the question; on the question
  they do nothing, so setup is never skipped by accident. Changing step drops a
  half-typed secret and focuses the step's main control. Up and Down walk the
  controls, because a remote has no Tab.
- When the keyring is unavailable, Connect says so and offers **Check again**
  instead of the field.
- While it is open, search, open-file, transfers and type-to-search do nothing.
- Lab scenes: `welcome-choose`, `-connect`, `-connect-error`,
  `-connect-keyring`, `-player`, `-extras`, `-extras-browse`.

## State presentation

Every collection and personal-state surface tells these states apart:

| State | Presentation |
| --- | --- |
| Loading (first) | Skeleton cards appear after `SKELETON_DELAY`. They pulse, and are static under reduced motion |
| Empty success | A centered state block that names the reason and offers a fix action (Clear search, Open Browse) |
| Failure | ⚠ plus the service and reason, with Retry. **MUST never show as "no results"** |
| Missing credential | 🔑 plus "Open Settings" |
| Stale | Saved content stays visible, and a sticky Warning toast names the failure with Retry |
| Personal state unknown | The controls are disabled, never shown as unsaved or unwatched |

Show a rating only when it is known. Show `0.0` when the known value is zero.
Show an unknown duration as `—`.

### Toasts

Outcomes and page conditions never sit inline in the layout. They are toasts
in one region per window, at the **top-right just below the header** (never
over it), aligned with the header's right edge, newest on top.

- **Label and description.** Every toast has a short label naming what
  happened ("Added to Watchlist", "Playback problem", "Couldn’t save change")
  and a description with the specifics (the title, the reason). Global notices
  carry a topic that supplies the label and tone; the personal-state notice
  carries its own label.
- **Derived, not pushed.** The main window builds the toasts that should exist
  now from state, every render: the global notice, the personal-state notice,
  the Transfers cleanup result and the current route's conditions. A condition
  that clears removes its toast.
- **What is a toast:** results of an action (saved, removed with Undo, a write
  failed with Retry, cleanup finished or failed), app notices (playback or file
  chooser failed), and conditions of the page (stale results, title details or
  Saved state unavailable, streams not available for a title).
- **One place per failure.** A failure the screen already shows (stream
  preparation or play in the play panel, cleanup in its own toast) never also
  becomes the global notice.
- **What stays inline:** loading skeletons, empty and full-failure state blocks
  (no content to keep, so the block *is* the page), confirmations that ask
  before acting (clear progress, stop serving), the play preparation panel, and
  the player dock's status. Settings shows errors per field.
- **Lifetime:** confirmations close after `TOAST_TIMEOUT` (5 s), or
  `TOAST_ACTION_TIMEOUT` (10 s) when they offer Undo. Failures and conditions
  are sticky. Hover pauses every timer. The close button is always there.
- **Identity:** one toast per slot key; changed text is a new occurrence. A
  closed condition stays closed while it persists and shows again when it
  comes back.
- At most three are visible.
- **Notification panel.** Every toast occurrence is also logged, so it can be
  read after the toast is gone. The header **bell** opens the log (newest
  first, with tone icon, text and age) and shows an unread-count badge (`9+`
  above nine). An entry is read once the user closes its toast, uses its
  action or opens the panel; a toast that expires stays unread. Opening the
  panel marks all read, and entries that were unread keep a "New" marker while
  it is open. Entries carry no actions (Retry or Undo belong to the live
  toast). The log keeps the newest 50 entries for this session only; it is not
  persisted. **Clear all** empties it.
- A failure toast **never replaces** the honest state: unknown personal state
  still disables its controls, and a collection that failed with nothing saved
  still shows its inline failure block.
- **Native notifications** are a fallback, not a second channel. Only an
  allowlist reaches the OS notification center: a download (acquisition) that
  stopped with a terminal failure, and critical media-storage errors (cache or
  disk full, write failure). Both are derived from the same `MediaFailed`
  event that sets the Transfers row error, and one is sent **only while Main is
  hidden to the tray** (a minimized window does not count), so an event is
  never reported twice. Alerts pending when Main is shown again are dropped.
  The policy is pure (`kinema_core::notifications`): a burst settles for 1.5 s
  and becomes one summary ("3 downloads failed"; a storage problem takes
  priority), and at most one alert is sent per minute, with later events
  coalesced into the next. Text is fixed copy plus, at most, the title name,
  cleaned and shortened; text that looks like a URL or path is replaced by
  generic copy. Never put URLs, paths, file names, tokens or provider errors
  in a notification. Activating an alert opens Main on Transfers. There is no
  "do not disturb" setting; new events join the allowlist only when the user
  cannot otherwise learn about a terminal problem while Main is hidden.

## My Kinema

**Browse** shows provider catalogs. **My Kinema** shows the user's
[collections](data.md#personal-records) and the [shelves](data.md#shelves-and-order)
derived from what they watched. It does not list downloaded files, and episodes
cannot be collected on their own.

- **Tabs:** Overview, All, Watchlist, Favorites, the user's own collections, and
  **New collection**. There is no manual ordering of titles.
- **Overview** has one line of posters per shelf, and **See all** opens a shelf's
  grid when it holds more. **All** lists every title in a collection or in the
  history, so none can be lost.
- **Grids** filter by kind, title substring and status
  (Any/Unwatched/In progress/Watched) and sort by the shelf's own order,
  *Suggested* or *Recent activity*, or by Last watched, Recently added, Title or
  Newest. Queries are local, apply filters before pagination, and never fetch a
  whole show.
- **Continue watching cards** show the episode, the time left and a progress bar.
  The card opens Detail, and its play button (or **Resume** / **Play next** in the
  menu) opens Detail and starts its primary action. **Remove from Continue
  watching** is a × on hover or focus, a menu entry and the Delete key. Caught up
  cards show when the next episode airs.
- **Updates are event-driven.** The page is read when it opens, after a personal
  write commits and when a run ends, never on progress checkpoints. One request
  is in flight, and one repeat covers everything that changed meanwhile.
- **MUST: cards stay put.** While the page is scrolled or focused, an answer moves
  only the titles the user acted on. A new visit or the end of a run shows the
  page as it is.
- **The app opens on My Kinema when Continue watching has titles**, else as
  [Discover](#discover) says. One local query decides (`begin_landing`). Without
  an answer within 400 ms, or once the user has gone somewhere, a late answer
  changes nothing.
- **Placement:** posters have an always-visible top-right bookmark, which adds
  to the **Watchlist** in one click. The hero has the Watchlist toggle, a heart
  for **Favorites** and a collections picker; a movie also has the watched
  toggle. The card menu offers every collection.
  Episode stills have a top-right watched toggle. The series hero uses a
  tri-state `WatchedToggle` labelled **Mark watched** / **Watched**, with
  the progress as a quiet caption at the end of the action row, after the
  icon buttons ("3 of 12 watched"), because it is not a control. The season
  header uses the same toggle at the small size (named "Mark Season 1 as
  watched" / "Watched. Mark Season 1 as unwatched") and writes its progress
  in the meta line ("3 of 8 watched"). **Every watch glyph shows the current
  state** (empty circle = not watched, arc = partly, check = watched), never
  the result of the click; the verb says what the click does. Both apply
  immediately. Tooltips and accessible names describe the *next* action.
- **Child controls never bubble** into card, Detail, Streams or playback
  navigation.
- One global personal-state [toast](#toasts) confirms changes. A removal offers
  **Undo**, and a failed write offers **Retry** while leaving the state unchanged.
  When a filter removes the focused card, focus moves to the next card, then
  the previous one, then the empty-state action.

## Interaction and accessibility

- **Selection and focus are independent.** Selected means the `selection` fill
  plus a marker. Focus is the ring, shown only when focus-visible.
- **Only one menu can be open at a time.** A menu opened with the pointer starts
  with nothing highlighted. A menu opened with the keyboard highlights the first
  enabled row. If any row has a leading icon, every row gets one.
- **Action labels are short and meaningful, and never end in "…".** Name the
  action in a word or two (**Add file**, **Search online**, **Mark watched**)
  and let the surrounding menu, panel or section supply the context; the
  accessible name and tooltip carry the full wording ("Mark Season 1 as
  watched"). Counts and timestamps are never part of a label: they go in a
  quiet caption, a meta line or the overline. Detail takes every action word
  from one module (`views/detail/labels.rs`): **Play**, **Resume**,
  **Continue S1 E3**, **Episodes**, **Choose stream**, **Mark watched** /
  **Mark unwatched** / **Watched**, **Add to Watchlist** / **In Watchlist**.
  The Browse poster menu takes its watched words from the same module. A failed
  watched toggle reads **Unavailable**; the reason is its tooltip and
  accessible name. A control's accessible name says its action once (the
  toggle's word is not repeated before its full wording).
  Status text such as "Loading…" keeps its ellipsis.
- **Context menus** exist on cards, episodes, streams, transfer rows and text
  inputs. Copied values never include credentials or debrid links.
- **Never shrink text to fit.** Wrap it, clamp it with `clamp_lines`, or
  scroll.
- Every component meets the
  [accessibility checklist](design-system.md#accessibility-checklist).

## Imagery

- Fetch, decode and blur artwork off the render path, as described in
  [data](data.md#artwork-cache).
- `Thumb` has four states: Ready, Loading{fallback}, Fallback and Missing.
- **Fallback chains:** episode still → season backdrop → series backdrop →
  season poster. Season poster → series poster.
- Detail uses artwork-derived tints (`palette.tinted(..)`). Brand, focus and primary
  actions are never recolored.
- Images get rounded corners with `img().rounded(radius::LG)`. GPUI clips
  containers only as rectangles.

## Rendering performance

- **No I/O or decode during render**, and no work proportional to the whole
  catalog per frame.
- Derive view models **once per coordinator revision** and reuse them while
  scrolling. Never cache GPUI elements themselves. Keep invalidation
  conservative, because a stale UI is worse than an extra render.
- Virtualize long collections. Do not trade away keyboard focus or tab stops for
  virtualization. A list that owns its scroller uses GPUI's `uniform_list`;
  equal-height rows inside a page that scrolls as a whole use
  [`WindowedRows`](design-system.md#layout-primitives-uiprimitiveslayout), which
  keeps both ends and the focused row built.
- **Notify only when a shown value changed.** The coordinator is observed by
  every window, so each notification redraws them. Media telemetry arrives
  every second and is dropped when it repeats what is shown (the smoothed
  transfer speed counts, because it keeps falling after bytes stop).
- **Mutating the coordinator must notify.** Browse rebuilds its cells only
  after a coordinator notification or when its own inputs change, not on every
  scroll or hover frame.
- **Cached views** (`Entity::cached(style)`) skip render, layout, prepaint and
  paint while nothing they read changed. Vendored patch 0015 makes them safe
  for accessibility: a reused view keeps its nodes, focus and actions. Rules:
  the style must give the view a definite size (it is laid out without its
  content); notify the cached entity itself when its content changes, never
  only its parent; and keep `.id(..)`/`.role(..)` on its controls as usual.
  Cover each newly cached view with a `ui-probe-test` that reads
  `VisualTestContext::a11y_tree()` across a reused frame (see
  `ui/cached_view_a11y_tests.rs`).
- Target budgets (p95 frame ≤ 16.7 ms, input ≤ 100 ms) are goals. They have not
  been measured. See [performance budgets](../proposals/performance-budgets.md).

## Change risk

- **Low: layouts, screen composition and copy.** Change them freely.
- **Medium: navigation and focus restoration, and state presentation.** Users
  rely on Back and on errors being honest.
