# Data and caching

All durable app data lives in one SQLite database, `catalog.sqlite3`. It holds a
normalized, provider-independent catalog, saved provider page membership, indexer
snapshots and personal records. Artwork and media live in separate bounded file
caches.

## Locations

`AppPaths::resolve` (`paths.rs`) is the only place that chooses directories.
Debug builds (`debug_assertions`) put `data`, `config` and `cache` in `./data/`
relative to the working directory (gitignored; run from the repo root) and logs
in `./data/logs`. Release builds follow each OS's convention, keyed to the app
ID `dev.tlmtech.kinema`:

| | Linux (XDG) | Windows | macOS |
| --- | --- | --- | --- |
| `config` (`settings.toml`) | `$XDG_CONFIG_HOME/kinema` | `%LOCALAPPDATA%\TLMTech\Kinema\config` | `~/Library/Application Support/dev.tlmtech.kinema` |
| `data` (`catalog.sqlite3`) | `$XDG_DATA_HOME/kinema` | `%LOCALAPPDATA%\TLMTech\Kinema\data` | `~/Library/Application Support/dev.tlmtech.kinema` |
| `cache` | `$XDG_CACHE_HOME/kinema` | `%LOCALAPPDATA%\TLMTech\Kinema\cache` | `~/Library/Caches/dev.tlmtech.kinema` |
| `logs` | `$XDG_STATE_HOME/kinema/logs` | `%LOCALAPPDATA%\TLMTech\Kinema\logs` | `~/Library/Logs/Kinema` |

- Linux keeps the short folder name, as native Linux apps do (Flatpak remaps
  the XDG folders into its sandbox). Windows uses Local only, because the
  settings hold machine-specific player paths and limits. macOS uses bundle-ID
  folders and `~/Library/Logs`, where Console.app finds them.
- **No location may contain another**, so cleaning one never reaches the
  others (`paths.rs` tests it).

Debug and release use **separate databases**, and nothing is copied between
them. Settings live in `config/settings.toml`. Artwork goes to
`cache/artwork`, downloaded subtitles to `cache/subtitles` and media to
`cache/media`. Credentials are not stored in any of these places. **Deleting
the database deletes the collections, watched state and resume progress.**

