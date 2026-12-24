#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Regenerate the Lamp icon set in crates/kinema-desktop/assets/icons-lamp/.

Requires only Python 3. Downloads the pinned Phosphor core npm package (MIT)
into target/lamp-asset-cache/ and checks its SHA-256 and npm SHA-512 integrity
before use. Generation is explicit, never a Cargo build step.

Each Kinema glyph is written as `<name>.<weight>.svg` for the weights regular,
light, bold and fill, plus `<name>.duotone-bg.svg` (the 20 % opacity layer,
drawn opaque) and `<name>.duotone-fg.svg` (the remaining paths). Every SVG is
normalized to `viewBox="0 0 256 256" fill="currentColor"` with only `<path d>`
children: no ids, metadata or opacity, because GPUI renders an SVG as one
tinted alpha mask. The README and LICENSE-phosphor.txt are written as well.
See docs/proposals/design-language/README.md (Assets).
"""

import base64
import hashlib
import io
from pathlib import Path
import shutil
import sys
import tarfile
import urllib.request
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/kinema-desktop/assets/icons-lamp"
CACHE = ROOT / "target/lamp-asset-cache/icons"

PHOSPHOR_VERSION = "2.1.1"
PHOSPHOR_URL = f"https://registry.npmjs.org/@phosphor-icons/core/-/core-{PHOSPHOR_VERSION}.tgz"
PHOSPHOR_SHA256 = "313332be6190b724da24107addd781799b48bf76b13963f24501112ffe1baadd"
PHOSPHOR_SHA512 = (
    "v4ARvrip4qBCImOE5rmPUylOEK4iiED9ZyKjcvzuezqMaiRASCHKcRIuvvxL/twvLpkfnEODCOJp5dM4eZilxQ=="
)

WEIGHTS = ("regular", "light", "bold", "fill")
SVG_NS = "http://www.w3.org/2000/svg"

# Kinema glyph name -> (Phosphor name, note). Kinema names are stable; the
# Phosphor source can change when a glyph is redrawn.
GLYPHS = {
    # Existing IconName glyphs (crates/kinema-desktop/src/ui/primitives/icon.rs).
    "arrow-left": ("arrow-left", ""),
    "arrow-up": ("arrow-up", ""),
    "bell": ("bell", ""),
    "bookmark": ("bookmark-simple", "Off = regular, saved = fill"),
    "caret-down": ("caret-down", "Lucide chevron-down"),
    "caret-left": ("caret-left", "Lucide chevron-left"),
    "caret-right": ("caret-right", "Lucide chevron-right"),
    "caret-up": ("caret-up", "Lucide chevron-up"),
    "check": ("check", ""),
    "check-circle": ("check-circle", ""),
    "circle": ("circle", "Unchecked step and radio"),
    "circle-dot": ("radio-button", "Current step and selected radio"),
    "close": ("x", ""),
    "compass": ("compass", ""),
    "copy": ("copy", ""),
    "download": ("download-simple", ""),
    "error": ("warning-circle", ""),
    "external-link": ("arrow-square-out", ""),
    "film": ("film-strip", ""),
    "filters": ("sliders-horizontal", ""),
    "folder": ("folder-open", ""),
    "fullscreen": ("corners-out", ""),
    "fullscreen-exit": ("corners-in", ""),
    "info": ("info", ""),
    "key": ("key", ""),
    "keyboard": ("keyboard", ""),
    "layers": ("stack", ""),
    "library": ("books", ""),
    "menu": ("list", ""),
    "minus": ("minus", ""),
    "more": ("dots-three", ""),
    "pause": ("pause", ""),
    "play": ("play", ""),
    "plus": ("plus", ""),
    "power": ("power", ""),
    "refresh": ("arrows-clockwise", ""),
    "search": ("magnifying-glass", ""),
    "seek-back": ("arrow-counter-clockwise", ""),
    "seek-forward": ("arrow-clockwise", ""),
    "settings": ("gear-six", ""),
    "skip-back": ("skip-back", ""),
    "skip-forward": ("skip-forward", ""),
    "sort": ("sort-descending", ""),
    "heart": ("heart", "Favorite; fill when on"),
    "star": ("star", "Rating; fill for the filled star"),
    "stop": ("stop", ""),
    "timer": ("timer", ""),
    "transfers": ("arrows-down-up", "TODO: Kinema redraw"),
    "tv": ("television-simple", ""),
    "volume": ("speaker-high", ""),
    "volume-muted": ("speaker-x", ""),
    "warning": ("warning", ""),
    "zap": ("lightning", ""),
    # Additional glyphs drawn on the Lamp board (board.html ICONS).
    "cloud-download": ("cloud-arrow-down", "Board"),
    "eye": ("eye", "Board"),
    "eye-off": ("eye-slash", "Board"),
    "grid": ("squares-four", "Board"),
    "history": ("clock-counter-clockwise", "Board"),
    "monitor-play": ("monitor-play", "Board"),
    "sparkle": ("sparkle", "Board"),
    "subtitles": ("subtitles", "Board"),
    "user": ("user", "Board"),
    # Client-side window controls (header title bar).
    "window-maximize": ("square", "Window control"),
    "window-restore": ("copy-simple", "Window control"),
    # Settings sidebar and reorderable lists (docs/proposals/settings-redesign.md).
    "appearance": ("circle-half", "Settings"),
    "database": ("database", "Settings"),
    "grip": ("dots-six-vertical", "Drag handle"),
    "plugs": ("plugs-connected", "Settings"),
}

# IconName variant -> (Kinema glyph, style). Two variants become styles.
ICON_NAMES = {
    "ArrowLeft": ("arrow-left", "regular"),
    "Bookmark": ("bookmark", "regular"),
    "Check": ("check", "regular"),
    "CircleCheck": ("check-circle", "regular"),
    "Circle": ("circle", "regular"),
    "CircleDot": ("circle-dot", "regular"),
    "ChevronDown": ("caret-down", "regular"),
    "ChevronLeft": ("caret-left", "regular"),
    "ChevronRight": ("caret-right", "regular"),
    "ChevronUp": ("caret-up", "regular"),
    "Close": ("close", "regular"),
    "Copy": ("copy", "regular"),
    "Download": ("download", "regular"),
    "ExternalLink": ("external-link", "regular"),
    "Film": ("film", "regular"),
    "Folder": ("folder", "regular"),
    "Info": ("info", "regular"),
    "Key": ("key", "regular"),
    "Menu": ("menu", "regular"),
    "MoreHorizontal": ("more", "regular"),
    "Play": ("play", "fill"),
    "Pause": ("pause", "fill"),
    "Volume": ("volume", "regular"),
    "VolumeMuted": ("volume-muted", "regular"),
    "Fullscreen": ("fullscreen", "regular"),
    "ExitFullscreen": ("fullscreen-exit", "regular"),
    "SeekBack": ("seek-back", "regular"),
    "SeekForward": ("seek-forward", "regular"),
    "SkipBack": ("skip-back", "fill"),
    "SkipForward": ("skip-forward", "fill"),
    "Minus": ("minus", "regular"),
    "Plus": ("plus", "regular"),
    "Power": ("power", "regular"),
    "Refresh": ("refresh", "regular"),
    "Search": ("search", "regular"),
    "Settings": ("settings", "regular"),
    "Heart": ("heart", "regular"),
    "Star": ("star", "regular"),
    "Stop": ("stop", "fill"),
    "Transfers": ("transfers", "regular"),
    "Tv": ("tv", "regular"),
    "Warning": ("warning", "regular"),
    "Error": ("error", "regular"),
    "Compass": ("compass", "regular"),
    "Library": ("library", "regular"),
    "Filters": ("filters", "regular"),
    "Layers": ("layers", "regular"),
    "Zap": ("zap", "regular"),
    "ArrowUp": ("arrow-up", "regular"),
    "Sort": ("sort", "regular"),
    "Keyboard": ("keyboard", "regular"),
    "Timer": ("timer", "regular"),
    "Bell": ("bell", "regular"),
    "CloudDownload": ("cloud-download", "regular"),
    "Eye": ("eye", "regular"),
    "EyeOff": ("eye-off", "regular"),
    "Grid": ("grid", "regular"),
    "History": ("history", "regular"),
    "MonitorPlay": ("monitor-play", "regular"),
    "Sparkle": ("sparkle", "regular"),
    "Subtitles": ("subtitles", "regular"),
    "User": ("user", "regular"),
    "WindowMaximize": ("window-maximize", "regular"),
    "WindowRestore": ("window-restore", "regular"),
    "Appearance": ("appearance", "regular"),
    "Database": ("database", "regular"),
    "Grip": ("grip", "regular"),
    "Plugs": ("plugs", "regular"),
}

TODO = [
    "**Logo mark**: the Kinema K/play mark is not a Phosphor glyph; draw it on "
    "the 256 grid from `assets/brand/dev.tlmtech.kinema-symbolic.svg`.",
    "**transfers**: Phosphor `arrows-down-up` reads as sorting; redraw as a "
    "Kinema transfers glyph (down arrow into a tray with an up arrow).",
    "**Quality marks** (4K, HDR, Dolby Vision, Atmos): badges set in Archivo "
    "Expanded for now; draw glyphs only if badges prove too wide.",
]


def fetch():
    path = CACHE / f"phosphor-core-{PHOSPHOR_VERSION}.tgz"
    if not path.is_file():
        CACHE.mkdir(parents=True, exist_ok=True)
        print(f"download {PHOSPHOR_URL}")
        with urllib.request.urlopen(PHOSPHOR_URL) as response:
            path.write_bytes(response.read())
    data = path.read_bytes()
    sha256 = hashlib.sha256(data).hexdigest()
    sha512 = base64.b64encode(hashlib.sha512(data).digest()).decode()
    if sha256 != PHOSPHOR_SHA256 or sha512 != PHOSPHOR_SHA512:
        sys.exit(f"Phosphor package hash mismatch: sha256 {sha256}")
    return data


def paths(svg):
    root = ET.fromstring(svg)
    if root.get("viewBox") != "0 0 256 256":
        raise ValueError("unexpected viewBox")
    out = []
    for element in root:
        if element.tag != f"{{{SVG_NS}}}path" or set(element.attrib) - {"d", "opacity"}:
            raise ValueError(f"unexpected element {element.tag} {element.attrib}")
        out.append((element.get("d"), element.get("opacity")))
    return out


def svg(ds):
    body = "".join(f'<path d="{d}"/>' for d in ds)
    return f'<svg xmlns="{SVG_NS}" viewBox="0 0 256 256" fill="currentColor">{body}</svg>\n'


def readme():
    rows = "\n".join(
        f"| `{name}` | [`{source}`](https://phosphoricons.com/?q={source}) | {note} |"
        for name, (source, note) in sorted(GLYPHS.items())
    )
    variants = "\n".join(
        f"| `IconName::{variant}` | `{glyph}.{style}.svg` |"
        for variant, (glyph, style) in ICON_NAMES.items()
    )
    todo = "\n".join(f"- {item}" for item in TODO)
    return f"""# Lamp icons

