**Before you change things**

- Read `docs/architecture/README.md` (principles, change risk) and `docs/architecture/glossary.md` before a design change, then the architecture page for the area you touch.
- Take extra care with high-risk areas: the SQLite schema, migrations and personal records; credentials and logging; GPU-surface interop and the patches in `vendor/`.
- Put new ideas and unbuilt work in `docs/proposals/`. When a proposal ships, move its lasting rules into `docs/architecture/` and delete it. Update the affected architecture pages in the same change as the behavior.

**Design rules**

- Prefer clean designs over compatibility shims. Older `catalog.sqlite3` versions still upgrade in place through tested migrations. Do not migrate legacy C++ app data (`~/.config/kinemarc`, `kinema.db`, keyring entries) or other data listed in `docs/architecture/data.md#incompatible-data`; the startup check deletes it only with the user's consent.
- Keep domain types and pure policies in `kinema-core`, and GPUI and platform code in `kinema-desktop`. Add no framework layer or subsystem that no shipped feature uses.
- Build UI directly on `gpui` (package `gpui-pre =0.3.9`) and `gpui_platform`. Components go in `crates/kinema-desktop/src/ui/{theme,motion,primitives,blocks,views}` and orchestration in `crates/kinema-desktop/src/controllers`. Read `docs/architecture/design-system.md` and `docs/architecture/ui.md` before UI work. Do not bring back a legacy UI, a UI version switch or `gpui-kit`.
- Put style values (`px(..)`, colors, opacity, durations, GPUI shorthand sizing) in `ui/theme` and animate only through `ui::motion` presets. `cargo test -p kinema-desktop --test design_tokens --locked` enforces this; a same-line `// token-exempt: <reason>` is the rare escape.
- Target Windows, macOS and Linux, with no KDE dependencies. Make no assumptions about platform paths, shells or file lifetimes, and launch external players with argument lists.
- Keep blocking I/O, SQL, network waits and decoding out of UI rendering. Give every background task an owner, cancel obsolete work, and reject stale results with generations.
- Keep credentials in OS secure storage only, never in settings, databases, manifests or logs. Show a service failure as a failure, not as an empty result.

**Embedded playback and vendored patches**

- Embedded mpv uses the GPU-surface path (default Cargo feature `gpu-surface`); it is the only embedded renderer.
- `cargo run -p kinema-desktop --locked` must work from the root as is. Change GPUI/HAL behavior through the patches in `vendor/` (verify with `python3 -B vendor/verify.py`), never by editing registry sources or adding a wrapper workspace, because neither is reproducible on other machines or in CI.

**Testing and evidence**

- Add focused tests for domain rules and failure paths. Use synthetic databases and loopback fixtures; tests must never touch `data/catalog.sqlite3`, real settings, the keyring or provider accounts, because those hold the user's own data.
- Check GUI changes, including layout at phone, tablet and TV sizes, with the `qa-utils` skill. It runs only on Linux; on another OS, report the GUI check as not done. Give every interactive element an `.id(..)`, a `.role(..)` and an accessible name, because that tree is all the skill's driver and screen readers can see.
- Claim provider, playback or OS support only with native evidence. A compiling scaffold, a passing test or a Linux capture is not evidence; Windows, macOS and HDR are unqualified.

**Before you finish**

- Run from the repository root (skip the cargo checks for docs-only changes):
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked --features kinema-desktop/ui-probe-test` (covers the default-feature and UI interaction tests)
  - For UI changes, also `cargo clippy -p kinema-desktop --lib --bin ui-probe --features ui-probe-test --locked -- -D warnings`.
- Prerequisites and core-only checks are in `docs/architecture/development.md`.
- Commit intentional `Cargo.lock` changes; keep shared dependency versions in the root `Cargo.toml`.

**Git**

- Work on a branch in the current checkout; create a worktree (under `./.nerve/worktrees/`) only when asked, or when the checkout has unrelated uncommitted changes or another agent working in it.
- After opening a PR, watch its checks until they finish (`gh pr checks --watch`) and fix failures. PR checks only lint on Windows and skip macOS, so for risky platform code also run the full Windows tests with `gh workflow run ci.yml --ref BRANCH`, or cover macOS too with a dry-run release cut (`docs/architecture/development.md#releases`).
