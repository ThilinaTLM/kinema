# My Kinema: collections, history shelves and smart order

**Status:** Accepted · **Area:** data / UI

## Problem

The Library is one flat grid. It cannot answer "what do I watch next?": there is
no last-watched order, a started title that was never saved does not appear at
all, and there is no way to group titles.

## Current state

- A title is either in the Library or not (`library_entries`). Watched state and
  progress are separate facts ([data](../architecture/data.md#personal-records)).
- The [Library](../architecture/ui.md#library) filters by kind and status, and
  sorts by date added, title or release. A show with an incomplete episode
  listing matches no status except Any.
- Show details refresh only when the user asks
  ([freshness](../architecture/data.md#freshness)), so a new episode or season
  goes unnoticed.
- `kinema_core::watch_progress` already has `next_up` and `latest_resume`.

## Decisions

1. **My Kinema replaces the Library tab.** "In the Library" stops being a
   concept. The page shows **collections** (what the user chose) and **watch
   history** (what the user did).
2. **The bookmark adds to Watchlist** in one click. Other collections are in the
   card menu and in Detail.
3. **Order is smart, not manual.** Titles cannot be arranged by hand.
4. **Updates are event-driven and asynchronous**, with no provider requests at
   startup.
5. **Rewatches appear in Continue watching**, and any title there can be removed
   in one action. For a show, only the episode the user stopped partway is
   offered.
6. **The page opens on Overview.** Favorites is a built-in collection with its
   own heart button.
7. **The app opens on My Kinema when Continue watching has titles**, else as
   today. One local query decides this. If it has no answer within a short
   limit, for example during an upgrade, the app opens as today. A late answer
   never moves the user.

## Page

```
[Overview] [All] [Watchlist] [Favorites] [Horror night] [+ New]

Continue watching    Severance S2 E4 · Dune, 48 min left
Watchlist       42   ▢ ▢ ▢ ▢ ▢   See all
Caught up        6   ▢ ▢ ▢       "Fri" "12 Jan"
Watched         87   ▢ ▢ ▢ ▢ ▢   See all
```

- **Overview** shows one row per shelf. **See all** opens its grid.
- **All** holds every title in a collection or in the history, with today's
  search and filters plus a **Last watched** sort. No title can be lost.
- Continue watching cards show progress and the next episode. The card opens
  Detail, and its play button resumes.

## Shelves

Shelves are derived by a pure policy in `kinema-core` and never stored. The
first matching rule wins:

| Shelf | Rule |
| --- | --- |
| Continue watching | An unwatched movie with progress; a started show with an aired episode left; a [rewatch](#rewatches). Not hidden |
| Caught up | A started show with nothing aired left, and not known to have ended |
| Watched | A watched movie; an ended show with every regular episode watched |
| Watchlist | In the Watchlist collection, with no activity |

- **Activity** is a watched mark or a saved position above zero. A watch-state
  row alone proves nothing: starting a run or marking unwatched also leaves one.
- **Watchlist only hides started titles.** Membership stays, so marking a title
  unwatched and clearing its progress brings it back.
- **An incomplete listing never means finished.** The show stays in Continue
  watching without naming an episode.
- **Aired** means an air date on or before today in UTC. An unknown date does not
  count as aired. Specials never decide a shelf.

### Rewatches

A replayed title keeps its watched mark. It counts as a rewatch when its saved
position:

- was saved at least 6 hours after the watched mark, so seeking back after the
  credits does not count;
- is between 5% and 90% of a known duration.

It leaves Continue watching by itself after 14 days without activity.

### Removing a title

- **Remove from Continue watching** is a small × on the card (hover or focus),
  an entry in its menu, and the Delete key. The toast offers Undo.
- It keeps the progress, the watched state and the collections.
- The title returns after any newer activity. A new episode alone does not bring
  it back.

## Order

Ranking is rule-based and local, as [Discover](../architecture/providers.md#discover-feeds)
requires. The rules live in `kinema-core`, with the date passed in.

**Continue watching: what is next.** Newest first by one time: the last
activity, or the next episode's air date if that is later. A new episode of a
followed show therefore beats a movie left three days ago. Titles older than
60 days go last, under **Pick up again**.

**Collections: Suggested (default).** What fits the user's interest these days.
Points add up, and ties go to the newest added:

| Signal | Points |
| --- | --- |
| Recommended for a title watched in the last 30 days | 3 |
| Each genre shared with those titles, at most two | 1 |
| Added in the last 14 days | 2 |
| Released in the last 60 days | 2 |

Unreleased and finished titles go last. Only recommendations Discover has already
saved are used, so this makes no requests. The points are a starting value to
tune on synthetic histories. The other sorts are Recently added, Last watched,
Title and Newest.

**Caught up** orders by next air date, unknown dates last. **Watched** orders by
last activity.

## Updates

Two different things make the page out of date, and each needs its own trigger.

```mermaid
flowchart LR
  P["Run ended, watched mark,<br/>collection change, hide"] -->|"after commit"| C["Coalesce"]
  C --> Q["Shelf query on the<br/>catalog worker"] --> V["My Kinema"]
  F["Episode finished, or<br/>My Kinema opened"] --> D{"Show details<br/>older than 24 h?"}
  D -->|yes| R["Bounded provider refresh"] --> C
```

- **The user did something.** The event fires only after the write commits. A
  playing title does not fire on its 5-second checkpoints, only when it becomes
  watched or the run ends. If the page is not showing, it is only marked stale.
- **A provider has something new.** Watching cannot reveal a new episode of a
  show the user has not touched, so opening the page also checks. Finishing an
  episode checks that show at once.
- **Which shows:** those in Continue watching or Caught up that are not known to
  have ended. Hidden shows are skipped. At most 8 per round, in one worker slot,
  behind interactive work. A failure waits an hour, as feeds do.
- **No timer, and no provider requests at startup unless My Kinema is the page
  that opens.** Even then, saved data shows first.
- **MUST: cards stay put.** New data replaces the rows only while the page is
  untouched. Otherwise it waits for the next visit, except for the card the user
  acted on.

This changes the rule that details refresh only on request.

## Data (schema v11)

```sql
CREATE TABLE collections (
 id INTEGER PRIMARY KEY,
 builtin TEXT UNIQUE CHECK(builtin IN ('watchlist','favorites')),
 name TEXT CHECK(length(trim(name)) > 0),
 created_at INTEGER NOT NULL CHECK(created_at >= 0),
 CHECK((builtin IS NULL) = (name IS NOT NULL))
) STRICT;
CREATE TABLE collection_items (
 collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE RESTRICT,
 title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE RESTRICT,
 added_at INTEGER NOT NULL CHECK(added_at >= 0),
 PRIMARY KEY(collection_id, title_id)
) STRICT;
CREATE INDEX collection_items_title ON collection_items(title_id);
CREATE TABLE continue_hidden (
 title_id INTEGER PRIMARY KEY REFERENCES titles(id) ON DELETE RESTRICT,
 hidden_at INTEGER NOT NULL CHECK(hidden_at >= 0)
) STRICT;
```

- **Built-ins are found by key**, and cannot be renamed or deleted. Their labels
  live in code. Collections show built-ins first, then by creation.
- **Names are unique ignoring case**, checked in Rust because SQLite folds only
  ASCII.
- **Hidden** means `hidden_at` is at or after the last activity. It uses the
  monotonic `mutation_time`, which must also read this table.
- **Deleting a collection** removes its items explicitly in the same
  transaction. There is no cascade, because these are personal records.
- **Undo:** removing an item returns its `added_at`, and deleting a collection
  returns its items.

### Migration

It uses the existing versioned steps in `CatalogService::open_at` and
`catalog_schema.rs`; no migration library is added.

1. **Backup.** Before any upgrade, copy the database beside the original with
   `VACUUM INTO` a temporary name, then rename it. Older builds cannot open an
   upgraded catalog. If the copy fails, stop and leave the original unchanged.
   The next upgrade replaces the copy. Restoring it is manual for now.
2. **Upgrade.** `migrate_collections` runs in the existing transaction: create
   the tables, copy `library_entries` into Watchlist with its dates, check that
   the counts match, then drop `library_entries`. The version changes in the same
   transaction, so a failure rolls back everything.
3. **Existing guard to fix.** `migrate_dismissed` runs for every version from 4
   up, so a v10 catalog would try to create `dismissed_titles` again and fail.
   It must be limited to versions 4 to 9.
4. **Catalogs older than v4** merge titles during their backfill, so
   `migrate_collections` must run before that step.

### Other code that uses membership

- **Title merge:** the union of collections with the earliest `added_at`, and the
  latest `hidden_at`.
- **Export v3:** collections by built-in key or name, items with `added_at`, and
  `hidden_at`. Never local IDs. A later import maps a v2 `library` entry to
  Watchlist.
- **Discover:** titles in any collection replace Library titles as saved seeds
  and stay hidden from its rows.

## Steps

1. **My Kinema:** schema, migration and backup, Watchlist, shelves, hiding,
   Continue watching order, updates and export v3.
2. **Suggested order** for Watchlist.
3. **Favorites and custom collections.** No further schema change.

## Tests

- Shelf and order policies: every rule and boundary, incomplete listings,
  rewatches, and ties.
- Migration from every older version, a count mismatch, and a failed backup.
- Merge, export round trip, and Undo for items and collections.
- Events: no update before commit or on checkpoints, coalescing, and stale
  results rejected.

## Not included

A dated viewing history ([separate proposal](watch-history-and-portability.md)),
rule-based custom collections, automatic franchise groups, and new-episode
notifications.

## Open questions

- Is 14 days right for a rewatch, and 60 days for Pick up again?
- Should Favorites count more than Watchlist as Discover seeds?