Generated by `packaging/generate-lamp-icons.py`; do not edit by hand. Source:
Phosphor core {PHOSPHOR_VERSION} (MIT, `@phosphor-icons/core` npm package,
`{PHOSPHOR_URL}`, SHA-256 `{PHOSPHOR_SHA256}`). License: `LICENSE-phosphor.txt`.

Each glyph ships as `<name>.regular.svg`, `<name>.light.svg`, `<name>.bold.svg`,
`<name>.fill.svg`, and duotone as two layers: `<name>.duotone-bg.svg` (the
upstream 20 % opacity shape, drawn opaque; tint it at 20 % or with a wash
color) and `<name>.duotone-fg.svg` (the outline; usually the regular
weight, but Phosphor draws some duotone outlines separately). All files are
`viewBox="0 0 256 256" fill="currentColor"` with bare `<path d>` children.

Phosphor glyphs are filled outlines, so each renders as one GPUI alpha mask.
Weight per size (design language): pointer 16 px Regular, touch 20 px
Regular, TV 24 px Bold; "on" states use Fill; duotone is for empty states.
For line glyphs (arrows, carets, check, close, plus, minus, more, menu,
fullscreen) Phosphor's Fill is a boxed variant: a filled tile with the glyph
knocked out. Don't use it as an "on" state.

