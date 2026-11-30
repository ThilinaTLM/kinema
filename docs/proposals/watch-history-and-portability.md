# Watch history and data portability

**Status:** Draft · **Area:** data

## Problem

Personal data lives only in `catalog.sqlite3`. There is no history of when
something was watched, no automatic backup, and no way to bring an exported
Library into another device. Fixes the [known debt in data](../architecture/data.md#locations).

## Current state

The database holds membership, watched flags and resume checkpoints (see
[data](../architecture/data.md#personal-records)). A manual, versioned JSON
[export](../architecture/data.md#portability-export) keyed by external IDs
exists. There are no viewing dates, no import, no automatic backup and no sync.
Deleting the database loses everything since the last export.

## Options

1. **Watch history:** an append-only table of viewing sessions (subject,
   start, end, completion). Keep the existing rule that playback never counts
   as watching unless the 90% rule is met.
2. **Import:** read the existing export format (`LibraryExport::from_json`
   already validates format, version and identities) and merge with the same
   rules as reconciliation (union membership with the earliest `added_at`,
   newest watched mutation wins, a tie prefers unwatched). Progress needs its
   own rule, for example newest `updated_at` wins, and must respect the epoch
   fence so it never revives cleared progress.
3. **Sync:** an optional sync through a cloud or free service, with explicit
   conflict handling. This is a much larger undertaking. Consider it only after
   import (option 2).
4. **Automatic local backup** of personal tables before migrations.

## Open questions

- Export includes progress checkpoints with their `duration_ms`. Should import
  apply them only when the target release's duration is close, or always?
- How should items that cannot be resolved on the target device be handled
  (for example, a TMDB-only title when TMDB isn't configured)?
