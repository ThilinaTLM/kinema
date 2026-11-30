# Debrid availability and rollout

**Status:** Draft · **Area:** providers

## Problem

Users want to know which streams will play instantly. Kinema currently shows
only whether a release is **already in the user's debrid account**.

## Current state

- Real-Debrid's `instantAvailability` endpoint is disabled upstream (error 37).
  AllDebrid's `magnet/upload` has side effects: it adds the magnet to the user's
  account.
- Kinema makes one read-only listing per configured service and labels the
  result "account presence", not "cached" (see
  [providers](../architecture/providers.md#debrid)).
- Prepared torrents and resolved URLs are reused from small in-memory validity
  caches (see [providers](../architecture/providers.md#validity-caches)).
- Both adapters exist. Neither has been verified against a live account.

## Options

1. **Account presence only** (today). Honest, with no side effects.
2. **Per-torrent probes.** Upload and then check status. This has side effects
   (it fills the account), hits rate limits, and needs clear user consent and
   cleanup.
3. **A third-party availability service.** This adds a dependency and raises
   privacy and terms concerns.

## Open questions

- In what order should providers roll out, and which capabilities are
  required? Are the built-in adapters enough, or should other services be
  added (Premiumize, TorBox)?
- What does a live acceptance test for each provider look like, without
  putting credentials into tests or logs?
