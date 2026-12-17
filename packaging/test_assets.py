#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Offline packaging contract checks; requires Pillow, no graphical session."""

from pathlib import Path
import configparser
import importlib.util
import re
import struct
import unittest
import xml.etree.ElementTree as ET

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/kinema-desktop/assets"
BRAND = ASSETS / "brand"

# Lamp fonts: file -> (typographic family, style, usWeightClass, usWidthClass).
LAMP_FONTS = {
    "MonaSans-Regular.ttf": ("Mona Sans", "Regular", 400, 5),
    "MonaSans-Medium.ttf": ("Mona Sans", "Medium", 500, 5),
    "MonaSans-SemiBold.ttf": ("Mona Sans", "SemiBold", 600, 5),
    "MonaSans-Bold.ttf": ("Mona Sans", "Bold", 700, 5),
    "ArchivoCondensed-ExtraBold.ttf": ("Archivo Condensed", "ExtraBold", 800, 3),
    "ArchivoCondensed-Heavy.ttf": ("Archivo Condensed", "Heavy", 850, 3),
    "ArchivoExpanded-SemiBold.ttf": ("Archivo Expanded", "SemiBold", 650, 7),
    "JetBrainsMono-Regular.ttf": ("JetBrains Mono", "Regular", 400, 5),
    "JetBrainsMono-Medium.ttf": ("JetBrains Mono", "Medium", 500, 5),
}
LAMP_LICENSES = ("OFL-MonaSans.txt", "OFL-Archivo.txt", "OFL-JetBrainsMono.txt")
LAMP_ICON_FILES = ("regular", "light", "bold", "fill", "duotone-bg", "duotone-fg")
APP_ID = "dev.tlmtech.kinema"
SIZES = (16, 24, 32, 48, 64, 128, 256, 512)


ORANGE = (255, 122, 69, 255)
INK = (56, 34, 24, 255)
SVG_SOURCES = ("", "-16", "-player", "-player-16", "-symbolic", "-macos")


def pixel(size, suffix, x, y):
    with Image.open(BRAND / "png" / str(size) / f"{APP_ID}{suffix}.png") as image:
        return image.convert("RGBA").getpixel((x, y))