The Lamp fonts have no ★ (U+2605); draw ratings with the `star` glyph.

## Glyphs

| Kinema | Phosphor | Note |
| --- | --- | --- |
{rows}

## `IconName` mapping

One `IconName` per glyph; the file is its default style (`Icon` picks the
weight per size and density, and `IconStyle::Fill`/`Duotone` per state).
Saved and rated states use Fill (`Icon::filled`, `Button` toggled on).
Transport controls (play, pause, skip, stop) default to Fill, as on the board.

| IconName | Default file |
| --- | --- |
{variants}

## TODO: Kinema redraws

{todo}
"""


def main():
    with tarfile.open(fileobj=io.BytesIO(fetch()), mode="r:gz") as archive:

        def member(path):
            return archive.extractfile(f"package/{path}").read()

        if OUT.exists():
            shutil.rmtree(OUT)
        OUT.mkdir(parents=True)
        # Upstream ships CRLF; store LF so checkouts and regeneration agree.
        (OUT / "LICENSE-phosphor.txt").write_bytes(member("LICENSE").replace(b"\r\n", b"\n"))
        count = 0
        for name, (source, _) in GLYPHS.items():
            for weight in WEIGHTS:
                suffix = "" if weight == "regular" else f"-{weight}"
                layers = paths(member(f"assets/{weight}/{source}{suffix}.svg"))
                assert all(opacity is None for _, opacity in layers), (source, weight)
                (OUT / f"{name}.{weight}.svg").write_text(svg(d for d, _ in layers))
                count += 1
            layers = paths(member(f"assets/duotone/{source}-duotone.svg"))
            bg = [d for d, opacity in layers if opacity is not None]
            fg = [d for d, opacity in layers if opacity is None]
            assert bg and fg, f"{source} duotone needs both layers"
            (OUT / f"{name}.duotone-bg.svg").write_text(svg(bg))
            (OUT / f"{name}.duotone-fg.svg").write_text(svg(fg))
            count += 2
    for glyph, style in ICON_NAMES.values():
        assert (OUT / f"{glyph}.{style}.svg").is_file(), (glyph, style)
    (OUT / "README.md").write_text(readme())
    print(f"{len(GLYPHS)} glyphs, {count} SVGs in {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