> **Known debt:** personal records exist only in `catalog.sqlite3`. A manual
> [export](#portability-export) and the copy made before a schema upgrade are
> the only copies outside it; there is no regular backup and no import yet, so
> one corrupted or deleted file loses everything since the last export. Do not add more irreplaceable data to the
> database without a recovery path. Fix:
> [watch history and portability](../proposals/watch-history-and-portability.md).

> Never reset or migrate the developer's `data/catalog.sqlite3` by hand. It
> contains real personal records. Tests use synthetic databases.

## Schema principles

The current schema version is `SCHEMA_VERSION` in `catalog.rs`, and the DDL is in
`catalog_schema.rs`. The code is the authority for table shape. These rules
govern changes to it:

- **MUST: every table is `STRICT`.** Use composite foreign keys such as
  `(title_id, kind)` so that a movie cannot own seasons. Foreign keys are
  `ON DELETE RESTRICT`, with one exception: `catalog_page_items.page_id`
  cascades, because page membership is rebuildable cache that belongs to its
  page. Integrity lives in the database, not only in Rust.
- **MUST: NULL means unknown.** Never store `0`, `""` or `[]` to mean "don't know". A
  reported zero is a known value.
- **MUST: migrations are transactional, forward-only and in place.** The database is
  upgraded when the new build opens it. A newer-than-supported version is
  never opened or downgraded; the [startup check](#incompatible-data) offers to
  delete it. Every migration is tested on synthetic databases built
  at each older version. When a migration cannot keep data faithfully, the user
  must agree explicitly. For example, retiring the legacy provider-cache tables
  discarded some old cached results.
- **MUST: back up before an upgrade.** `back_up` (`catalog.rs`) copies the catalog
  to `catalog.backup.sqlite3` beside it, because older builds refuse an upgraded
  one. If the copy fails, the upgrade stops and nothing changes. The next upgrade
  replaces it. Restoring it is manual.
- **Do not add a table for a feature that doesn't exist yet.** Do not add generic
  entity tables, archives or job tables "for later".

### Table groups

| Group | Tables | Notes |
| --- | --- | --- |
| Canonical catalog | `titles`, `seasons`, `episodes` | Provider-independent current values |
| Identity | `title_identifiers`, `season_identifiers`, `episode_identifiers` | These stay separate tables because their collision domains, owner foreign keys and namespace constraints differ |
| Facts | `ratings`, `field_provenance` | One provenance row per current non-NULL field. Ratings are kept per source, metric and supplier |
| Provider state | `metadata_fetches`, `catalog_pages`, `catalog_page_items`, `indexer_snapshots` | Fetch state per provider, resource and locale. Saved query and page membership |
| Personal | `collections`, `collection_items`, `continue_hidden`, `dismissed_titles`, `movie_watch_state`, `episode_watch_state`, `movie_playback_progress`, `episode_playback_progress`, `season_release_memory`, `episode_stream_memory` | Never cache. See [personal records](#personal-records) |

The legacy `cinemeta_v3_*`, `indexer_sources_v1` and `tmdb_v1_cache` DDL exists
only so that old databases can be migrated. New code must not read from or write
to these tables.

## Catalog: local-first read model

```mermaid
flowchart LR
    UI["UI demand"] --> Read["Local query"] --> DB[("SQLite")]
    Read -->|"missing resource or explicit refresh"| Q["Bounded queue"] --> P["Providers"]
    P --> V["Validate identity + generation"] -->|"short atomic write"| DB
    DB --> N["Notify affected queries"] --> Read
```

- **Read locally first.** Return usable local data immediately, then fetch only
  what is missing or what the user asked to refresh. Only [feeds and followed shows](#freshness) refresh by age. Otherwise there is no automatic TTL,
  polling or crawling.
- **Saved queries are not offline search.** A saved search or page can be
  reopened, but arbitrary full-text search over every stored title is not
  supported.
- **Fetch state is honest.** `updated_at` means the content changed. `fetched_at`
  means the last successful fetch. A successful fetch that changes nothing only
  advances `fetched_at`. "Never fetched", "failed", "successful but empty" and
  "partial" are all distinct states.
- **A failure keeps the last good data.** An import validates the whole response
  first, then commits entities, provenance, ratings, page membership and fetch
  state in one transaction. If anything fails, everything rolls back and the
  failure is reported separately. An empty page replaces only that page's
  membership.

### Freshness

Catalog feeds and the shows the user follows are the only data that refreshes by
itself (`kinema_core::freshness`):

| Data | Refreshed when older than |
| --- | --- |
| Trending | 12 h |
| Browse pages, new in a genre | 24 h |
| Recommendations of one title | 7 days |
| Details of a followed show | 24 h |

- **Only when shown.** Opening the tab, or the window returning to it untouched,
  checks the age. There is no timer.
- **Saved data shows first**, and stays when the refresh fails. A failed feed is
  not retried automatically for an hour; Retry and Refresh ignore that.
- **MUST: a refresh never moves cards the user has scrolled to or focused.** The
  new data waits in the catalog for the next visit
  (`coordinator/feed_refresh.rs`, `coordinator/discover.rs`).
- A feed's cache key holds no dates. "New in a genre" computes its date window
  when it fetches.
- **Followed shows** are those in Continue watching or Caught up that are not
  known to have ended, without the ones the user hid. Opening My Kinema checks
  them, and finishing an episode checks its show, because watching alone never
  reveals a new episode. `MetadataAction::Shows` (`catalog_show_refresh.rs`)
  takes one worker slot behind interactive work, fetches at most 8 shows a round
  and stops after 12 rounds. Every attempt is recorded, so an outage ends the
  rounds.

### Merge rules

These rules are implemented as pure policy in `kinema-core::catalog_normalized`
and applied in `catalog_normalized_merge.rs`.

1. **Per field, the highest-priority provider that has a value wins**, and
   lower-priority providers fill gaps. Within one provider, a newer observation
   wins, but a summary never replaces a detail value. Each value and its
   provenance are written together.
2. A missing, NULL or blank incoming field never clears a known value. Clearing
   requires an explicit operation.
3. **Ratings never blend.** Each `(source, metric, supplier)` is its own
   observation. A TMDB score never fills an IMDb slot.
4. A detail response that omits children never deletes those children.
5. The model stores current values only. There is no history store. When a value
   is replaced, its old provenance is replaced too.

### Identity and reconciliation

- Entities resolve by **validated external identifiers**. Children resolve
  through a verified parent and explicit season and episode numbers. Never match
  on name, year, artwork URL or coincident numeric IDs. A contradiction aborts
  the import.
- **Narrow automatic reconciliation:** when an explicit provider-supplied IMDb
  mapping proves that two local rows are the same entity, and nothing in the
  affected graph contradicts that, one transaction merges them. It retargets
  every reference (pages, identifiers, ratings, provenance, fetch state and
  personal rows) and then retires the redundant row. Any conflict rolls back the
  whole merge.
- Personal rows move with the merge. Collections take the union with the
  earliest `added_at`, and `hidden_at` keeps the latest. For watched state, the newest mutation wins, and a tie
  prefers unwatched.

### Locale

Metadata is fetched in fixed `en-US`. Supporting several locales needs a design
for localized fields. See [proposal](../proposals/metadata-coverage.md).

## Personal records

Personal records are collections and their items, titles hidden from Continue
watching, dismissed titles, watched state and playback progress.

- **They are independent.** Membership, watched and resume progress are three
  separate facts. Saving progress never adds a title to a collection. Removing a
  title from a collection never clears watched state or progress. Downloading or
  launching media never marks anything watched.
- **Collections** (`collections`, `collection_items`, schema v11): Watchlist and
  Favorites are built in, found by key and never renamed or deleted; their labels
  live in code. Names of the user's own collections are unique ignoring case, and
  the names of the built-in tabs are reserved. Both are checked in Rust, because
  SQLite folds only ASCII. Deleting a collection deletes its items explicitly in
  the same transaction, never by cascade. Undo restores the items with their
  dates, or nothing if one cannot be restored.
- **Hidden from Continue watching** (`continue_hidden`) lasts until activity newer
  than `hidden_at`. It keeps the progress, the watched state and the collections.
- **Shelves are derived, never stored** ([rules](#shelves-and-order)).
- **Dismissed titles** (`dismissed_titles`, schema v10) are the user's "Not
  interested" choices. They are independent of membership and watched state, and
  a merge of two rows keeps the choice.
- **MUST: they are excluded from every cleanup:** cache, media, artwork and refresh.
- **Show and season status is derived, never stored.** None, some or all
  watched is computed from canonical episodes. It is conservative: it is known
  only when complete, reconcilable listings exist. An unknown or empty listing
  never means "watched".
- **Writes are serialized and acknowledged.** They go through the catalog
  worker's FIFO local queue. The UI changes only after the commit succeeds, and
  a full queue leaves the UI unchanged. Watch timestamps are monotonic, using
  `max(now, last + 1)`. Bulk season writes check a frozen snapshot of the episode
  IDs first.
- **Progress writes are fenced.** Starting a playback run increments a durable
  per-item epoch. Each checkpoint compares the epoch inside its transaction, so
  deleted progress can never come back from a late write. See
  [playback](playback.md#progress-and-resume).

### Shelves and order

`kinema_core::shelves` places a title and orders the page;
`catalog_shelves.rs` reads the facts. The first matching rule wins:

| Shelf | Rule |
| --- | --- |
| Continue watching | An unwatched movie with progress, a started show with an aired episode left, or a rewatch; not hidden |
| Pick up again | The same, without activity for 60 days |
| Caught up | A started show with nothing aired left, not known to have ended |
| Watched | A watched movie, or an ended show with every regular episode watched |
| Watchlist | In the Watchlist, with no activity |

- **Activity** is a watched mark or a saved position above zero. A watch-state
  row alone proves nothing: starting a run or marking unwatched also leaves one.
- **An incomplete listing never means finished.** The show stays in Continue
  watching without naming an episode.
- **Aired** means an air date on or before today in UTC. An unknown date does not
  count as aired. Specials never decide a shelf.
- **A rewatch** is a position saved at least 6 hours after the watched mark,
  between 5% and 90% of a known duration. It leaves by itself after 14 days
  without activity. For a show, only the episode stopped partway is offered.
- **Continue watching** is ordered by the last activity, or by the next episode's
  air date if that is later. **Caught up** goes by next air date and **Watched**
  by last activity.
- **Collections** default to *Suggested*, a sum of points for what the user
  watched in the last 30 days (recommended for it, shared genres) and for recent
  additions and releases. It uses only recommendations Discover already saved.
  Ranking stays rule-based, as in [Discover](providers.md#discover-feeds).

### Portability (export)

**Settings → Storage → Export my data** writes a versioned JSON file of the
personal records. The format is `kinema_core::library_export` (pure, tested);
`catalog_library_export.rs` reads it and `library_export.rs` writes the file.

- **Format:** `{"format": "kinema-library", "version": 3, "exported_at", "items",
  "skipped"}`. Times are UTC Unix milliseconds. A reader refuses another
  `format`, any other `version` and unknown fields. Changing the shape means a
  new version.
- **Contents:** the collections, by built-in key or name; per title, the
  collections it is in with their `added_at`, "Not interested" (`dismissed_at`)
  and hidden from Continue watching (`hidden_at`), and for movies the
  watched state and progress checkpoint; per episode, the watched state and
  progress checkpoint. Watched state keeps its mutation time (`updated_at`),
  including explicit *unwatched* rows, so a later import can apply "newest
  mutation wins". Checkpoints carry `position_ms`, `duration_ms` (when known)
  and `updated_at`; the position depends on the release played, and the
  duration lets an importer judge that. Absent facts are omitted, never zero.
- **MUST: keys are external IDs.** Titles are keyed by `kind` plus their valid
  IMDb and/or TMDB IDs from `title_identifiers`; episodes by their series plus
  `season` and `episode` numbers. Local row IDs, epochs, revisions and active
  runs never appear.
- **MUST: honest skips.** A title with personal records but no valid external
  ID is not exported; it and its episode records are counted in `skipped`, and
  the outcome toast names the count. Titles without personal records are not
  exported at all.
- **MUST: exclusions.** No credentials, tokens, URLs, file paths, stream
  memory (release names, hashes, provider files) or catalog metadata.
- **Deterministic:** items sort by kind, IMDb ID, then TMDB ID (numeric);
  episodes by season, then episode.
- **Off the UI thread:** `LibraryOperation::Export` is a read on the FIFO
  local queue (one consistent transaction, not a mutation); serialization and
  the write run on the background executor. One export runs at a time.
- **Atomic write:** a temp file in the chosen directory is synced and renamed
  over the destination, so a failure never leaves a truncated file. Logs carry
  counts and I/O categories, never the path or contents.
- **Unqualified:** only tested on Linux. Native save prompts and
  replace-on-rename on Windows and macOS (and sandboxed portals) are untested.

### Stream memory

`catalog_stream_memory.rs` (schema v9) remembers what the user last played, so
the next episode can start from the same release. Two overwrite-only
(upsert) records:

- `season_release_memory`, keyed by `seasons.id`: the last played release.
- `episode_stream_memory`, keyed by `episodes.id`: the last played stream,
  which adds the resolved provider file basename and size.

- **Keys follow `episode_playback_progress`:** canonical row IDs with
  `ON DELETE RESTRICT`, so identity merges move the record to the winner (newest
  `updated_at` wins) before deleting the loser. Callers address them by
  `(series, season, episode)`; a write for a season or episode missing from the
  catalog fails with `MissingIdentityMapping` rather than inventing rows.
- **Raw strings, not traits:** info hash (40 lowercase hex, `CHECK`ed), release
  name, quality, size, indexer file index and file name hint, plus the provider
  file basename and size. `kinema-core` derives traits when reading. Unknown is
  NULL; empty strings and path separators in the basename are refused.
- **One write, both records**, in one `IMMEDIATE` transaction. Validation
  happens before any row changes. Reads return `None` for missing rows.
  `ReadPreviousSeason` finds the nearest earlier season (number ≥ 1, so
  specials never count) that has a record.
- **MUST: personal record.** Excluded from cache, media, artwork and refresh
  cleanup. Independent of watched state and progress: **Clear saved progress**
  and removal from a collection leave it alone. Never store URLs, debrid file IDs or
  provider file IDs. Never log hashes, names or file names, only counts and
  outcome categories.
- **Worker:** `LibraryOperation::StreamMemory(StreamMemoryOperation)` goes
  through the FIFO local queue; `Remember` counts as a mutation (acknowledged,
  revisioned, `Full` when the queue is saturated), the reads do not.

## Artwork cache

`artwork.rs` loads posters, backdrops, stills and profile images.

- Fetch, decode, downsample and blur all happen off the render path, in a
  bounded pool. The pool has 8 active jobs and 128 queued, with 2 slots reserved
  for interactive work.
- **Caps:** the encoded fetch is limited to 4 MiB, decoded images to about 8 MP,
  and any edge to 8192 px. Decoded memory budgets are separate for posters and
  backdrops.
- **Disk:** files are stored as `cache/artwork/<sha256(url)>.img`, with a
  256 MiB budget and LRU eviction by mtime.
- **Definitive misses** (404/410/undecodable) are remembered for 24 h. Timeouts
  and offline errors are never remembered.
- Redirects are limited, HTTPS-only and validated on every hop. A pending image
  stays in Loading and is never shown as a fallback.

## Settings file

`config/settings.toml` is versioned (`version = 1`) and nonsecret. A malformed or
unsupported file is never rewritten on load or reset; explicit saves refuse to
replace it. `subtitle_languages` is an ordered list of ISO 639-1 codes
(`kinema_core::subtitle_languages`). A missing key means `["en"]`. Aliases
(`eng`), case and duplicates are normalized on load without rewriting the file;
an unknown code or an empty list is `Invalid` and preserves the file, like other
keys. `welcome` (`pending`, `completed` or `skipped`, always written) records the
[first-run sheet](ui.md#first-run). Only a missing file starts `pending`; a file
without the key loads as `completed` without being rewritten, and any other
value is `Invalid`. `personal_picks` turns the personal Discover rows on; a missing
key means on.
`input` (`mouse`, `touch` or `tv`) picks the UI
[density](design-system.md#metrics-and-density-thememetrics); a missing key means
`mouse`.
`[streams]` holds the remembered Streams choices ([ui](ui.md#streams)):
`quality` (`all`, `uhd`, `hd`, `sd`, `other`), `sort` (`suggested`, `seeders`,
`size` = largest first, `smallest`, `quality`), `account_only`, and the Filters
facets `range` (`dolby-vision`, `hdr`), `codec` (`hevc`, `avc`, `av1`), `audio`
(`atmos`, `surround`), `size_cap` (`any`, `2gib`, `5gib`, `15gib`) and
`hide_packs`. Missing keys take defaults (`suggested` sort for new files; an
existing file keeps the sort it wrote). Facet lists are normalized for case and
duplicates on load without rewriting the file; an unknown value makes the file
`Invalid`. The name search and language filter are never persisted.
**Medium risk:** it is a persisted contract.

## Subtitle cache

`subtitle_cache.rs` stores downloaded online subtitles. Pure blocking API, called
from a background executor.

- **Disk:** `cache/subtitles/<sha256("opensubtitles:" + file_id)>.<ext>`, with
  `<ext>` from `kinema_core::subtitles::SubtitleFormat`. Debug builds use
  `./data/subtitles`, like artwork.
- **Writes** go to a temp file in the same directory and are renamed into
  place. Empty content and files over the 64 MiB subtitle cap or the cache budget
  are refused.
- **Budget:** its own 64 MiB, separate from the media quota. Each write evicts
  the oldest entries by mtime until it fits, never the file just written. A
  lookup hit touches mtime. Stale interrupted temp files (over 1 h) are removed.
- **Lookups** treat missing, empty, oversized, symlinked or non-file entries as
  misses; a hit avoids spending download allowance.
- **MUST: only delete owned names** (64 lowercase hex digits plus a known
  subtitle extension, or the temp prefix). Errors and logs carry categories
  only, never ids, paths or contents.

## Response caches

The cache rules boil down to: cache provider responses as normalized catalog
rows, not raw JSON. The one exception is the bounded detail `facts_json`
projection. Credentials, temporary authorized URLs and account tokens never go
into cache keys or rows. Proposals cover cache lifetimes, retention and caching
of debrid validity ([refresh and retention](../proposals/refresh-and-retention.md),
[debrid availability](../proposals/debrid-availability.md)).

## Incompatible data

Kinema never migrates data it cannot use: not the legacy C++ app's, not an
earlier release's at a location it no longer uses, and not a catalog from a
newer version. At startup, before any store opens, `data_cleanup.rs` looks for
it on a background executor; the decisions are pure (`kinema_core::data_cleanup`).

| Finding | Evidence | Where |
| --- | --- | --- |
| Legacy C++ app | `kinema.db` (and sidecars), `logs/kinema.log*` in `data`; `posters`, `app-icons`, `torrents`, `qmlcache` in `cache`; `cache/subtitles` entries the subtitle cache did not write; `cache/media` folders with `payload.bin`/`chunks.map` but no `manifest.json`; `$XDG_CONFIG_HOME/kinemarc`, `$XDG_STATE_HOME/kinemastaterc` | Linux release builds |
| Earlier location | At each root of `ProjectDirs::from("", "", "kinema")` that differs from today's: `catalog.sqlite3`, `settings.toml`, `artwork`/`subtitles`/`media`, daily logs; then the emptied folders | Release builds |
| Unusable catalog | SQLite says it is not a database, a foreign `application_id`, `user_version` above `SCHEMA_VERSION`, or version 0 with tables | All builds |
| Unusable settings | Any `settings.toml` content error (not I/O) | All builds |
| Old keyring entries | Accounts under the earlier service `kinema`; the C++ app's KWallet folder and libsecret items (Linux, only when those services already run) | All builds |

- **MUST: positive evidence only.** A busy or locked catalog, a refused
  permission, an I/O error or a keyring that does not answer within 5 s finds
  nothing; the normal failure shows later. Unknown files are never listed.
- **MUST: delete only with consent.** The dialog lists every item (paths, or
  what a keyring entry is) and offers only **Delete and continue** or **Exit**.
  Exit changes nothing, and the next start asks again. A catalog on the list
  gets an explicit warning that the collections, watch history and resume progress
  will be lost.
- **Each finding lists only its own items.** Unreadable settings alone are
  deleted alone; the catalog stays.
- Deletion runs on a background executor, removes only the listed items (a
  listed folder with its contents, never following a link; parent folders
  only when empty) and continues past failures. Anything left keeps the dialog
  open with **Try again** and **Exit**; the app never starts half-cleaned.
- Every catalog carries `PRAGMA application_id` `0x4B4E4D41` ("KNMA"). A catalog
  from before the marker gets it on its next open; `CatalogService` refuses
  any other non-zero ID.
- Debug builds run the same check on `./data/` and the keyring, so it can be
  tested in development. The legacy and earlier-location checks are release
  only.

## Change risk

- **High: schema and migrations.** Every user's database upgrades in place on
  next launch, and a bad migration can't be rolled back. Write migrations as one
  transaction, test them from every older version on synthetic databases, and get
  user sign-off for anything that discards data.
- **High: the startup data check.** A wrong rule deletes personal records or
  other programs' files. Keep every rule positive and path-exact, and test it
  on synthetic folders.
- **High: personal tables and merge rules.** Bugs silently lose or corrupt data
  users can't recreate. Add failure-path tests for every new write.
- **Medium: merge priority and identity rules.** Changes alter what every user
  sees, but the data can be refetched.
- **Low: artwork cache limits, queries and read models.** These are rebuildable.