class BrandingTests(unittest.TestCase):
    def test_svg_palette_and_license(self):
        for suffix in SVG_SOURCES:
            text = (BRAND / f"{APP_ID}{suffix}.svg").read_text()
            root = ET.fromstring(text)
            self.assertIn("SPDX-License-Identifier: Apache-2.0", text)
            self.assertIn("SPDX-FileCopyrightText:", text)
            self.assertNotIn("#1d99f3", text.lower())
            # Clean vector sources: no traced-bitmap transforms or embedded images.
            self.assertNotIn("scale(0.1,-0.1)", text)
            self.assertNotIn("<image", text)
            if suffix.endswith("-16") or suffix == "-symbolic":
                self.assertEqual(root.get("viewBox"), "0 0 16 16")
            else:
                self.assertEqual(root.get("viewBox"), "0 0 1024 1024")
            if suffix == "-symbolic":
                self.assertIn('fill="currentColor"', text)
                self.assertIn('id="current-color-scheme"', text)
                self.assertNotIn("#FF7A45", text)
            elif suffix.startswith("-player"):
                self.assertIn('fill="#382218"', text)
                self.assertIn('fill="#FF7A45"', text)
            else:
                self.assertIn('fill="#FF7A45"', text)
                self.assertIn('fill="#ffffff"', text)

    def test_png_dimensions_and_alpha(self):
        for suffix, tile in (("", ORANGE), ("-player", INK)):
            for size in SIZES:
                with Image.open(BRAND / "png" / str(size) / f"{APP_ID}{suffix}.png") as image:
                    self.assertEqual(image.size, (size, size))
                # Tiles keep a transparent margin and rounded corners.
                self.assertEqual(pixel(size, suffix, 0, size // 2)[3], 0)
                self.assertLess(pixel(size, suffix, size // 16, size // 16)[3], 255)
                self.assertEqual(pixel(size, suffix, size // 2, size // 8), tile)

    def test_hinted_small_rasters_and_symbolic_policy(self):
        # The 16px rasters come from the pixel-hinted sources: the K stem is opaque.
        self.assertEqual(pixel(16, "", 5, 8), (255, 255, 255, 255))
        self.assertEqual(pixel(16, "-player", 5, 8), ORANGE)
        # Symbolic icons are recoloured by the desktop, so no baked PNGs ship.
        self.assertEqual(list((BRAND / "png").glob("*/*-symbolic.png")), [])

    def test_tray_glyphs(self):
        sizes = (16, 18, 20, 22, 24, 32, 36, 40, 44, 48, 64)
        for variant, rgb in (("dark", (0x23, 0x26, 0x29)), ("light", (255, 255, 255))):
            name = f"{APP_ID}-tray-{variant}"
            for suffix, box in (("", "0 0 1024 1024"), ("-16", "0 0 16 16")):
                text = (BRAND / f"{name}{suffix}.svg").read_text()
                self.assertEqual(ET.fromstring(text).get("viewBox"), box)
                self.assertIn("SPDX-License-Identifier: Apache-2.0", text)
                self.assertNotIn("<rect", text)
            for size in sizes:
                with Image.open(BRAND / "tray" / f"{name}-{size}.png") as image:
                    self.assertEqual(image.size, (size, size))
                    rgba = image.convert("RGBA")
                self.assertEqual(rgba.getpixel((0, 0))[3], 0)
                opaque = [p for p in rgba.getdata() if p[3] > 0]
                self.assertTrue(opaque)
                self.assertTrue(all(p[:3] == rgb for p in opaque if p[3] == 255))
                # Silhouette keeps a margin so no platform crops the glyph.
                box = rgba.getchannel("A").getbbox()
                self.assertGreaterEqual(box[0], 1)
                self.assertLessEqual(box[2], size - 1)
                # Hinted stem: its left pixel column is fully opaque mid-height.
                self.assertEqual(rgba.getpixel((box[0], size // 2))[3], 255)

    def test_platform_containers(self):
        with Image.open(BRAND / f"{APP_ID}.ico") as image:
            self.assertEqual(image.format, "ICO")
            self.assertEqual(image.ico.sizes(), {(s, s) for s in SIZES if s <= 256})
            image.load()
            hinted = image.ico.getimage((16, 16)).convert("RGBA")
            self.assertEqual(hinted.getpixel((5, 8)), (255, 255, 255, 255))
        with Image.open(BRAND / f"{APP_ID}.icns") as image:
            self.assertEqual(image.format, "ICNS")
            self.assertEqual(image.size, (1024, 1024))
            image.load()
            rgba = image.convert("RGBA")
            # macOS grid: 824px body inset 100px, so the edge is transparent.
            self.assertEqual(rgba.getpixel((60, 512))[3], 0)
            self.assertEqual(rgba.getpixel((512, 140)), ORANGE)

    def test_linux_identity(self):
        desktop = configparser.ConfigParser(interpolation=None)
        desktop.read(ROOT / "packaging/linux" / f"{APP_ID}.desktop")
        entry = desktop["Desktop Entry"]
        self.assertEqual(entry["Exec"], "kinema-desktop")
        self.assertEqual(entry["Icon"], APP_ID)
        self.assertEqual(entry["StartupWMClass"], APP_ID)
        self.assertNotIn("X-DBUS-ServiceName", entry)
        self.assertEqual(entry["Categories"], "AudioVideo;Video;")
        meta = ET.parse(ROOT / "packaging/linux" / f"{APP_ID}.metainfo.xml").getroot()
        self.assertEqual(meta.findtext("id"), APP_ID)
        self.assertEqual(meta.findtext("launchable"), f"{APP_ID}.desktop")
        self.assertEqual(meta.findtext("provides/binary"), entry["Exec"])
        self.assertTrue((ROOT / "crates/kinema-desktop/src/main.rs").is_file())


def sfnt_tables(data):
    count = struct.unpack_from(">H", data, 4)[0]
    tables = {}
    for i in range(count):
        tag, _, offset, length = struct.unpack_from(">4sIII", data, 12 + 16 * i)
        tables[tag.decode()] = data[offset : offset + length]
    return tables


def sfnt_names(table):
    _, count, strings = struct.unpack_from(">HHH", table, 0)
    names = {}
    for i in range(count):
        platform, _, language, name_id, length, offset = struct.unpack_from(
            ">HHHHHH", table, 6 + 12 * i
        )
        if platform == 3 and language == 0x409:
            raw = table[strings + offset : strings + offset + length]
            names[name_id] = raw.decode("utf-16-be")
    return names


def sfnt_features(table):
    feature_list = struct.unpack_from(">H", table, 6)[0]
    count = struct.unpack_from(">H", table, feature_list)[0]
    return {
        table[feature_list + 2 + 6 * i : feature_list + 6 + 6 * i].decode()
        for i in range(count)
    }


class LampAssetTests(unittest.TestCase):
    def test_static_fonts(self):
        for file, (family, style, weight, width) in LAMP_FONTS.items():
            tables = sfnt_tables((ASSETS / "fonts" / file).read_bytes())
            self.assertNotIn("fvar", tables, file)
            names = sfnt_names(tables["name"])
            self.assertEqual(names.get(16, names[1]), family, file)
            self.assertEqual(names.get(17, names[2]), style, file)
            self.assertEqual(struct.unpack_from(">HH", tables["OS/2"], 4), (weight, width))
            fixed_pitch = struct.unpack_from(">I", tables["post"], 12)[0]
            if not fixed_pitch:
                self.assertIn("tnum", sfnt_features(tables["GSUB"]), file)
        for license in LAMP_LICENSES:
            text = (ASSETS / "fonts" / license).read_text()
            self.assertIn("SIL OPEN FONT LICENSE Version 1.1", text)

    def test_service_logos(self):
        # Full-colour marks for Settings › Services: plain vector SVGs, listed
        # with checksums in assets/README.md and declared in NOTICE.
        logos = ASSETS / "logos"
        expected = {"cinemeta.svg", "tmdb-square.svg", "rd.svg", "ad.svg", "os.svg"}
        self.assertEqual({p.name for p in logos.iterdir()}, expected)
        readme = (ASSETS / "README.md").read_text()
        notice = (ROOT / "NOTICE").read_text()
        self.assertIn("crates/kinema-desktop/assets/logos/", notice)
        source = (ROOT / "crates/kinema-desktop/src/ui/primitives/assets.rs").read_text()
        for name in expected:
            text = (logos / name).read_text()
            root = ET.fromstring(text)
            self.assertEqual(root.tag, "{http://www.w3.org/2000/svg}svg", name)
            self.assertIn("viewBox", root.attrib, name)
            for banned in ("<image", "<script", "href=\"http"):
                self.assertNotIn(banned, text, name)
            self.assertRegex(readme, rf"[0-9a-f]{{64}}  logos/{re.escape(name)}\n")
            self.assertIn(f'"../../../assets/logos/{name}"', source)
        # TMDB's logo must stay unmodified (its asset URL is its SHA-256).
        import hashlib
        digest = hashlib.sha256((logos / "tmdb-square.svg").read_bytes()).hexdigest()
        self.assertEqual(
            digest, "d537fb228cf3ded904ef09b136fe3fec72548ebc1fea3fbbd1ad9e36364db38b"
        )

    def test_icons(self):
        spec = importlib.util.spec_from_file_location(
            "lamp_icons", ROOT / "packaging/generate-lamp-icons.py"
        )
        generator = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(generator)
        icons = ASSETS / "icons-lamp"
        expected = {"README.md", "LICENSE-phosphor.txt"}
        expected |= {f"{n}.{w}.svg" for n in generator.GLYPHS for w in LAMP_ICON_FILES}
        self.assertEqual({p.name for p in icons.iterdir()}, expected)
        for name in expected - {"README.md", "LICENSE-phosphor.txt"}:
            root = ET.fromstring((icons / name).read_text())
            self.assertEqual(root.attrib, {"viewBox": "0 0 256 256", "fill": "currentColor"})
            self.assertTrue(len(root), name)
            for child in root:
                self.assertEqual(child.tag, "{http://www.w3.org/2000/svg}path", name)
                self.assertEqual(set(child.attrib), {"d"}, name)
        self.assertIn("MIT License", (icons / "LICENSE-phosphor.txt").read_text())
        # Every IconName has a Lamp glyph and style.
        source = (ROOT / "crates/kinema-desktop/src/ui/primitives/icon.rs").read_text()
        listed = re.search(r"icon_names! \{(.*?)\n\}", source, re.S)
        entries = re.findall(r"(\w+) => \"([\w-]+)\"(?:, (\w+))?;", listed.group(1))
        self.assertEqual({v for v, _, _ in entries}, set(generator.ICON_NAMES))
        for variant, glyph, style in entries:
            expected = (glyph, "fill" if style == "Fill" else "regular")
            self.assertEqual(generator.ICON_NAMES[variant], expected, variant)
        for glyph, style in generator.ICON_NAMES.values():
            self.assertTrue((icons / f"{glyph}.{style}.svg").is_file())


if __name__ == "__main__":
    unittest.main()
