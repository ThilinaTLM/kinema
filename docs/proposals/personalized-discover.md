# Personalized Discover

**Status:** Draft · **Area:** providers / data / UI

## Problem

Discover shows nearly the same titles every day and ignores what the user
watches, so it is a poor way to find something new.

## Current state

- **Saved pages never go stale.** A saved catalog page is served until the user
  refreshes it. `metadata_needs_refresh` can only return `true` for details.
  This follows the "refresh is explicit" rule in
  [data](../architecture/data.md#catalog-local-first-read-model).
- **The feed is slow and the same for everyone.** The default is TMDB
  `/{movie|tv}/popular` or Cinemeta `top`.
- **Personal records are not used.** Library membership, watched state and
  progress are local, but only Library and Detail read them.
- TMDB related titles appear only on Detail: `/similar` for movies,
  `/recommendations` for series.

## Decided

- Today's Discover grid becomes **Browse**. **Discover** becomes a new
  personalized page.
- The tabs are **Discover | Browse | Library**. The app opens on Discover when
  TMDB is active.

Everything below is a recommendation.

## Navigation and naming

| Tab | Shows | Search | Kind control |
| --- | --- | --- | --- |
| Discover | Personalized rows | Opens Browse with the typed text | All / Movies / Series |
| Browse | Today's grid, filters and grouped search, unchanged | Provider search | Movies / Series |
| Library | Saved titles, unchanged | Library search | All / Movies / Series |

- "Browse" currently names the screen that holds both scopes. That screen
  becomes **Home** in the docs and glossary, so "Browse" has one meaning.
- `Scope::Discover` becomes `Scope::Browse`, and `DiscoverFilters` and related
  names become `BrowseFilters`. This is a plain rename with no aliases.
  Saved-page query keys do not change.
- The header gains a third tab. Check it at 960 px (the minimum width) and
  around the 1100 px compact breakpoint.

## The Discover page

| Order | Row | Source |
| --- | --- | --- |
| 1 | **Top picks for you** | Recommendations of all seeds, combined |
| 2 | **Because you watched / saved X** (up to 3) | `/{kind}/{id}/recommendations` of one seed |
| 3 | **Trending this week** | `/trending/{movie|tv}/week` |
| 4 | **New in \<genre\>** (up to 2) | `/discover/{kind}`: one genre, released in the last 6 months, by popularity, with a vote floor |

- Each row is one line of as many posters as fit, with **Show more** to reveal
  further lines, like the similar titles on Detail. There are no carousels.
- Row headings give the real reason. "Because you watched X" is used only for
  a watched title, and "Because you saved X" for a Library title.
- A title appears once per page, in the first row that claims it.
- Titles that are saved, watched or in progress are hidden. A title known
  locally only by its IMDb ID can slip through until its card is mapped, so
  the filter runs again after mapping.

### States

- **TMDB inactive:** Discover explains that it needs TMDB and offers **Connect
  TMDB** and **Open Browse**. The app opens on Browse instead.
- **No seeds yet:** Trending only, with a line saying that saving or watching
  titles adds personal rows.
- **Row loading, empty or failed:** each row has its own state. An empty row is
  dropped. A failed row shows an error with Retry, or keeps its saved titles
  and is marked stale. If every row fails, the page shows one error.

## Seeds and ranking

These are pure, tested policies in `kinema-core`.

- **Seeds** are up to 10 titles per kind, newest activity first: watched movies,
  series with watched episodes, titles in progress, then Library titles.
  Watched counts more than in progress, which counts more than saved.
- **Top picks** score each candidate by summing, over the seeds that recommend
  it, `seed weight / (k + position in that seed's list)`. A title that several
  seeds recommend rises. A cap per seed keeps one title from filling the row.
- **Favourite genres** are the most frequent genres among the seeds. Stored
  genres are provider labels, so they need a fixed mapping to TMDB genre IDs.
  Unknown labels are ignored.
- **Daily rotation:** the local date picks which seeds get a "Because you…"
  row and which genres are shown. The same day and data give the same page, so
  it does not reshuffle on every visit.

The ranking stays rule-based. TMDB's
[terms](https://www.themoviedb.org/api-terms-of-use) forbid using its API or
content in connection with ML or AI applications.

## Freshness

**This changes a settled direction** ("Refresh is explicit"). The exception
covers feeds only. Details, seasons and stream sources stay explicit.

| Feed | Refresh when older than |
| --- | --- |
| Trending | 12 h |
| Browse pages, New in genre | 24 h |
| Recommendations of a seed | 7 days |

- Saved data is shown at once. A refresh starts only when the feed is shown and
  past its deadline. There is no timer, polling or crawling.
- A failed refresh keeps the saved data, says so, and is not retried
  automatically for an hour. `metadata_fetches` already stores `fetched_at` and
  `last_attempt_at`.
- **Cards never move under the user.** A background result is applied at once
  only if the user has not scrolled or focused a card. Otherwise it is applied
  on the next visit.
- Refreshing page 1 of Browse restarts paging, because later pages belong to
  the old order. Titles are deduplicated across pages.

## Data and work

- **No schema change** for the feeds. They are saved as `catalog_pages` with new
  query keys.
- Seeds known only by IMDb ID are mapped with TMDB `find`, which already
  exists, and the mapping is kept.
- **Requests:** a first visit needs up to 20 recommendation requests, 2 for
  trending and up to 4 for genres, plus any ID mapping. Later visits fetch only
  what is past its deadline.
- Catalog worker slots hold one queued request each, so seeds need a bounded
  batch action like `MapImdb`, with an owner, cancellation and a generation.
- Discover uses TMDB whenever it is active, even if Cinemeta is primary. This
  is an exception to "the primary provider owns search and browse", because
  Cinemeta has no equivalent feeds in Kinema.
- **Privacy:** ranking and history stay local, but TMDB can see which titles
  Kinema asks recommendations for. Say this in Settings. Logs record counts and
  outcomes, never the seed list.

## Alternatives considered

- **Trakt** offers personalized recommendations, but needs a second account and
  the user's history uploaded. In 2026 it also restricted free accounts and
  third-party apps. It could be an optional addition later.
- **A bundled model from MovieLens data** needs a licence review, regular
  updates and an ID mapping, and does not know new releases.
- **Freshness only** fixes the frozen page, but the feed stays impersonal.

## Phases

1. **Freshness** for the existing grid. Useful alone, also without TMDB.
2. **Discover page and the Browse rename**, shipped together so that no release
   has an empty tab.
3. **Not interested**, on cards and in the context menu, with Undo. It needs a
   new personal table, a migration and a place in the Library export, so it is
   high risk and gets its own review.

## Open questions

- Is the freshness exception approved, with these deadlines?
- Should Settings have a switch that turns personal rows off, leaving Trending?
- Should started but abandoned titles count as seeds? Kinema cannot tell
  "abandoned" from "not finished yet".
- Should Detail also use `/recommendations` for movies, so that both screens
  agree?
