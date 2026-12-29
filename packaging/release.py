#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Release helpers used by the Release: Cut and Release: Publish workflows.

Standard library only, so it runs on every hosted runner without setup.

  release.py prepare VERSION
      Check that VERSION is SemVer (no leading v) above the workspace version
      and that tag vVERSION is free on origin, then set the workspace version
      in Cargo.toml and the workspace entries of Cargo.lock.
  release.py commit BRANCH BASE_SHA MESSAGE
      Create BRANCH at BASE_SHA and commit the working-tree changes to it via
      GitHub's createCommitOnBranch API (GitHub signs the commit, which the
      main ruleset requires). Needs GITHUB_TOKEN and GITHUB_REPOSITORY; writes
      sha=<oid> to $GITHUB_OUTPUT when set.
  release.py native {windows,macos} DIR
      Download the pinned libmpv bundle (packaging/native/bundle.json), check
      its SHA-256 and unpack it into DIR (lib/ and licenses/).
  release.py package {windows,macos} VERSION BINARY OUT_DIR NATIVE_DIR
      Stage the Windows or macOS release zip around a built kinema-desktop and
      the libraries that `native` unpacked into NATIVE_DIR.
  release.py checksums VERSION DIR
      Write DIR/SHA256SUMS for exactly the release assets of VERSION.
  release.py verify VERSION DIR
      Check that DIR holds exactly the release assets of VERSION and that they
      match SHA256SUMS.
"""

from __future__ import annotations

import base64
import hashlib
import io
import json
import os
import plistlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP_ID = "dev.tlmtech.kinema"
REPOSITORY_URL = "https://github.com/ThilinaTLM/kinema"
# Matches docs/architecture/development.md (macOS 15+).
MACOS_MINIMUM = "15.0"

SEMVER = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-((?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?$"
)


class ReleaseError(Exception):
    pass


# --- versions -------------------------------------------------------------


def parse_version(text: str) -> tuple:
    """Parse plain SemVer (build metadata is rejected: it cannot order releases)."""
    match = SEMVER.match(text)
    if not match:
        raise ReleaseError(f"'{text}' is not SemVer X.Y.Z[-prerelease] without a leading v")
    major, minor, patch, pre = match.groups()
    return int(major), int(minor), int(patch), tuple(pre.split(".")) if pre else ()


def _pre_key(pre: tuple) -> tuple:
    # A release sorts after its prereleases; numeric identifiers sort before
    # alphanumeric ones; a longer identifier list wins a tie (SemVer 11.4).
    if not pre:
        return (1,)
    return (0, *[(0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre], (-1, 0, ""))


def version_key(text: str) -> tuple:
    major, minor, patch, pre = parse_version(text)
    return major, minor, patch, _pre_key(pre)


def is_prerelease(version: str) -> bool:
    """0.x and suffixed versions are published as GitHub prereleases."""
    major, _, _, pre = parse_version(version)
    return major == 0 or bool(pre)


# --- manifests ------------------------------------------------------------


def _workspace_section(text: str) -> re.Match:
    match = re.search(r"(?ms)^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", text)
    if not match:
        raise ReleaseError("Cargo.toml has no [workspace.package] table")
    return match


def workspace_version(root: Path = ROOT) -> str:
    body = _workspace_section((root / "Cargo.toml").read_text()).group(1)
    match = re.search(r'(?m)^version = "([^"]+)"$', body)
    if not match:
        raise ReleaseError("[workspace.package] has no version")
    return match.group(1)


def workspace_members(root: Path = ROOT) -> list[str]:
    text = (root / "Cargo.toml").read_text()
    match = re.search(r"(?m)^members = \[([^\]]*)\]", text)
    if not match:
        raise ReleaseError("Cargo.toml has no workspace members")
    names = []
    for member in re.findall(r'"([^"]+)"', match.group(1)):
        manifest = (root / member / "Cargo.toml").read_text()
        package = re.search(r'(?ms)^\[package\]\n.*?^name = "([^"]+)"', manifest)
        if not package:
            raise ReleaseError(f"{member}/Cargo.toml has no package name")
        if "version.workspace = true" not in manifest:
            raise ReleaseError(f"{member} must inherit the workspace version")
        names.append(package.group(1))
    return names


def set_version(version: str, root: Path = ROOT) -> None:
    """Write VERSION into [workspace.package] and the members' Cargo.lock entries."""
    cargo = root / "Cargo.toml"
    text = cargo.read_text()
    section = _workspace_section(text)
    body, count = re.subn(
        r'(?m)^version = "[^"]+"$', f'version = "{version}"', section.group(1), count=1
    )
    if count != 1:
        raise ReleaseError("[workspace.package] has no version")
    cargo.write_text(text[: section.start(1)] + body + text[section.end(1) :])

    lock = root / "Cargo.lock"
    blocks = lock.read_text().split("\n[[package]]\n")
    members = set(workspace_members(root))
    updated = set()
    for index, block in enumerate(blocks[1:], start=1):
        name = re.match(r'name = "([^"]+)"\n', block)
        # Workspace members have no `source`; a same-named registry crate would.
        if name and name.group(1) in members and "\nsource = " not in block:
            blocks[index], count = re.subn(
                r'(?m)^version = "[^"]+"$', f'version = "{version}"', block, count=1
            )
            if count:
                updated.add(name.group(1))
    if updated != members:
        raise ReleaseError(f"Cargo.lock lacks workspace entries: {sorted(members - updated)}")
    lock.write_text("\n[[package]]\n".join(blocks))


