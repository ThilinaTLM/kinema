#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Regenerate the Lamp design-language fonts in crates/kinema-desktop/assets/fonts/.

Requires Python 3 and fontTools (`python3-fonttools`, or `pip install fonttools`).
Downloads pinned upstream sources into target/lamp-asset-cache/ and checks
their SHA-256 before use. Generation is explicit, never a Cargo build step.

GPUI ignores variable axes (faces load at their default instance) and has no
letter-spacing, so every face ships as a static TTF:

- Mona Sans 400/500/600/700: the unmodified upstream static TTFs from
  github/mona-sans. Its OFL reserves the name "Mona", and instancing or
  subsetting makes a Modified Version that may not use it, so we ship the
  Original Version instead of generating instances.
- Archivo Condensed (wdth 75, wght 800 and 850) and Archivo Expanded
  (wdth 125, wght 650): static instances of google/fonts Archivo[wdth,wght]
  made with fontTools.varLib.instancer, renamed and subset (Latin-focused). Archivo's
  OFL has no Reserved Font Name.
- JetBrains Mono Medium: the unmodified 2.304 release static, matching the
  JetBrainsMono-Regular.ttf already bundled (google/fonts only carries an
  older 2.211 variable font).

See docs/proposals/design-language/README.md (Assets) and NOTICE.
"""

import argparse
import hashlib
import io
from pathlib import Path
import sys
import urllib.request
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parents[1]
FONTS = ROOT / "crates/kinema-desktop/assets/fonts"
CACHE = ROOT / "target/lamp-asset-cache/fonts"

GOOGLE_FONTS = "https://raw.githubusercontent.com/google/fonts/214da10a99e5a6d390cb7465c4bd217f4d3f41ce"
MONA_SANS = "https://raw.githubusercontent.com/github/mona-sans/0f7dc66ddd766605eb0e75c3f47bf9d1dd38ceca"  # tag v2.0.27
JETBRAINS_ZIP = "https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip"

# (cache name, url, sha256)
SOURCES = {
    "Archivo[wdth,wght].ttf": (
        f"{GOOGLE_FONTS}/ofl/archivo/Archivo%5Bwdth,wght%5D.ttf",
        "0e094a7d3c7c4c25cf1310c4b30014f1dae9332220b1c2c88f4fa996f0b05053",
    ),
    "OFL-Archivo.txt": (
        f"{GOOGLE_FONTS}/ofl/archivo/OFL.txt",
        "108b4e57c9c796d3d38d0428ca7ee39de47ad93187302718d9b2d8864b9b716b",
    ),
    "MonaSans-Regular.ttf": (
        f"{MONA_SANS}/fonts/static/ttf/MonaSans-Regular.ttf",
        "ae4eb31f8cd332260a698b6a4391d5fff079e818c152d31d686ac0e1533cc0fa",
    ),
    "MonaSans-Medium.ttf": (
        f"{MONA_SANS}/fonts/static/ttf/MonaSans-Medium.ttf",
        "e5c608f35644eecba539cc37fdaa6cbe04a28ad780f0cfa85637779bdc7ef414",
    ),
    "MonaSans-SemiBold.ttf": (
        f"{MONA_SANS}/fonts/static/ttf/MonaSans-SemiBold.ttf",
        "67636cd715fc8637df3d0f215f478af37924fa3f2c9ee0d3ed8f3147211811f2",
    ),
    "MonaSans-Bold.ttf": (
        f"{MONA_SANS}/fonts/static/ttf/MonaSans-Bold.ttf",
        "5ccaea90ac9d61a1503efb7b138bf4440313e7214432bdaa584189aba177e807",
    ),
    "OFL-MonaSans.txt": (
        f"{MONA_SANS}/OFL.txt",
        "9261dcb61fb5e3c587d50d7a9fdae12bc7422d8822d7ac06b8f34550479575de",
    ),
    "JetBrainsMono-2.304.zip": (
        JETBRAINS_ZIP,
        "6f6376c6ed2960ea8a963cd7387ec9d76e3f629125bc33d1fdcd7eb7012f7bbf",
    ),
}

# Unmodified upstream files: (cache name, member inside a zip or None, output name).
COPIES = [
    ("MonaSans-Regular.ttf", None, "MonaSans-Regular.ttf"),
    ("MonaSans-Medium.ttf", None, "MonaSans-Medium.ttf"),
    ("MonaSans-SemiBold.ttf", None, "MonaSans-SemiBold.ttf"),
    ("MonaSans-Bold.ttf", None, "MonaSans-Bold.ttf"),
    ("OFL-MonaSans.txt", None, "OFL-MonaSans.txt"),
    ("OFL-Archivo.txt", None, "OFL-Archivo.txt"),
    ("JetBrainsMono-2.304.zip", "fonts/ttf/JetBrainsMono-Medium.ttf", "JetBrainsMono-Medium.ttf"),
]

# (output, family, style, wdth, wght, usWidthClass)
INSTANCES = [
    ("ArchivoCondensed-ExtraBold.ttf", "Archivo Condensed", "ExtraBold", 75, 800, 3),
    ("ArchivoCondensed-Heavy.ttf", "Archivo Condensed", "Heavy", 75, 850, 3),
    ("ArchivoExpanded-SemiBold.ttf", "Archivo Expanded", "SemiBold", 125, 650, 7),
]

# Generous Latin coverage: titles come in many Latin-script languages.
UNICODE_RANGES = [
    (0x0020, 0x007E),  # Basic Latin
    (0x00A0, 0x024F),  # Latin-1 Supplement, Latin Extended-A and -B
    (0x0250, 0x02AF),  # IPA extensions
    (0x02B0, 0x02FF),  # spacing modifier letters
    (0x0300, 0x036F),  # combining diacritical marks
    (0x0370, 0x03FF),  # Greek symbols used in titles (Δ Ω μ π)
    (0x1E00, 0x1EFF),  # Latin Extended Additional (Vietnamese and more)
    (0x2000, 0x206F),  # general punctuation (… · – — ‘ ’ “ ” • ‰)
    (0x2070, 0x209F),  # superscripts and subscripts
    (0x20A0, 0x20CF),  # currency
    (0x2100, 0x214F),  # letterlike (™ №)
    (0x2150, 0x218F),  # number forms
    (0x2190, 0x21FF),  # arrows
    (0x2200, 0x22FF),  # mathematical operators (− × ≤ ≥)
    (0x2300, 0x23FF),  # miscellaneous technical
    (0x25A0, 0x25FF),  # geometric shapes
    (0x2600, 0x26FF),  # miscellaneous symbols (★ where the font has it)
    (0x27E0, 0x27EF),  # mathematical brackets
    (0xFB00, 0xFB06),  # Latin ligatures
]

# Characters every Lamp face must map; ★ comes from an icon, not the fonts.
REQUIRED = (
    "".join(chr(c) for c in range(0x20, 0x7F))
    + "".join(chr(c) for c in range(0xC0, 0x100))
    + "ĀāĂăĄąĆćČčĎďĐđĒēĘęĚěĞğĪīİıŁłŃńŇňŌōŐőŒœŘřŚśŞşŠšŢţŤťŪūŮůŰűŸŹźŻżŽž"
    + "…·–—‘’“”•×←→↑↓€"
)


def fetch(name):
    url, digest = SOURCES[name]
    path = CACHE / name
    if not path.is_file():
        CACHE.mkdir(parents=True, exist_ok=True)
        print(f"download {url}")
        with urllib.request.urlopen(url) as response:
            data = response.read()
        path.write_bytes(data)
    data = path.read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if actual != digest:
        sys.exit(f"SHA-256 mismatch for {name}: {actual} != {digest}")
    return data


def set_names(font, family, style, weight, width_class, source_note):
    name = font["name"]
    version = name.getDebugName(5)
    postscript = f"{family.replace(' ', '')}-{style}"
    ribbi = style in ("Regular", "Bold")
    for name_id in (1, 2, 3, 4, 6, 10, 16, 17, 21, 22, 25):
        name.removeNames(nameID=name_id)
    entries = {
        1: family if ribbi else f"{family} {style}",
        2: style if ribbi else "Regular",
        3: f"{version.removeprefix('Version ')};KINEMA;{postscript}",
        4: f"{family} {style}",
        6: postscript,
        10: source_note,
        16: family,
        17: style,
    }
    for name_id, value in entries.items():
        name.setName(value, name_id, 3, 1, 0x409)
        name.setName(value, name_id, 1, 0, 0)
    os2 = font["OS/2"]
    os2.usWeightClass = weight
    os2.usWidthClass = width_class
    selection = os2.fsSelection & ~0b1100001  # clear italic, bold, regular
    selection |= 1 << 5 if style == "Bold" else 0
    selection |= 1 << 6 if style == "Regular" else 0
    os2.fsSelection = selection
    font["head"].macStyle = (1 if style == "Bold" else 0) | (
        font["head"].macStyle & ~0b11
    )
    font["post"].italicAngle = 0


def make_instance(variable, out, family, style, wdth, wght, width_class):
    font = TTFont(io.BytesIO(variable), recalcTimestamp=False)
    font = instancer.instantiateVariableFont(
        font, {"wdth": wdth, "wght": wght}, inplace=False
    )
    if "STAT" in font:
        del font["STAT"]
    note = (
        f"Static Kinema instance (wdth {wdth}, wght {wght}) of Archivo[wdth,wght].ttf "
        "from google/fonts@214da10, subset by packaging/generate-lamp-fonts.py."
    )
    set_names(font, family, style, wght, width_class, note)
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.name_legacy = True
    options.notdef_outline = True
    options.glyph_names = False
    options.drop_tables += ["STAT"]
    unicodes = [c for lo, hi in UNICODE_RANGES for c in range(lo, hi + 1)]
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=unicodes)
    subsetter.subset(font)
    font["name"].removeUnusedNames(font)
    font.recalcTimestamp = False
    font.save(FONTS / out)


def features(font):
    tags = set()
    for table in ("GSUB", "GPOS"):
        if table in font and font[table].table.FeatureList:
            tags |= {r.FeatureTag for r in font[table].table.FeatureList.FeatureRecord}
    return tags


def verify(out, family, style, weight, width_class):
    font = TTFont(FONTS / out)
    name = font["name"]
    typographic = (name.getDebugName(16) or name.getDebugName(1), name.getDebugName(17) or name.getDebugName(2))
    assert typographic == (family, style), (out, typographic)
    assert font["OS/2"].usWeightClass == weight, out
    assert font["OS/2"].usWidthClass == width_class, out
    assert "fvar" not in font and "gvar" not in font, f"{out} is still variable"
    # Monospace faces are tabular by construction and carry no tnum feature.
    tabular = font["post"].isFixedPitch or "tnum" in features(font)
    assert tabular, f"{out} lost tnum"
    cmap = font.getBestCmap()
    missing = [c for c in REQUIRED if ord(c) not in cmap]
    assert not missing, f"{out} misses {''.join(missing)}"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.parse_args()
    for cached, member, out in COPIES:
        data = fetch(cached)
        if member:
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                data = archive.read(member)
        (FONTS / out).write_bytes(data)
    # The Regular already bundled must be the same 2.304 release file.
    with zipfile.ZipFile(io.BytesIO(fetch("JetBrainsMono-2.304.zip"))) as archive:
        regular = archive.read("fonts/ttf/JetBrainsMono-Regular.ttf")
    if (FONTS / "JetBrainsMono-Regular.ttf").read_bytes() != regular:
        sys.exit("fonts/JetBrainsMono-Regular.ttf is not the 2.304 release file")
    variable = fetch("Archivo[wdth,wght].ttf")
    for out, family, style, wdth, wght, width_class in INSTANCES:
        make_instance(variable, out, family, style, wdth, wght, width_class)

    expected = [
        ("MonaSans-Regular.ttf", "Mona Sans", "Regular", 400, 5),
        ("MonaSans-Medium.ttf", "Mona Sans", "Medium", 500, 5),
        ("MonaSans-SemiBold.ttf", "Mona Sans", "SemiBold", 600, 5),
        ("MonaSans-Bold.ttf", "Mona Sans", "Bold", 700, 5),
        ("JetBrainsMono-Regular.ttf", "JetBrains Mono", "Regular", 400, 5),
        ("JetBrainsMono-Medium.ttf", "JetBrains Mono", "Medium", 500, 5),
    ] + [(o, f, s, w, wc) for o, f, s, _, w, wc in INSTANCES]
    for out, family, style, weight, width_class in expected:
        verify(out, family, style, weight, width_class)
        data = (FONTS / out).read_bytes()
        print(f"{hashlib.sha256(data).hexdigest()}  {len(data):>7}  fonts/{out}")


if __name__ == "__main__":
    main()
