# Repository-owned GPUI/HAL build inputs

Root Cargo uses these exact crates.io releases through `[patch.crates-io]`.
`cargo run -p kinema-desktop --locked` requires no preparation, target-directory
sources, registry modification, or global Cargo configuration. The desktop/backend
feature is `gpu-surface` (default-on); the patched upstream API feature retains
its internal name `gpu-video-experiment`. That spelling does not make the normal
embedded path an experimental app setting.

| Directory | Release | Upstream license |
| --- | --- | --- |
| gpui-pre | 0.3.9 | Apache-2.0 |
| gpui-pre-wgpu | 0.3.9 | Apache-2.0 |
| gpui-pre-apple | 0.3.9 | Apache-2.0 |
| gpui-pre-windows | 0.3.9 | Apache-2.0 |
| wgpu-hal | 29.0.4 | MIT OR Apache-2.0 |

Sources were extracted directly from cached `.crate` archives after authenticating
SHA-256 against the pre-promotion root Cargo.lock, then patched with zero fuzz.
`provenance.json` records original archive identities/checksums and patch hashes;
`sources.sha256.json` records every resulting source file. All archive assets,
examples, manifests, license texts, and platform build inputs are retained. Cargo
registry extraction markers, build outputs, and caches are not included.

GPUI upstream: <https://github.com/zed-industries/zed>, revision
`93d745668805029476e6d7fbb19652116fed51de`. HAL upstream:
<https://github.com/gfx-rs/wgpu>, wgpu-hal 29.0.4. Patches `0001`–`0005` were
promoted unchanged from the GPU experiment. Patches `0010` and `0011` add retained
per-window visibility for the approved close-to-background lifecycle. Patch
`0012` exposes native key-repeat state before action dispatch so player shortcuts
do not infer repeat from layout-dependent key-up names. Patch `0013` exposes
`App::hide_cursor_until_mouse_moves` so the player can hide the pointer over
idle video. Their
headers preserve provenance and license notices; modifications retain upstream
licensing terms. Each crate keeps its original license files.

The separately maintained desktop media-controls fork is documented in
[souvlaki/KINEMA-PATCH.md](souvlaki/KINEMA-PATCH.md); the GPUI/HAL checksum inventory
and reproduction script below cover the five crates in the table.

## Verification and maintenance

From the repository root:

```sh
python3 -B vendor/verify.py
# Optional full offline reproduction; destination MUST NOT already exist:
python3 -B vendor/verify.py --reproduce /path/to/new-directory
```

Reproduction reads only authenticated Cargo archive-cache inputs and writes only
the explicitly new destination. It does not modify this directory or the registry.
Normal Cargo builds do not run either command. Updating patches requires reviewing
the patch hashes, exact patched sources, source inventory, and root lock together.
Do not update these inventory files merely to silence an integrity failure.

## Behavior and limits

The patches add GPUI GPU-surface ownership/presentation APIs, shared WGPU context
and queue synchronization, the Windows HWND WGPU adapter, Apple surface metadata
validation/runtime shader build inputs, and optional Vulkan external-semaphore
extension enablement in HAL. Root catalog enables the relevant GPUI features and
Apple `runtime_shaders`; the latter stitches shader sources at build time and
compiles Metal shaders on the actual Apple runtime, not on a Linux build host.

Promotion changes the supported build entry point, not native qualification.
Windows/macOS runtime/linking/GPU behavior and HDR remain unqualified. Keep the
detailed [API/synchronization constraints](patches/README.md) with these patches.
The experimental harnesses are retired. Use the [root validation instructions](../docs/architecture/development.md#everyday-commands)
and offline `ui-probe` fixture path for new checks, not retired wrapper commands.
No desktop CPU readback fallback is introduced here.

## Retained window visibility

The lifecycle patches add safe `Window::{hide_window,show_window}` façades over
per-window platform operations; they never hide the whole application or destroy
Main's retained native handle. X11 uses checked unmap/map requests, Windows queues
Main-only native show/hide operations, and macOS orders its retained NSWindow
out/front. Independent player windows remain outside these operations. Wayland
returns unsupported rather than manipulating a raw surface: Main offers the
explicit Minimize / Quit / Cancel fallback with taskbar recovery.

The application requires a fresh usable-tray health lease before hiding, restores
Main on observed host loss or health expiry, and keeps adapters under an app-global
owner through bounded Quit teardown. This is lifecycle implementation, not native
shell/host-loss qualification. Windows and Apple cross-target Rust compile checks
do not establish native runtime behavior. See [patch details](patches/README.md#retained-main-window-visibility).
