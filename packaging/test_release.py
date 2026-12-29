#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Offline checks for packaging/release.py; standard library only."""

from pathlib import Path
import hashlib
import io
import os
import plistlib
import shutil
import tempfile
import unittest
import zipfile

import release
from release import ReleaseError

ROOT = Path(__file__).resolve().parents[1]


class VersionTests(unittest.TestCase):
    def test_accepts_plain_semver_only(self):
        for good in ("0.1.0", "1.2.3", "10.0.0-rc.1", "1.0.0-alpha-2.x"):
            release.parse_version(good)
        for bad in ("v1.2.3", "1.2", "01.2.3", "1.2.3+build", "1.2.3-", "1.2.3-01", " 1.2.3"):
            with self.assertRaises(ReleaseError, msg=bad):
                release.parse_version(bad)

    def test_orders_by_semver_precedence(self):
        ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1",
            "1.1.0",
            "2.0.0",
        ]
        keys = [release.version_key(version) for version in ordered]
        self.assertEqual(keys, sorted(keys))
        self.assertEqual(len(set(keys)), len(keys))

    def test_prerelease_policy(self):
        self.assertTrue(release.is_prerelease("0.9.0"))
        self.assertTrue(release.is_prerelease("1.0.0-rc.1"))
        self.assertFalse(release.is_prerelease("1.0.0"))


class PrepareTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "Cargo.toml").write_text(
            '[workspace]\nmembers = ["crates/a", "crates/b"]\n\n'
            '[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n\n'
            '[workspace.dependencies]\nserde = { version = "1.0.0" }\n'
        )
        for name in ("a", "b"):
            crate = self.root / "crates" / name
            crate.mkdir(parents=True)
            (crate / "Cargo.toml").write_text(
                f'[package]\nname = "kinema-{name}"\nversion.workspace = true\n'
            )
        (self.root / "Cargo.lock").write_text(
            "version = 4\n\n"
            '[[package]]\nname = "kinema-a"\nversion = "0.1.0"\n\n'
            '[[package]]\nname = "kinema-b"\nversion = "0.1.0"\n'
            'dependencies = [\n "kinema-a",\n]\n\n'
            '[[package]]\nname = "kinema-a"\nversion = "0.1.0"\n'
            'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        )

    def test_bumps_workspace_and_lock_only(self):
        self.assertEqual(release.prepare("0.2.0", self.root, lambda tag: False), "0.1.0")
        self.assertEqual(release.workspace_version(self.root), "0.2.0")
        cargo = (self.root / "Cargo.toml").read_text()
        self.assertIn('serde = { version = "1.0.0" }', cargo)
        lock = (self.root / "Cargo.lock").read_text()
        self.assertEqual(lock.count('version = "0.2.0"'), 2)
        # The registry crate that shares a member's name keeps its version.
        self.assertIn('version = "0.1.0"\nsource = "registry+', lock)

    def test_rejects_versions_that_do_not_increase(self):
        for version in ("0.1.0", "0.0.9", "0.1.0-rc.1"):
            with self.assertRaises(ReleaseError, msg=version):
                release.prepare(version, self.root, lambda tag: False)
        self.assertEqual(release.workspace_version(self.root), "0.1.0")

    def test_rejects_an_existing_tag(self):
        with self.assertRaisesRegex(ReleaseError, "already exists"):
            release.prepare("0.2.0", self.root, lambda tag: tag == "v0.2.0")
        self.assertEqual(release.workspace_version(self.root), "0.1.0")

    def test_rejects_a_member_with_its_own_version(self):
        (self.root / "crates/b/Cargo.toml").write_text(
            '[package]\nname = "kinema-b"\nversion = "9.9.9"\n'
        )
        with self.assertRaisesRegex(ReleaseError, "inherit"):
            release.prepare("0.2.0", self.root, lambda tag: False)

    def test_real_workspace_is_bumpable(self):
        # Guards the regexes against the repository's actual manifests.
        release.workspace_version(ROOT)
        self.assertEqual(
            sorted(release.workspace_members(ROOT)),
            ["kinema-core", "kinema-desktop", "kinema-mpv"],
        )
        work = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, work)
        shutil.copy(ROOT / "Cargo.toml", work)
        shutil.copy(ROOT / "Cargo.lock", work)
        for crate in ("kinema-core", "kinema-desktop", "kinema-mpv"):
            (work / "crates" / crate).mkdir(parents=True)
            shutil.copy(ROOT / "crates" / crate / "Cargo.toml", work / "crates" / crate)
        release.set_version("99.0.0", work)
        self.assertEqual(release.workspace_version(work), "99.0.0")
        self.assertEqual((work / "Cargo.lock").read_text().count('version = "99.0.0"'), 3)


class CommitTests(unittest.TestCase):
    def test_parses_porcelain(self):
        additions, deletions = release.parse_porcelain(" M Cargo.toml\0?? new.txt\0 D gone.txt\0")
        self.assertEqual(additions, ["Cargo.toml", "new.txt"])
        self.assertEqual(deletions, ["gone.txt"])

    def test_rejects_renames(self):
        with self.assertRaises(ReleaseError):
            release.parse_porcelain("R  new\0old\0")


