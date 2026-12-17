# Settings redesign

Status: approved mockup, being built. Mockup: `design-language/settings.html` (open in a browser;
`?st=fresh|ready|problem|keyring&sz=phone&p=services|playback|storage|appearance|keys|about`).
When this ships, move the lasting rules into `docs/architecture/ui.md` (Settings, First run) and
`docs/architecture/providers.md` (credentials), then delete this file.

## Principles

- **Quiet.** A row is a name, a status and at most one action. No page intros, no group
  captions, no second description lines. Explanations live in tooltips on the name or a
  small ⓘ, and the same text is the element's accessible description.
- **Problems only.** A banner appears at the top of Services only when something needs the
  user (no debrid connected, a token rejected, keyring unavailable); the sidebar shows a dot
  (warn or error colour) on Services when it does. No "everything is fine" card.
- **Aligned grid.** Service rows share one grid: 32 px logo slot, fixed-width name column
  (name plus an "In use" tag), status column (dot + text, starts at the same x in every row),
  then the action flush right (⋯, Connect or Fix). Setting rows inside the same list put a
  16–20 px icon in the logo slot so all names line up; their control spans status + action.
  Only the status dot is coloured, except problem text (rejected) which uses the error colour.

## Sections (sidebar, with icons)

Services · Playback · Storage · Appearance · Shortcuts · About. **General is removed**:
Run setup moves to About, Export library to Storage, the "startup collection" placeholder is
dropped. Phone width: the sidebar becomes a list and a section opens full width with Back.

## Services

Groups (uppercase labels): **Titles** (Cinemeta "Ready"; TMDB; "Search with" segmented
Cinemeta | TMDB, TMDB disabled with a tooltip until connected), **Streams** ("Source"
segmented Torrentio | Peerflix; Real-Debrid; AllDebrid), **Subtitles** (OpenSubtitles).

- Status words: `Ready` (built in), account text when verified (e.g. `tlm · Premium to Mar
  2027`, `tlm · 18 downloads left today`) else `Connected`, `Checking`, `Not checked`
  (saved without checking), `Token rejected` (error), `Couldn't reach <service>` (warn),
  `Not connected`, `Unavailable` (keyring).
- Present credentials are checked when Services opens, at most once per process per
  credential generation (cached; ⋯ › Check again forces it). Status never claims
  "Connected" for a key that was not verified.
- Actions: not connected → **Connect**; rejected → **Fix** (primary); otherwise **⋯** with
  `Use for streams` (debrid not in use), `Check again`, `Replace <token>`, `Sign out`
  (OpenSubtitles login), `Get <token> ↗`, `Disconnect` (destructive).
- **Connect** expands the row in place: a masked paste field, `Get token ↗` (opens the
  provider's key page), **Connect** (verifies the pasted key first; a rejected key is never
  stored and shows one error line; if the service can't be reached, say so and keep the
  field), **Save without checking** (stores as is, status `Not checked`), Cancel.
  OpenSubtitles adds optional username + password fields.
- Debrid in use: a tag beside the name; the first connected debrid becomes in use
  automatically; `Use for streams` switches it. No radios.
- Logos: official marks in `assets/logos/` (TMDB square, OpenSubtitles mark in white,
  Stremio mark for Cinemeta, Real-Debrid and AllDebrid traced from their app icons). Used
  only to identify the service. TMDB attribution stays in About.

## Playback

Player: four choice cards (Kinema, mpv, VLC, Other) with a status dot+word (`Ready`, `Found`,
`Not found`, `Choose…`); details (path, what it is) in the card tooltip. Other opens a native
file picker. Subtitle languages: ordered list rows (grip, rank, name, remove), drag to reorder
plus keyboard/screen-reader move up/down, `+ Add language`.

## Storage

Usage card: big number `14.0 of 20 GB`, a meter (finished vs in use), one legend line,
`Clean up 6.0 GB`. Rows: Limit (presets 10/20/50/100 GB + Custom), Folder (path + Open).
Library group: Export library (Export…).

## Appearance, Shortcuts, About

Theme choice cards with previews (Dark, Light, System); poster size segmented with a live
preview strip; Reduce animations switch (OS state in its tooltip). Shortcuts: keycap cards
per group, intro in an ⓘ. About: logo, version, Copy; Setup guide (Run again); Licenses;
TMDB attribution line.
