# Development

This page covers how the workspace is built, checked and shipped, and why it is
set up that way.

## Toolchain and workspace

- **Rust 1.100.1** is pinned in `rust-toolchain.toml` (with clippy and rustfmt).
  The workspace uses edition 2024 and resolver 3.
- **Shared dependency versions live in the root `[workspace.dependencies]`.**
  Commit intentional `Cargo.lock` changes, and always pass `--locked` so a stale
  lockfile can never hide.
- **`unsafe_code = "forbid"`** applies to every crate except `kinema-mpv`, which
  denies `unsafe_op_in_unsafe_fn` instead and keeps its FFI in one place.
- In the dev profile, dependencies and `kinema-mpv` build at `opt-level = 2`, so
  codec and pixel loops stay usable in debug builds. `kinema-desktop` and
  `kinema-core` build at `opt-level = 1`, so layout, paint and animation in a
  debug run are close to release. A one-line edit still rebuilds the app and
  lab in about 5 s (measured 4.6–4.8 s at opt-level 0, 4.7–5.0 s at 1); a clean
  rebuild of the two crates takes 35 s instead of 19 s.

### Features (`kinema-desktop`)

| Feature | Purpose |
| --- | --- |
| `gpu-surface` (default) | The only embedded-player renderer. It enables WGPU, the patched GPUI backends and the `gpu-surface` feature of `kinema-mpv` |
| `ui-probe` | Builds the `ui-probe` binary (the offline design lab) |
| `ui-probe-test` | `ui-probe` plus GPUI test support, for interaction tests |
| `rqbit-poc` | Builds only the opt-in `examples/rqbit_poc.rs` torrent experiment. It is never a default |

## Prerequisites