class AssetTests(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)
        self.binary = self.dir / "kinema-desktop"
        self.binary.write_bytes(b"\x7fstub")
        self.native = {name: self.stub_native(name) for name in release.NATIVE_LIBRARIES}
        os.environ.setdefault("SOURCE_DATE_EPOCH", "1700000000")

    def stub_native(self, platform):
        directory = self.dir / f"native-{platform}"
        files = [f"lib/{name}" for name in release.NATIVE_LIBRARIES[platform]]
        for name in (*files, "licenses/THIRD-PARTY.txt", "licenses/mpv/LICENSE.LGPL"):
            (directory / name).parent.mkdir(parents=True, exist_ok=True)
            (directory / name).write_bytes(name.encode())
        return directory

    def test_windows_zip_layout(self):
        archive = release.package(
            "windows", "1.2.3", self.binary, self.dir / "out", self.native["windows"]
        )
        self.assertEqual(archive.name, "kinema-1.2.3-windows-x86_64.zip")
        with zipfile.ZipFile(archive) as zipped:
            self.assertEqual(
                sorted(zipped.namelist()),
                [
                    f"kinema-1.2.3-windows-x86_64/{name}"
                    for name in (
                        "LICENSE", "NOTICE", "README.txt", "kinema-desktop.exe",
                        "libEGL.dll", "libGLESv2.dll", "libmpv-2.dll",
                        "licenses/THIRD-PARTY.txt", "licenses/mpv/LICENSE.LGPL",
                    )
                ],
            )
            readme = zipped.read("kinema-1.2.3-windows-x86_64/README.txt").decode()
        self.assertIn("libmpv-2.dll", readme)
        self.assertIn("libEGL.dll", readme)
        self.assertNotIn("NOT included", readme)

    def test_refuses_to_package_without_every_library(self):
        for platform, libraries in release.NATIVE_LIBRARIES.items():
            for library in libraries:
                (self.native[platform] / "lib" / library).unlink()
                with self.assertRaisesRegex(ReleaseError, library):
                    release.package(
                        platform, "1.2.3", self.binary, self.dir / "out", self.native[platform]
                    )

    def test_native_bundle_is_pinned_and_verified(self):
        for platform in release.NATIVE_LIBRARIES:
            url, sha256 = release.native_bundle(platform)
            self.assertTrue(url.startswith(release.REPOSITORY_URL + "/releases/download/native-"))
            self.assertRegex(sha256, r"^[0-9a-f]{64}$")
        buffer = io.BytesIO()
        with zipfile.ZipFile(buffer, "w") as bundle:
            for path in self.native["macos"].rglob("*"):
                if path.is_file():
                    bundle.write(path, path.relative_to(self.native["macos"]))
        data = buffer.getvalue()
        with self.assertRaisesRegex(ReleaseError, "checksum"):
            release.unpack_native("macos", data, "0" * 64, self.dir / "bad")
        self.assertFalse((self.dir / "bad").exists())
        digest = hashlib.sha256(data).hexdigest()
        release.unpack_native("macos", data, digest, self.dir / "good")
        self.assertTrue((self.dir / "good/lib/libmpv.2.dylib").is_file())
        with self.assertRaisesRegex(ReleaseError, "lacks"):
            release.unpack_native("windows", data, digest, self.dir / "wrong")

    def test_macos_bundle_layout_and_plist(self):
        signed = []
        archive = release.package(
            "macos", "1.2.3-rc.1", self.binary, self.dir / "out", self.native["macos"], signed.append
        )
        self.assertEqual(len(signed), 1)
        prefix = "kinema-1.2.3-rc.1-macos-arm64/Kinema.app/Contents/"
        with zipfile.ZipFile(archive) as zipped:
            names = set(zipped.namelist())
            for name in ("Info.plist", "PkgInfo", "MacOS/kinema-desktop",
                         "Frameworks/libmpv.2.dylib",
                         "Resources/dev.tlmtech.kinema.icns"):
                self.assertIn(prefix + name, names)
            mode = zipped.getinfo(prefix + "MacOS/kinema-desktop").external_attr >> 16
            self.assertTrue(mode & 0o111, "executable bit lost")
            plist = plistlib.loads(zipped.read(prefix + "Info.plist"))
        self.assertEqual(plist["CFBundleExecutable"], "kinema-desktop")
        self.assertEqual(plist["CFBundleIdentifier"], "dev.tlmtech.kinema")
        self.assertEqual(plist["CFBundleShortVersionString"], "1.2.3")

    def test_zip_is_reproducible(self):
        first = release.package("windows", "1.2.3", self.binary, self.dir / "a", self.native["windows"])
        second = release.package("windows", "1.2.3", self.binary, self.dir / "b", self.native["windows"])
        self.assertEqual(first.read_bytes(), second.read_bytes())

    def test_rejects_unknown_platform_and_missing_binary(self):
        with self.assertRaises(ReleaseError):
            release.package("linux", "1.2.3", self.binary, self.dir, self.dir)
        with self.assertRaises(ReleaseError):
            release.package(
                "windows", "1.2.3", self.dir / "missing", self.dir, self.native["windows"]
            )

    def test_checksums_and_verify(self):
        assets = self.dir / "assets"
        assets.mkdir()
        for name in release.asset_names("1.2.3"):
            (assets / name).write_bytes(name.encode())
        release.write_checksums("1.2.3", assets)
        release.verify("1.2.3", assets)

        (assets / "kinema-1.2.3-macos-arm64.zip").write_bytes(b"tampered")
        with self.assertRaisesRegex(ReleaseError, "mismatch"):
            release.verify("1.2.3", assets)

        (assets / "extra.txt").write_text("x")
        with self.assertRaisesRegex(ReleaseError, "unexpected"):
            release.verify("1.2.3", assets)

    def test_checksums_require_every_asset(self):
        with self.assertRaisesRegex(ReleaseError, "missing"):
            release.write_checksums("1.2.3", self.dir)


if __name__ == "__main__":
    unittest.main()