def tag_exists(tag: str) -> bool:
    result = subprocess.run(
        ["git", "ls-remote", "--exit-code", "--tags", "origin", f"refs/tags/{tag}"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if result.returncode == 0:
        return True
    if result.returncode == 2:
        return False
    raise ReleaseError(f"git ls-remote failed: {result.stderr.strip()}")


def prepare(version: str, root: Path = ROOT, check_tag=tag_exists) -> str:
    current = workspace_version(root)
    if version_key(version) <= version_key(current):
        raise ReleaseError(f"{version} is not above the current version {current}")
    if check_tag(f"v{version}"):
        raise ReleaseError(f"tag v{version} already exists")
    set_version(version, root)
    return current


# --- signed commit through the GitHub API ---------------------------------


def parse_porcelain(output: str) -> tuple[list[str], list[str]]:
    """Split `git status --porcelain=v1 -z` into (additions, deletions)."""
    additions, deletions = [], []
    for entry in output.split("\0"):
        if not entry:
            continue
        status, path = entry[:2], entry[3:]
        if "R" in status or "C" in status:
            raise ReleaseError(f"unsupported rename or copy in release changes: {path}")
        (deletions if "D" in status else additions).append(path)
    return additions, deletions


def _git(*args: str) -> str:
    result = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        raise ReleaseError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout


def _github(path: str, body: dict) -> dict:
    token = os.environ.get("GITHUB_TOKEN")
    if not token:
        raise ReleaseError("GITHUB_TOKEN is required")
    request = urllib.request.Request(
        f"https://api.github.com{path}",
        data=json.dumps(body).encode(),
        method="POST",
        headers={
            "Authorization": f"Bearer {token}",
            "Accept": "application/vnd.github+json",
            "Content-Type": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            payload = json.load(response)
    except urllib.error.HTTPError as error:
        raise ReleaseError(f"GitHub {path} failed ({error.code}): {error.read().decode()}") from None
    if payload.get("errors"):
        raise ReleaseError(f"GitHub {path} failed: {payload['errors']}")
    return payload


def commit(branch: str, base: str, message: str) -> str:
    repository = os.environ.get("GITHUB_REPOSITORY")
    if not repository:
        raise ReleaseError("GITHUB_REPOSITORY is required")
    if _git("rev-parse", "HEAD").strip() != base:
        raise ReleaseError(f"HEAD is not the release base {base}")
    additions, deletions = parse_porcelain(
        _git("status", "--porcelain=v1", "-z", "--untracked-files=all")
    )
    if not additions and not deletions:
        raise ReleaseError("no release changes in the working tree")

    _github(f"/repos/{repository}/git/refs", {"ref": f"refs/heads/{branch}", "sha": base})
    result = _github(
        "/graphql",
        {
            "query": "mutation ($input: CreateCommitOnBranchInput!) {"
            " createCommitOnBranch(input: $input) { commit { oid } } }",
            "variables": {
                "input": {
                    "branch": {"repositoryNameWithOwner": repository, "branchName": branch},
                    "message": {"headline": message},
                    "expectedHeadOid": base,
                    "fileChanges": {
                        "additions": [
                            {
                                "path": path,
                                "contents": base64.b64encode((ROOT / path).read_bytes()).decode(),
                            }
                            for path in additions
                        ],
                        "deletions": [{"path": path} for path in deletions],
                    },
                }
            },
        },
    )
    sha = result["data"]["createCommitOnBranch"]["commit"]["oid"]

    # The API commit must hold exactly the prepared tree.
    _git("fetch", "--quiet", "--depth=1", "origin", sha)
    if subprocess.run(["git", "diff", "--quiet", sha, "--"], cwd=ROOT).returncode != 0:
        raise ReleaseError(f"release commit {sha} differs from the prepared working tree")
    return sha


# --- release assets -------------------------------------------------------


def asset_names(version: str) -> list[str]:
    """The binary assets every release carries, besides SHA256SUMS."""
    parse_version(version)
    return [
        f"kinema-{version}-linux-x86_64.tar.gz",
        f"kinema-{version}-macos-arm64.zip",
        f"kinema-{version}-windows-x86_64.zip",
    ]


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def write_checksums(version: str, directory: Path) -> None:
    lines = []
    for name in asset_names(version):
        if not (directory / name).is_file():
            raise ReleaseError(f"missing release asset {name}")
        lines.append(f"{_sha256(directory / name)}  {name}\n")
    (directory / "SHA256SUMS").write_text("".join(lines))


def verify(version: str, directory: Path) -> None:
    expected = set(asset_names(version)) | {"SHA256SUMS"}
    present = {path.name for path in directory.iterdir()}
    if present != expected:
        raise ReleaseError(
            f"release assets differ: missing {sorted(expected - present)}, "
            f"unexpected {sorted(present - expected)}"
        )
    listed = {}
    for line in (directory / "SHA256SUMS").read_text().splitlines():
        digest, _, name = line.partition("  ")
        listed[name] = digest
    if set(listed) != set(asset_names(version)):
        raise ReleaseError(f"SHA256SUMS lists {sorted(listed)}")
    for name, digest in listed.items():
        if _sha256(directory / name) != digest:
            raise ReleaseError(f"checksum mismatch: {name}")


# --- bundled native libraries ---------------------------------------------

# What each release must ship, and where it goes in the archive. The app looks
# for libmpv there (kinema-mpv's library.rs) and for ANGLE beside the EXE.
NATIVE_LIBRARIES = {
    "windows": ("libmpv-2.dll", "libEGL.dll", "libGLESv2.dll"),
    "macos": ("libmpv.2.dylib",),
}


def native_bundle(platform: str) -> tuple[str, str]:
    """The pinned (URL, SHA-256) of PLATFORM's library bundle."""
    lock = json.loads((ROOT / "packaging/native/bundle.json").read_text())
    if platform not in lock["assets"]:
        raise ReleaseError(f"no native bundle for {platform}")
    asset = lock["assets"][platform]
    return f"{REPOSITORY_URL}/releases/download/{lock['tag']}/{asset['name']}", asset["sha256"]


def _download(url: str) -> bytes:
    for attempt in range(4):
        try:
            with urllib.request.urlopen(url, timeout=120) as response:
                return response.read()
        except OSError as error:  # includes URLError and timeouts
            if attempt == 3:
                raise ReleaseError(f"could not download {url}: {error}") from None
            time.sleep(5 * (attempt + 1))
    raise AssertionError("unreachable")


def unpack_native(platform: str, data: bytes, sha256: str, directory: Path) -> None:
    if hashlib.sha256(data).hexdigest() != sha256:
        raise ReleaseError(f"checksum mismatch in the {platform} native bundle")
    if directory.exists() and any(directory.iterdir()):
        raise ReleaseError(f"{directory} is not empty")
    with zipfile.ZipFile(io.BytesIO(data)) as bundle:
        bundle.extractall(directory)
    check_native(platform, directory)


def check_native(platform: str, directory: Path) -> None:
    wanted = [f"lib/{name}" for name in NATIVE_LIBRARIES[platform]]
    wanted.append("licenses/THIRD-PARTY.txt")
    missing = [name for name in wanted if not (directory / name).is_file()]
    if missing:
        raise ReleaseError(f"{directory} lacks {', '.join(missing)}")


# --- Windows and macOS archives -------------------------------------------

README_COMMON = f"""\
The licenses folder lists the bundled libraries, their licenses and where to
get the matching source. libmpv and FFmpeg are used under the GNU LGPL 2.1 or
later; you may replace them with your own build.

Verify the download with the SHA256SUMS file published next to it.

License: Apache-2.0 (see LICENSE). Third-party notices: see NOTICE.
Source: {REPOSITORY_URL}
"""

WINDOWS_README = """\
Kinema {version} for Windows x86_64 (pre-release)
=================================================

Kinema is pre-1.0 software and Windows support is not qualified yet. This
archive contains kinema-desktop.exe; run it from any folder. Windows 10 or
newer is required. The executable is not code-signed, so SmartScreen may ask
for confirmation ("More info" > "Run anyway").

Keep the DLLs next to kinema-desktop.exe: the built-in player needs libmpv
(libmpv-2.dll) and ANGLE (libEGL.dll, libGLESv2.dll). To use another libmpv
(client API 2), replace libmpv-2.dll or set MPV_LIBRARY_PATH to its full path.

"""

MACOS_README = """\
Kinema {version} for macOS arm64 (pre-release)
==============================================

Kinema is pre-1.0 software and macOS support is not qualified yet. This
archive contains Kinema.app for Apple silicon; macOS {minimum} or newer is
required. The app is not signed with a Developer ID or notarized, so
Gatekeeper blocks the first launch. After moving Kinema.app to
/Applications, allow it once:

  xattr -dr com.apple.quarantine /Applications/Kinema.app

The built-in player's libmpv is inside the app. To use another libmpv (client
API 2), start Kinema with its path:

  MPV_LIBRARY_PATH=/path/to/libmpv.2.dylib \\
    /Applications/Kinema.app/Contents/MacOS/kinema-desktop

You can also replace Contents/Frameworks/libmpv.2.dylib and sign the app again:

  codesign --force --deep --sign - /Applications/Kinema.app

"""


def _source_date_epoch() -> int:
    if "SOURCE_DATE_EPOCH" in os.environ:
        return int(os.environ["SOURCE_DATE_EPOCH"])
    result = subprocess.run(
        ["git", "log", "-1", "--format=%ct"], cwd=ROOT, capture_output=True, text=True
    )
    return int(result.stdout.strip() or 0) if result.returncode == 0 else 0


def _write_zip(stage: Path, archive: Path, epoch: int) -> None:
    """Deterministic zip of STAGE's parent-relative tree: sorted, fixed times."""
    stamp = time.gmtime(max(epoch, 315532800))[:6]  # zip cannot store pre-1980
    files = sorted(path for path in stage.rglob("*") if path.is_file())
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as output:
        for path in files:
            info = zipfile.ZipInfo(path.relative_to(stage.parent).as_posix(), stamp)
            mode = 0o755 if path.stat().st_mode & stat.S_IXUSR else 0o644
            info.external_attr = (stat.S_IFREG | mode) << 16
            info.create_system = 3  # Unix, so the mode bits are honored
            info.compress_type = zipfile.ZIP_DEFLATED
            output.writestr(info, path.read_bytes())


def _copy(source: Path, target: Path, mode: int) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)
    target.chmod(mode)


def info_plist(version: str) -> bytes:
    major, minor, patch, _ = parse_version(version)
    numeric = f"{major}.{minor}.{patch}"  # Bundle versions must be numeric.
    return plistlib.dumps(
        {
            "CFBundleDevelopmentRegion": "en",
            "CFBundleDisplayName": "Kinema",
            "CFBundleExecutable": "kinema-desktop",
            "CFBundleIconFile": APP_ID,
            "CFBundleIdentifier": APP_ID,
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleName": "Kinema",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": numeric,
            "CFBundleVersion": numeric,
            "LSApplicationCategoryType": "public.app-category.entertainment",
            "LSMinimumSystemVersion": MACOS_MINIMUM,
            "NSHighResolutionCapable": True,
        },
        sort_keys=True,
    )


def package(
    platform: str, version: str, binary: Path, out_dir: Path, native: Path, sign=None
) -> Path:
    """Stage and zip the release archive for PLATFORM; returns the archive path.

    NATIVE holds the libraries and licenses that `release.py native` unpacked.

    SIGN, when given, is called with the staged Kinema.app before zipping (the
    workflow passes an ad-hoc codesign on macOS runners).
    """
    parse_version(version)
    if not binary.is_file():
        raise ReleaseError(f"binary {binary} is not a file")
    arch = {"windows": "x86_64", "macos": "arm64"}.get(platform)
    if not arch:
        raise ReleaseError(f"unknown platform {platform}")
    check_native(platform, native)
    name = f"kinema-{version}-{platform}-{arch}"
    out_dir.mkdir(parents=True, exist_ok=True)
    archive = out_dir / f"{name}.zip"
    with tempfile.TemporaryDirectory() as work:
        stage = Path(work) / name
        if platform == "windows":
            _copy(binary, stage / "kinema-desktop.exe", 0o755)
            libraries = stage
            readme = WINDOWS_README.format(version=version)
        else:
            contents = stage / "Kinema.app" / "Contents"
            libraries = contents / "Frameworks"
            _copy(binary, contents / "MacOS" / "kinema-desktop", 0o755)
            brand = ROOT / "crates/kinema-desktop/assets/brand"
            _copy(brand / f"{APP_ID}.icns", contents / "Resources" / f"{APP_ID}.icns", 0o644)
            (contents / "Info.plist").write_bytes(info_plist(version))
            (contents / "PkgInfo").write_text("APPL????")
            readme = MACOS_README.format(version=version, minimum=MACOS_MINIMUM)
        for library in NATIVE_LIBRARIES[platform]:
            _copy(native / "lib" / library, libraries / library, 0o755)
        for text in (native / "licenses").rglob("*"):
            if text.is_file():
                _copy(text, stage / "licenses" / text.relative_to(native / "licenses"), 0o644)
        for notice in ("LICENSE", "NOTICE"):
            _copy(ROOT / notice, stage / notice, 0o644)
        (stage / "README.txt").write_text(readme + README_COMMON)
        if sign and platform == "macos":
            sign(stage / "Kinema.app")
        _write_zip(stage, archive, _source_date_epoch())
    return archive


def codesign_adhoc(app: Path) -> None:
    # Apple silicon refuses unsigned code; an ad-hoc signature over the whole
    # bundle (Info.plist and resources included) is the minimum. Nested code is
    # signed first, because the app's signature seals it.
    for library in sorted((app / "Contents/Frameworks").glob("*.dylib")):
        subprocess.run(
            ["codesign", "--force", "--sign", "-", "--timestamp=none", str(library)], check=True
        )
    subprocess.run(
        ["codesign", "--force", "--sign", "-", "--timestamp=none", str(app)], check=True
    )
    subprocess.run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(app)], check=True)


# --- command line ---------------------------------------------------------


def main(argv: list[str]) -> int:
    command, *args = argv or [""]
    try:
        if command == "prepare" and len(args) == 1:
            previous = prepare(args[0])
            print(f"Bumped workspace version {previous} -> {args[0]}")
        elif command == "commit" and len(args) == 3:
            sha = commit(*args)
            print(sha)
            if os.environ.get("GITHUB_OUTPUT"):
                with open(os.environ["GITHUB_OUTPUT"], "a") as output:
                    output.write(f"sha={sha}\n")
        elif command == "native" and len(args) == 2:
            url, sha256 = native_bundle(args[0])
            unpack_native(args[0], _download(url), sha256, Path(args[1]))
            print(f"Unpacked {url} into {args[1]}")
        elif command == "package" and len(args) == 5:
            sign = codesign_adhoc if sys.platform == "darwin" else None
            print(package(args[0], args[1], Path(args[2]), Path(args[3]), Path(args[4]), sign))
        elif command == "checksums" and len(args) == 2:
            write_checksums(args[0], Path(args[1]))
        elif command == "verify" and len(args) == 2:
            verify(args[0], Path(args[1]))
            print(f"Release assets for {args[0]} match SHA256SUMS")
        elif command == "is-prerelease" and len(args) == 1:
            print("true" if is_prerelease(args[0]) else "false")
        else:
            print(__doc__, file=sys.stderr)
            return 2
    except ReleaseError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
