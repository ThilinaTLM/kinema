# Providers and credentials

Kinema talks to three kinds of external service. Each kind sits behind its own
small adapter boundary.

| Kind | Services | Code |
| --- | --- | --- |
| Metadata | Cinemeta (no token), TMDB (user bearer token) | `metadata_providers/`, `tmdb.rs`, `catalog_normalized_tmdb.rs` |
| Indexers | Torrentio, Peerflix (public, no credentials) | `sources.rs`, `kinema-core::sources` |
| Debrid | Real-Debrid, AllDebrid (user API token) | `providers/` (endpoint notes in `providers/README.md`) |

Adapters are **blocking, bounded and owner-driven**. They create no tasks. The
caller runs them on a bounded worker, owns cancellation (`&AtomicBool`), and
checks the generation of the result. Adapters are compiled in. There is no
runtime plugin loading, and adding a provider means adding an adapter behind
the same boundary.

## Metadata: ordered priority and enrichment

- Settings hold an **ordered provider list**. The default is Cinemeta, then TMDB
  (`kinema-core::provider::ProviderPriority`). The first enabled, *active*
  provider is the **primary** provider and owns search and browse. The others
  only **enrich**. Search asks the primary once per kind, in parallel (see
  [search](ui.md#search)).
- A provider is inactive when its required credential is missing. It is shown
  as inactive and skipped. That is not an error, and it never erases local rows.
- Each provider declares its capabilities (search, browse/discover, title
  detail, season/episode, external-ID lookup). It normalizes its output into
  `kinema-core::catalog_normalized` observations (`TitleObservation`,
  `FieldValue`, `RatingObservation`, `ExternalIdentifier`). The
  [merge rules](data.md#merge-rules) decide what is stored.
- **Detail** shows the primary result first, then enriches it asynchronously
  from the other providers. **The grid** enriches only *visible* cards, and only
  fields that are missing (poster, year, rating, runtime, genres). It works with
  bounded concurrency, skips titles that are already enriched (complete facts,
  or every enricher already answered a detail request for the title), and
  cancels when the user scrolls or changes the query. Enrichment failures are
  quiet.
- **TMDB cards are mapped to IMDb first.** TMDB lists carry no IMDb ID, so a
  visible TMDB card without a retained mapping is looked up with TMDB
  `/{movie|tv}/{id}/external_ids` (`MetadataAction::MapImdb`, at most 20 per
  batch, one batch per kind). The answer is retained: an IMDb identifier
  (reconciling with an existing IMDb row), or a successful *empty* fetch when
  TMDB states none. A title is settled once it has an IMDb identifier or a
  successful `external_ids` or details fetch, and is never looked up again
  until an explicit details refresh. Mapped cards then take part in IMDb
  enrichment like any other card. Opening TMDB details also gives the grid card
  its IMDb ID and scores.
- Detail pages show a footer that names only the providers that actually
  contributed, such as "Data from TMDB and Cinemeta". There is no per-field
  provenance UI.
- Identity uses explicit IDs only: IMDb mappings, TMDB `find` by IMDb ID, and
  `external_ids`. **Source lookup needs an IMDb ID.** If a TMDB title has no IMDb
  mapping, its sources show as unavailable. They are never guessed.
- **TMDB terms:** users supply their own API Read Access Token, and the project
  embeds no key. The About page must show the approved logo
  (`assets/tmdb-logo.svg`, provenance in `NOTICE`) and the exact notice: *"This
  product uses the TMDB API but is not endorsed or certified by TMDB."* The
  logo must be less prominent than Kinema's branding.
- **Limits:** connect timeout 10 s, total timeout 15 s, 2 MiB response cap,
  500 titles per page. TMDB redirects are disabled so the bearer token can never
  be forwarded.

### Discover feeds

Discover uses TMDB whenever it is active, even when Cinemeta is primary, because
Cinemeta has no such feeds. `kinema_core::discover` decides what the page shows,
and `catalog_discover.rs` reads activity and fetches.

- **Feeds** (`TmdbQuery::Feed`): `/trending/{kind}/week`,
  `/{kind}/{id}/recommendations`, and `/discover/{kind}` for one genre's releases
  of the last six months, by popularity with a vote floor.
- **Seeds** are up to 10 titles per kind: watched and started titles, newest
  first, with 3 places kept for titles that are only in a collection. Watched counts more
  than started, and started more than saved. A seed known only by its IMDb ID is
  looked up with TMDB `find` once, and the answer is kept.
- **Top picks** add up, for each title, `seed weight / (10 + position)` over the
  seeds that recommend it. One seed can lead at most 4 picks. With a single seed
  there is no such row, because it would repeat "Because you…".
- **Daily rotation** picks the "Because you…" seeds and the genres by **UTC
  date** (Kinema has no local-time library), so a page is stable within a day.
- A title appears once per page. Titles in a collection, watched, started and
  dismissed titles are hidden.
- **MUST: ranking stays rule-based.** TMDB's
  [terms](https://www.themoviedb.org/api-terms-of-use) forbid use in ML or AI
  applications.
- **Rounds:** `MetadataAction::Discover` fetches at most 8 due feeds in its one
  slot, answers with the page, and is asked again until nothing is due. Every
  attempt is recorded, so an outage costs one request and the rounds end.
- **Privacy:** ranking stays on the device, but TMDB sees which titles Kinema
  asks recommendations for. Settings says so, and **Personal picks** turns it off.
  **MUST:** never log seeds or reasons, only counts and outcomes.

## Indexers

- **One indexer is selected explicitly** (default: Torrentio). There is no
  federation, and no credentials are forwarded to indexers.
- Requests are keyed by IMDb ID. Parsed quality, size and seed counts are
  **unverified hints**, used for sorting, filtering and release matching
  (below). They never identify a file.
- **Per-episode file hints** (`behaviorHints.filename`, `fileIdx`) are
  explicit identity, applied only through `select_file_with_hint`'s guards:
  an exact basename match; an index only as a Real-Debrid file ID (AllDebrid
  IDs are synthetic and never used); a hint is refused when the file name has
  a contradicting episode marker. A **combined-episode file** (`S04E23-E24`,
  `S04E23E24`, `S04E23-24`; `sources::combined_episodes`) is accepted only
  through a named hint, when its one range is in the target's season and holds
  the target: a dashed range or consecutive listed episodes, at most
  `EpisodeSpan::MAX_EPISODES` (4), and no other marker in the name. *Why:*
  double-length episodes (Seinfeld "The Pilot") often ship only as one file,
  and Torrentio names that file for each episode. The Streams list marks it
  (below) and the player badges it ([playback](playback.md)); progress is
  saved to the episode the user picked only, and Next/Previous step past the
  whole file. **An index-only hint** (Peerflix
  sends no file name) is accepted only when the file's own full marker equals
  the target episode. *Why:* real captures showed Torrentio hints never chose
  a wrong file, while one Peerflix index named the wrong episode with nothing
  to cross-check it.
- **Episode markers** are one standalone `SxxExx` or `NxNN` token, with an
  optional `v<digit>` revision (`S01E05v2`). Not markers: `WxH` resolutions (a
  season side of 3+ digits or an episode side of 4+, e.g. `1448x1080`) and
  `s<digit>` inside a word (`FS88`). Combined episodes (`S01E01E02`,
  `S01E01-02`, a following bare number) are refused by the strict rule; only
  a named hint admits them (above).
- **Release matching** (`kinema_core::episode_continuity`) parses group,
  resolution, source, codec, HDR/DV and audio from the release and file names,
  and orders candidates by those traits, then size ratio, then seeders. A
  missing trait never counts as a match. Only a **strong** match (same group
  and same resolution) may be chosen without the user; anything else is a
  ranked list for the user. Choosing a torrent this way never relaxes file
  choice: the file inside is still picked by the rules here, or the list opens.
  Traits are always re-derived from stored raw names, never persisted.
- Rows that only have a direct URL, and duplicate hash/file-index rows, are
  omitted and counted. A successful empty result is valid. Invalid envelopes or
  hashes are **errors**, not empty results.

## Debrid

- Configured services report **account presence only**. A read-only listing
  shows which releases are already in the user's account. Real-Debrid's
  instant-availability endpoint is disabled upstream, and AllDebrid's
  `magnet/upload` has side effects, so Kinema does not claim "cached on debrid".
  See the [proposal](../proposals/debrid-availability.md).
- Preparation (unless a [validity cache](#validity-caches) entry is reused)
  adds the magnet, waits for readiness (at most 30 polls, which
  check cancellation every 100 ms, with the provider's minimum intervals), lists
  files and unlocks the chosen link.
- **MUST: file choice is unambiguous.** The pure policy in `kinema-core::sources`
  picks the file, or the user chooses. Never pick the largest file as a guess,
  and never fall back silently to local torrenting. *Why:* a guessed file plays
  the wrong episode and saves progress against the wrong identity.
- **MUST: an upstream URL goes only to the media service.** It is never given to a
  player, logged or persisted. *Why:* it is a bearer capability for the user's
  debrid account.
- **Limits:** 20 s request timeout (8 s connect), no redirects, 4 MiB
  responses, 1,000 indexer rows, 4,096 files per provider catalog. URLs must be
  HTTPS.
- An account check means "the credential authenticates". It does not mean
  playback readiness. It returns `providers::AccountInfo { username,
  premium_until }` (`providers/account.rs`): Real-Debrid `GET /user` (`type`
  `"premium"` with the ISO-8601 `expiration`, else the `premium` seconds left),
  AllDebrid `GET v4/user` (`isPremium` with the Unix `premiumUntil`, number or
  numeric string). The username is trimmed, printable and at most 64 characters;
  premium ends must lie in the future and within 100 years. Free and expired
  accounts authenticate with `premium_until: None`, and an unusable detail field
  leaves that detail unknown rather than failing the check. Missing proof of
  authentication (RD positive `id` and nonempty `username`, AD nonempty
  `username` and boolean `isPremium`) is `Malformed`. Account details are
  personal: `Debug` redacts the username and they are never logged.

### Validity caches

Preparation goes through `providers::CachedDebrid`, which keeps small
**in-memory** caches of prepared torrents (the job past conversion and its file
list) and resolved URLs. The policy is pure, in `kinema_core::debrid_cache`.

- **MUST: memory only.** Never write cached jobs or URLs to disk, SQLite,
  manifests or logs. Cache logs name only a fixed category.
- **Keys:** provider + an opaque `AccountScope` + identity (info hash for a
  torrent; hash, path and size for a URL). The scope is a local epoch, never a
  token or a token hash.
- **MUST: clear on credential change.** Saving or deleting any debrid
  credential (reset before and after the keyring write), an account rotation
  (`Application::invalidate`) and a `CredentialRejected` reset the caches and
  start a new scope. Work from an older scope can neither read, insert nor
  reset. **The scope is read before the token**, so a client never pairs an
  old token with a newer scope.
- **Bounds:** 32 torrents for 5 minutes, 64 URLs. When full, expired entries go
  first, then the least recently used.
- **URL reuse** ends at the **earlier** of the provider expiry minus 60 s and a
  15-minute local cap. With no provider expiry (both adapters today) it is
  4 minutes, shorter than the media service's 5-minute link age. A URL with
  less than 30 s left, or a known expiry that cannot be compared with the wall
  clock, is not reused. A reused URL carries `expires_at` set to its cache
  deadline, so the media service renews by then.
- **MUST: only successes are cached.** Errors, including cancellation and rate
  limits, are returned and never stored, so a failure never looks like a
  successful empty result. `FileNotFound` or `Failed` drop the job and its URLs
  (`Failed` cannot tell a dead job from a failed link, so both count).
- **A reused job never fails what a fresh one would serve.** A Real-Debrid job
  serves only the file selected on it (`job_serves_file`). If a reused job has
  selected another file, or turns out dead, Kinema prepares once more without
  the cache and resolves the file with the same path and size. Jobs that were
  never reused behave as before.
- **Renewal bypasses the cache.** The media service renews because a URL is
  stale or rejected, so the renewal forgets that URL first (and the job, before
  re-preparing).
- **An expired URL never touches stored bytes.** Cache expiry and resets drop
  only cache entries. Completed asset ranges for the same file identity are
  served without any URL ([media](media.md#acquisition)).
- Not verified against live accounts; rules were tested with scripted clients
  and an injected clock.

## Subtitles (OpenSubtitles.com)

`providers::opensubtitles::OpenSubtitlesClient` is a blocking adapter for the REST
API, using the **user's own** `Api-Key` (nothing is bundled) and an optional user
login. Call it only from an owned background worker; it passes a `&AtomicBool` for
cancellation like the debrid adapters. Pure types, ranking, the OpenSubtitles
movie hash and `PlaybackTarget` conversion live in `kinema_core::subtitle_search`.

- **Headers:** `Api-Key`, `User-Agent: Kinema v<version>`, `Accept: application/json`,
  and `Authorization: Bearer` whenever a session exists (always on vip-api). Key and
  token are marked sensitive. The link host receives neither.
- **Hosts (HTTPS allowlist):** `api.opensubtitles.com`; `vip-api.opensubtitles.com`
  only when `/login` returned it as `base_url`; `www.opensubtitles.com` for
  download links. Anything else is `InvalidResponse`. No redirects: a 3xx is
  `ServiceFailure`.
- **Search** sends one canonical query (alphabetical parameters, lowercase, no
  default values, IMDb ids without `tt`/leading zeros, sorted comma-joined
  languages, `+` for spaces, 16-hex `moviehash`) and returns ranked results.
  `ai_translated`/`machine_translated` are omitted (service defaults); machine
  translations are also dropped locally. Only page 1 is read. Items with no
  usable file are skipped; a nonempty `data` where every item is malformed is
  `InvalidResponse`. An empty `data` is a successful empty result.
- **Download** is `POST /download` then a bounded GET of the temporary link
  (never logged, cached or returned). The file cap is
  `kinema_core::subtitles::MAX_SUBTITLE_BYTES`; empty bodies are rejected. JSON
  bodies are capped at 4 MiB.
- **Errors:** `Empty` is not an error. 401 on `/login` is `LoginRejected`; 401/403
  otherwise `ApiKeyRejected`; 401 on `/download` without a session `SignInRequired`
  (with a session, any 401 is `SessionExpired`); 406 from `/download` is
  `QuotaExhausted { reset_time_utc }`; 429 `RateLimited`; 5xx, other 4xx and 3xx
  `ServiceFailure`; transport `Network`; `Cancelled`; malformed `InvalidResponse`.
  The 406-as-quota and 403-as-bad-key mappings are assumptions from the public
  reference, not live-verified.
- **Limits:** requests are spaced 200 ms (5 per second), logins 1 s. After a 401 on
  `/login` the client remembers an in-memory fingerprint of those credentials and
  refuses to send them again without a request.
- **Logging:** only host, status, result/byte counts, durations and fixed
  categories. Never the key, token, credentials, query, file names or links.
- Tests use loopback fixtures; no live OpenSubtitles account, key or download has
  been exercised.

## Credentials

- Credentials are stored **only in the OS keyring** through the `keyring` crate,
  under service name `dev.tlmtech.kinema` (the app ID), one entry per account
  (`credentials.rs`).
  Linux needs a session D-Bus and an unlocked Secret Service. KDE is not
  required.
- **MUST: the service name and account names are a persisted contract.**
  Renaming either orphans every stored credential. Before 1.0 the service
  was renamed twice with no copy step, so users re-enter their tokens: from
  `kinema-next` (entries left untouched) and from `kinema` to the app ID. The
  [startup check](data.md#incompatible-data) lists the `kinema` entries and the
  legacy C++ app's (its KWallet folder and libsecret items, both under the app
  ID but invisible to keyring-rs) and deletes them only after the user
  confirms. They are never read or migrated.
- Credential states are distinct: present, **missing** (normal for optional
  lookups and not logged as a warning), **access denied** and **store
  unavailable**. None of these is ever treated as a cached success.
- In memory, secrets are wrapped in zeroizing types. Every credential target
  (`CredentialTarget`: Real-Debrid, AllDebrid, TMDB, OpenSubtitles key,
  OpenSubtitles login) has a process-wide **credential generation**
  (`credentials::credential_generation`) that advances on every successful save
  or removal, so cached clients and check results are rebuilt. The two
  OpenSubtitles parts share one generation (`opensubtitles_generation()`), since
  a login is only used with the key. An authentication rejection also
  invalidates the cached client.
- The keyring library can cache a failed initialization for the rest of the
  process. After restoring access to the store, restart Kinema.
- **OpenSubtitles** uses three accounts: `opensubtitles-api-key` (the user's own
  key, nothing is bundled), and the optional `opensubtitles-username` and
  `opensubtitles-password`. `OpenSubtitlesCredentialStore::credentials()` returns
  the key (missing is distinct from access denied or unavailable) and a login
  only when both parts exist; a half-stored login is ignored, and a failed
  login save removes what it wrote. The login token is never stored. Presence is
  read on demand when Settings opens, not at startup.

### Saving, checking and removing

All credential work goes through three application actions, run on the
application worker (`app/credential_ops.rs`), never on the UI thread:

- `AppAction::SaveCredential { secret: CredentialSecret, verify }` stores a
  pasted credential. Tokens, keys and usernames are trimmed; passwords are kept
  exactly; a blank value is `Rejected` without a request. **MUST: verify before
  save.** With `verify: true` (Connect) the pasted value is checked with its
  service first and written only when accepted; a refused or unverifiable
  credential is never stored, and the old one stays. With `verify: false` (Save
  without checking) it is stored as is and shows as not checked. Answered by
  `CredentialSaved { target, generation, account }` (`account` is what the check
  learned, `None` when not checked) or `CredentialFailed { target, failure }`.
- `AppAction::CheckCredential(target)` checks the saved credential and answers
  `CredentialChecked { target, generation, result }`, where `generation` is the
  credential generation the secret was read at. A result whose credential
  changed during the check is reported as `Other`, never as the new one's state.
- `AppAction::DeleteCredential(target)` answers `CredentialRemoved` (removing
  an absent credential succeeds) or `CredentialFailed`.
- **Failures keep their meaning** (`CredentialFailure`): `Rejected(target)` (the
  service refused it; an OpenSubtitles login check can find the *key* refused),
  `Unreachable` (network, timeout, rate limit, 5xx), `Missing` (nothing saved;
  for a login, no key), `Storage` (keyring unavailable or access denied),
  `Cancelled`, `Other` (an invalid answer). A failure is never shown as an empty
  or missing state, and a failed check never removes the saved credential.
- What a check exercises: debrid `GET /user`; TMDB `/authentication`; the
  OpenSubtitles key one fixed search; the login `/login` plus `/infos/user` with
  the saved key (returns the allowance and the username as saved). None spends
  a download or adds anything to an account.
- Debrid: an unverified save or a removal of the provider in use ends that
  account at once (cancels its playback work and releases its remote sessions,
  as before). A verified save does so only after the service accepted the new
  token, so a refused paste never interrupts playback. Validity caches reset
  around the keyring write only.
- A save or removal cancels queued and running checks of the same credential
  generation. Checks of one target coalesce; they are not playback pipeline
  work.
- **Check cache.** `AppCoordinator::check_credential(target, force, cx)` owns the
  checks the Settings page starts: at most one running per target, and without
  `force` none when a result is cached for the current generation, so present
  credentials are checked at most once per process per generation.
  `AppCoordinator::credential_check(target)` returns `Checking`,
  `Verified(VerifiedAccount)`, `NotChecked` or `Failed(CredentialFailure)`;
  `CoordinatorEvent::CredentialCheck(target)` announces changes. Save and
  removal outcomes replace or forget the entries they affect; results from an
  older generation or another command are dropped; a cancelled check leaves no
  entry. The cache is memory only.
- The coordinator keeps its debrid and TMDB presence snapshots in step with
  these outcomes. The first connected debrid service becomes the one in use:
  saving a debrid token while the service in use has none switches
  `Settings::debrid` to it.
- Status never claims "connected" for a credential that was not verified.
- **Settings rules for services** (see [ui](ui.md#transfers-settings-quit)): a pasted
  credential is saved with **Connect** (`verify: true`) or, after the service could not be
  asked, **Save without checking** (`verify: false`); a refused or unreachable paste stays in the field
  and nothing is stored. Present credentials are checked when Settings shows them
  (cached per generation; **Check again** forces). Each provider's key page is
  linked from the row (TMDB `themoviedb.org/settings/api`, Real-Debrid
  `real-debrid.com/apitoken`, AllDebrid `alldebrid.com/apikeys/`,
  OpenSubtitles `opensubtitles.com/en/consumers`). Account details shown are
  only what the check returned (username, premium end as month and year, the
  OpenSubtitles download allowance); they are personal and never logged.

## Logging and privacy

`logging.rs` writes to stderr and to daily files (`kinema.YYYY-MM-DD`, 7 files
kept) through a bounded non-blocking writer. `RUST_LOG` overrides the default
filter.

Logging is **allowlisted**:

- **Allowed:** IMDb/TMDB IDs, durations, status codes, counts, sizes, fixed enum
  categories and session/player IDs.
- **MUST never be logged:** credentials, bearer tokens, debrid or signed URLs, magnets,
  full query strings, raw `reqwest` or native error text, or local file paths
  in user-facing errors.
- **Helpers:** use `logging::safe_url` (host only), `safe_url_with_path` (only
  for public paths with no tokens) and `http_error_kind`.
- **Levels:** `error` is for bugs and unrecoverable failures, `warn` for user-visible failed operations,
  `info` for lifecycle, `debug` for per-request outcomes and `trace` for
  noise.

## Change risk

- **High: keyring service and account names.** These are a persisted contract,
  and changing them strands users' stored credentials.
- **High: anything that touches secrets or logging.** Leaks are irreversible.
  Review every new log field against the allowlist.
- **Medium: adapters.** External APIs, terms and rate limits change. Test with
  loopback fixtures, and keep failures distinct from empty results.
- **Low: priority defaults and enrichment tuning.** These are easy to change.