Building follows [upstream GPUI's requirements](https://github.com/zed-industries/zed/tree/main/crates/gpui).

- **Linux** needs a Wayland or X11 session, a working Vulkan *driver* (not just
  the loader), and a session D-Bus with an unlocked Secret Service for
  credentials. KDE is not required. On Ubuntu 24.04:

  ```sh
  sudo apt-get install -y gcc g++ clang pkg-config libfontconfig-dev libwayland-dev \
    libwebkit2gtk-4.1-dev libxkbcommon-x11-dev libx11-xcb-dev libssl-dev libzstd-dev \
    vulkan-validationlayers libvulkan1 libmpv2 ffmpeg
  ```

- **macOS** needs version 15+, the Xcode Command Line Tools and an unlocked
  Keychain. For libmpv, unpack the [release bundle](#bundled-libmpv) or run
  `brew install mpv`; set `MPV_LIBRARY_PATH` if the loader can't find it.
- **Windows** needs Windows 10+, MSVC Rust, the VS C++ build tools with a
  Windows SDK, and CMake on `PATH`. Unpack the
  [release bundle](#bundled-libmpv) and copy the DLLs in its `lib` folder
  **next to the executable** (`target/debug` or `target/release`).

Embedded playback requires libmpv (client API 2). An `mpv` executable alone is
not enough. See [playback](playback.md#native-libmpv).

## Everyday commands

Run these from the repository root:

```sh
cargo run -p kinema-desktop --locked                 # debug build, data in ./data/
cargo run -p kinema-desktop --release --locked       # native app directories

# Required before merging
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# UI interaction tests and the lab binary
cargo clippy -p kinema-desktop --all-targets --features ui-probe-test --locked -- -D warnings
cargo test -p kinema-desktop --features ui-probe-test --locked

# Design-token / layer scan only
cargo test -p kinema-desktop --test design_tokens --locked

# Domain-only work (no native deps)
cargo clippy -p kinema-core --all-targets --locked -- -D warnings
cargo test -p kinema-core --locked
```

### Testing rules

- **Add focused tests for domain rules and failure paths.** Pure policies are
  tested in `kinema-core`. Adapters are tested against loopback HTTP fixtures
  and synthetic databases.
- **Never touch user data in tests.** Do not use `data/catalog.sqlite3`, real
  settings, the keyring or provider accounts.
- **Ignored native tests** (real libmpv and GPU) are opt-in. Run them one at a
  time (`--exact --test-threads=1`), and never alongside GUI work.
- Passing compilation, unit tests or fixtures **does not prove** OS, provider or
  playback support. Do not record it as if it did.

## Environment variables

| Variable | Effect |
| --- | --- |
| `RUST_LOG` | Overrides the log filter. For example, `RUST_LOG=kinema_desktop=debug`. It is the only log setting |
| `MPV_LIBRARY_PATH` | Full path to the libmpv shared library |
| `WGPU_VALIDATION=1` | Turns on WGPU/Vulkan API validation and debug labels (wgpu's `InstanceFlags::debugging()`). Off by default in every build profile, debug included, because it costs every frame (vendored patch 0014). Use it when you touch GPU code, and for native player probes, whose GPU-error guard only sees validation errors when it is on. The other `WGPU_*` flag variables (`WGPU_GPU_BASED_VALIDATION`, …) still apply |
| `KINEMA_PLAYER_DIAGNOSTICS=1` | Opt-in acquisition and render cadence summaries (target `kinema_desktop::media_performance`). Off by default because it costs extra timers and log volume. Diagnostic counters for "accepted image" FPS count UI-accepted frames, not displayed frames |

Logs go to stderr and to `kinema.YYYY-MM-DD` in the [logs
location](data.md#locations), keeping 7 files (`./data/logs/` in development). The privacy rules are in
[providers](providers.md#logging-and-privacy).

## UI probe and design lab

The `ui-probe` binary is the offline native lab. It uses synthetic in-memory
state, opens no production services, credentials or user database, and never
starts a real player.

```sh
cargo run -p kinema-desktop --bin ui-probe --features ui-probe --locked -- --lab --scene browse
# Options: --light, --reduce-motion, --size WxH, --density pointer|touch|tv
#          --frame client|client-tiled|caption|traffic-lights|native (or KINEMA_LAB_FRAME)
```

`--lab` also keeps the `player-*` fixtures open, so the UI driver can sweep them.

The scenes include `components`, `browse`, `menus`, `sheet`, `detail`,
`series`, `series-streams`, `states`, `tokens`, `density` and `motion`, plus `detail-live-*`
fixtures, `player-subtitles` (drop hint and subtitle notice held on screen),
`player-tracks` (subtitle menu over messy real-world track metadata),
`player-search*` (online subtitle sheet: results, loading, empty, quota, no key, key rejected, typed title),
`player-dock`, `player-dock-busy`, `player-dock-failure` (Next/Previous states and the failure notice), `player-dock-live` (enabled controls with the scrub preview), `player-buffering` (the stall spinner) and `player-up-next` (the end-of-file card) and `player-up-next-early` (the card ahead of the end),
and `player`/`player-native` (real libmpv on supplied media,
`--smoke-seconds` 1–15). The full list is in `design_lab.rs` and
`bin/ui-probe.rs`. **Add a scene or row for every new component or visual
token.**

Production scenes (`*-live`, settings) open with client decorations like the
app. Xvfb has no compositor, so it keeps server decorations and the frame is
`Native`; `--frame` (or `KINEMA_LAB_FRAME` for the driver) forces a frame kind
to draw the title bar, controls and rounded panel. The lab prints a
`lab frame:` line with the decorations the platform granted.

Never capture the user's desktop. Lab captures are candidates for review, not
baselines. A visual-baseline pipeline is a
[proposal](../proposals/visual-baselines.md).

### UI driver

The project skill `qa-utils` (`.nerve/skills/qa-utils/`) holds the UI driver,
`scripts/uidriver.py`. It drives a lab scene the way Puppeteer drives a web
page: accessibility tree, real mouse and keyboard input, resizing,
screenshots, screen recordings, image diffs, and layout audits at phone,
tablet, TV and desktop sizes. Its `SKILL.md` is the usage guide. It runs on
Linux only.

- **Isolation.** Each session gets a private Xvfb, a private session D-Bus with
  no service activation, a private AT-SPI bus and a temporary HOME. It never
  uses the user's display, buses or data. Output goes to `target/ui-driver/`.
- **The tree is the accessibility tree.** GPUI reports elements with an `id`
  and a `role` to AccessKit, which exposes them over AT-SPI. The driver needs
  no app hooks, but an element without a role and an accessible name can't be
  found or audited, just as a screen reader can't see it.
- `agent-desktop` can reach the window over the same bus, but its `snapshot` and
  `screenshot` refuse AccessKit windows (unproven window identity), so the
  driver reads AT-SPI itself.
- **The lab window is focused.** There is no window manager in the private
  Xvfb, and GPUI caps inactive windows at 30 fps, so the driver sets X input
  focus on the window it starts and on every window it switches to. Lab
  recordings then show up to 60 distinct frames per second
  (`frames VIDEO --rate`). On a large window the Xvfb present path can still
  limit the rate (about 30 fps at 1440×900 on the reference laptop), so judge
  smoothness at 1024×640 or smaller.
- Audits and captures are review evidence, not baselines or proof that a
  platform is supported. `test_uidriver.py` tests the driver's pure logic in CI.

## Vendored patches

GPUI 0.3.9 cannot present externally produced GPU textures, cannot hide
individual windows, does not expose key repeat, cannot hide the pointer on
request, turns on Vulkan validation in every debug build and drops the
accessibility nodes of reused cached views. Kinema therefore owns **reproducible patches** for `gpui-pre`, `gpui-pre-wgpu`, `gpui-pre-apple`,
`gpui-pre-windows` and `wgpu-hal`. They are applied through root
`[patch.crates-io]` to sources in `vendor/`.

| Patch | Adds |
| --- | --- |
| 0001–0005 | GPU-surface ownership and presentation, shared WGPU context and queue gate, Windows HWND WGPU adapter, Apple surface path, Vulkan external-semaphore extensions |
| 0010–0011 | `Window::{hide_window, show_window}` for close-to-background |
| 0012 | `KeystrokeEvent::is_held` (native key-repeat state) |
| 0013 | `App::hide_cursor_until_mouse_moves` (pointer hiding over idle video) |
| 0014 | Opt-in WGPU validation (`WGPU_VALIDATION=1`) instead of on in every debug build |
| 0015 | Reused cached views keep their accessibility nodes, focus and actions; test windows can activate accessibility (`VisualTestContext::{simulate_a11y_activation, a11y_tree, simulate_a11y_action}`) |

`vendor/souvlaki` is a separate media-controls fork, documented in
`vendor/souvlaki/KINEMA-PATCH.md`.

Rules:

- **MUST: never edit registry sources,** and never require a wrapper workspace.
  `cargo run -p kinema-desktop --locked` must work as is. *Why:* edits to the
  registry cache are invisible to other machines and CI, so builds stop being
  reproducible.
- Verify with `python3 -B vendor/verify.py`. When you change a patch, review the
  patch hashes, the patched sources, the source inventory and the lockfile
  together. Never update inventories just to silence a failure.
- The API and synchronization constraints are in
  [`vendor/patches/README.md`](../../vendor/patches/README.md). Read them before
  touching GPU-surface code.

## CI

`.github/workflows/ci.yml` runs in two tiers, and macOS runs only in
Release: Cut. Obsolete PR runs are cancelled. Changes only under `docs/` start no run.

| Job | Pull request | Push to `main`, manual run, Release: Cut |
| --- | --- | --- |
| `assets` | `packaging/test_assets.py`, `packaging/test_release.py`, UI-driver tests, desktop-file and AppStream validation, release tarball layout (stub binary) | Same |
| `fmt` | `cargo fmt --check` | Same |
| `native` (Ubuntu 24.04) | Strict clippy (default and `ui-probe-test`), the workspace tests, one ignored libmpv smoke test (CPU render only) | Same |
| `native` (Windows 2025) | Both clippy runs only, which catch `cfg`-gated compile breaks | Same as Ubuntu |
| `native` (macOS 15) | Not run | Release: Cut only (including dry runs): same as Ubuntu |

- **One test build.** `cargo test --workspace --features
  kinema-desktop/ui-probe-test` covers the default-feature tests and the GPUI
  interaction and layout tests. `ui-probe-test` only adds tests and test
  support, so a separate default-feature test build would rerun a subset.
  Don't gate a test on `not(feature = "ui-probe…")`: CI would never run it.
- **Windows-only test failures show up after merge.** A push to `main` runs
  every test on Linux and Windows; fix a failure there right away. For risky
  platform code, run the workflow by hand on the branch
  (`gh workflow run ci.yml --ref BRANCH`) before you merge.
- **macOS failures, even compile breaks, show up at release cut.** Hosted macOS
  runners are short on capacity, so no other run uses them. To check macOS
  earlier, do a [dry-run cut](#releases) on the branch.
- **Caches.** CI installs libmpv and FFmpeg only where tests run. Windows and
  macOS test the [libmpv that releases bundle](#bundled-libmpv). Windows
  downloads are pinned and checked with SHA-256. Compilation is cached in two
  layers: `rust-cache` (registry dependencies) and `sccache` (also the vendored
  path crates, which `rust-cache` rebuilds). Keep `sccache` at 0.20.0 or later:
  older versions exceed Windows' command-line limit on `kinema-desktop`. Only pushes to `main` write either
  cache. Other runs read them, so per-PR copies cannot evict main's caches
  under GitHub's 10 GB limit. CI disables incremental builds and debug
  symbols. To reproduce a failure locally, unset those variables.

**Hosted CI does not qualify GUI rendering, GPU-surface output, HDR, the
keyring or providers.** Run `actionlint` after you edit a workflow.

## Platform status

A cell moves past "Unqualified" or "Compiles only" only with a completed run of
the [qualification runbook](qualification-runbook.md) on that OS, linked from
the change. CI results never count as qualification.

| Area | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Build + unit tests (CI) | ✓ | ✓ | Release cuts only |
| Hands-on GUI use | ✓ (Wayland/X11) | — | — |
| Embedded GPU-surface playback | Scoped SDR tests on Intel/Mesa | Compiles only | Compiles only |
| Client window frame (header as title bar) | Wayland (KDE): Client; X11 with a compositor: Client; X11 without one (Xvfb): falls back to server decorations | Unqualified (caption buttons drawn) | Unqualified (traffic-light origin unverified) |
| Keyring, tray, media keys, inhibition | Scoped | Unqualified | Unqualified |
| HDR | Rejected by design | Rejected | Rejected |

> **Known debt:** on non-Unix systems, settings writes don't sync the parent
> directory, so a crash right after saving can lose the change. Fix:
> [cross-platform qualification](../proposals/cross-platform-qualification.md).

Other known gaps: upstream `LinuxPlatform::activate` does nothing (window-level
activation does the real work). Wayland can't hide the main window. See
[cross-platform qualification](../proposals/cross-platform-qualification.md).

## Packaging

`packaging/` holds the Linux `.desktop` and AppStream metadata (app ID
`dev.tlmtech.kinema`, binary `kinema-desktop`), the icon generator (see
[brand](brand.md)), `packaging/linux/make-tarball.sh` and `packaging/release.py`
(release versioning and the Windows and macOS archives). Releases publish
portable archives only. There is no Windows installer or embedded EXE icon, no
Developer ID signing or notarization, and no AppImage or Flatpak. See
[desktop releases](../proposals/desktop-releases.md).

### Releases

A release takes two manual steps, and nothing is built twice. **Release: Cut**
(`.github/workflows/release-cut.yml`) tests and packages a release commit,
then lands it on `main` and tags it. **Release: Publish**
(`.github/workflows/release-publish.yml`) publishes the draft the cut made.

```sh
gh workflow run release-cut.yml -f version=X.Y.Z               # from main
gh workflow run release-cut.yml --ref BRANCH -f version=X.Y.Z -f dry_run=true
gh workflow run release-publish.yml --ref vX.Y.Z               # after reviewing the draft
```

**Release: Cut** (one at a time):

1. **Prepare.** `packaging/release.py prepare` checks that the version is
   SemVer without a leading `v`, is above the workspace version, and that
   `vX.Y.Z` doesn't exist yet. It then sets `[workspace.package] version` and
   the members' `Cargo.lock` entries. Every crate inherits the workspace version.
2. **Commit.** `release.py commit` creates `release/vX.Y.Z` at the dispatched
   commit and commits the bump through GitHub's `createCommitOnBranch` API.
   GitHub signs that commit, which the `main` ruleset requires.
3. **Test and build, in parallel:**
   - `ci.yml`, called with the commit as `ref`, runs the full tier on all
     three OSes.
   - Release builds (`cargo build -p kinema-desktop --release --locked`) run
     on Ubuntu 24.04, Windows 2025 and macOS 15 **without rust-cache or
     sccache**, because a cache must never reach a published binary.
   - Each build checks that the executable doesn't link libmpv, FFmpeg or ANGLE
     (they are loaded at run time). Windows and macOS then fetch the pinned
     [libmpv bundle](#bundled-libmpv), and each build packages its archive.
4. **Finalize**, only when everything passed and `dry_run` is off. It runs in
   the `release` environment, which allows only `main` and `v*` tags.
   - Writes one `SHA256SUMS` for the three archives and verifies it.
   - Fast-forwards `main` to the release commit with the workflow token. This
     fails if `main` moved during the run; then cut again from the new `main`.
   - Creates the lightweight tag `vX.Y.Z` on that commit.
   - Creates a **draft** GitHub release with the archives, an install note and
     generated notes.

   Every step is idempotent: if finalize fails partway, use **Re-run failed
   jobs**. A fresh cut of the same version fails, because `main` already
   carries it.
5. **Clean up.** `release/vX.Y.Z` is deleted whether the run passed, failed or
   was a dry run.

A dry run may start from any branch and stops before finalize, so you can try
packaging or workflow changes without releasing.

**Release: Publish** runs on the tag. It rebuilds nothing.

- It refuses to publish unless the tag is on `main`, matches the workspace
  version, and has a draft release holding exactly the three archives and a
  matching `SHA256SUMS`.
- It then publishes the draft. `0.*` and `-suffixed` versions become
  prereleases; any other version becomes the latest release.

**Assets** (`release.py asset_names` is the list both workflows check):

- `kinema-VERSION-linux-x86_64.tar.gz`, from `packaging/linux/make-tarball.sh`.
  It has a `bin/` + `share/` prefix layout: the binary, desktop entry,
  AppStream metadata and hicolor icons, as in
  [`packaging/README.md`](../../packaging/README.md).
- `kinema-VERSION-windows-x86_64.zip`, holding `kinema-desktop.exe` with
  `libmpv-2.dll`, `libEGL.dll` and `libGLESv2.dll` beside it.
- `kinema-VERSION-macos-arm64.zip`, holding `Kinema.app` with libmpv in
  `Contents/Frameworks`. Its `Info.plist` has
  bundle ID `dev.tlmtech.kinema`, the ICNS icon and macOS 15 as the minimum
  version, and the bundle is ad-hoc signed.
- `SHA256SUMS`.

Each archive also contains `LICENSE`, `NOTICE` and a `README.txt`, and the
Windows and macOS archives a `licenses` folder for the bundled libraries. Archives
are reproducible: sorted entries and `SOURCE_DATE_EPOCH` timestamps.

Rules:

- **MUST: bundle only LGPL builds of libmpv and FFmpeg**, as separate files
  that users can replace, and publish their complete source. See
  [bundled libmpv](#bundled-libmpv).
- **Builds are unsigned.** Gatekeeper and SmartScreen warn on first launch,
  and the macOS README explains how to allow the app.
- The Linux binary is built against Ubuntu 24.04's glibc (2.39). A release is
  not qualification: it is only as supported as the
  [platform status](#platform-status) says.

### Bundled libmpv

Windows and macOS releases include libmpv, so users install nothing. Windows
also gets ANGLE. Linux uses the distribution's libmpv.

- **Sources.** `packaging/native/sources.json` pins every library by version and
  SHA-256. `packaging/native/build.py` links them into one libmpv: Windows is
  cross-compiled on Linux with a pinned llvm-mingw, macOS is built natively.
  ANGLE is a pinned third-party build, because building it needs Chromium's
  toolchain.
- **Checks.** The build fails if FFmpeg isn't LGPL 2.1, if libmpv imports
  anything the OS doesn't provide, or if it lacks the GPU decoding interop
  (`d3d11-egl`, VideoToolbox with OpenGL). *Why:* the player has no software
  fallback, so without the interop libmpv loads but never plays. mpv's own LGPL
  Windows build has this gap.
- **Publishing.** A `native-MPVVERSION-REVISION` tag runs
  `.github/workflows/native-libs.yml`, which publishes the bundles and their
  source archives as a prerelease. `packaging/native/bundle.json` pins those
  files, and CI and Release: Cut download them from there.
- **MUST: never delete or replace a `native-*` prerelease** that a published
  Kinema release used. It holds the source that the LGPL requires.

To update a library: change its pin in `sources.json` and raise `revision` (or
reset it to 1 for a new mpv version). Open a PR, which builds both bundles.
Push the tag, then put the new tag and hashes in `bundle.json`. Update FFmpeg
and mpv for security fixes: users no longer get those from their system.

For local use on Windows or macOS (`macos` instead of `windows` there):

```sh
python packaging/release.py native windows native
```

**Licensing (decided 2026-12-29).** Kinema stays Apache-2.0. It loads the LGPL
libraries at run time, users can replace them or set `MPV_LIBRARY_PATH`, and
each archive carries the license texts and a link to the source. GPL builds are
not allowed, because they would put the combined download under GPL terms. The
LGPL does not cover codec patents (H.264, HEVC, AAC and others); the maintainer
accepted that distributing FFmpeg's decoders carries this risk.

One-time setup (already done for `ThilinaTLM/kinema`):

- The **`main` ruleset** blocks deletion and force pushes and requires linear
  history and signed commits. It has no pull-request rule, so the workflow
  token can fast-forward `main` to the API-signed release commit.
- The **`release` environment** is limited to the `main` branch and `v*` tags.
  Add required reviewers to it to get an approval step before `main` moves
  and before publishing.
- **Optional hardening:** create a GitHub App with Contents read/write and set
  the `release` environment variable `RELEASE_APP_CLIENT_ID` and secret
  `RELEASE_APP_PRIVATE_KEY`. Then add a `refs/tags/v*` ruleset that restricts
  creation, update and deletion, with the app as its only bypass actor. The cut
  creates tags with the app token whenever it is configured.

## Change risk

- **High: vendored patches.** Review the patch hashes, sources, inventory and
  lockfile together.
- **Medium: toolchain or dependency bumps.** Run every check on all three OSes:
  do a dry-run cut on the branch, because PRs test only on Linux and `ci.yml`
  alone never runs macOS.
- **Medium: release workflows and `packaging/release.py`.** Do a dry-run cut
  on the branch before merging.
- **Low: CI caching and lab tooling.**
