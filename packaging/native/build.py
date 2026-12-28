#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Build the LGPL libmpv bundle that Windows and macOS releases ship.

  build.py {windows-x86_64,macos-arm64} WORK_DIR OUT_DIR

windows-x86_64 cross-compiles on Linux x86_64 with a pinned llvm-mingw.
macos-arm64 builds natively with the Xcode command line tools. Both need
meson, ninja, cmake, pkg-config and Python's jinja2; Windows also needs nasm.

Every source is pinned in sources.json. Dependencies are linked statically, so
the result is one libmpv that imports only operating system libraries. OUT_DIR
gets the library archive and a source archive that holds the exact tarballs and
these scripts (the LGPL's corresponding source).
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCES = json.loads((HERE / "sources.json").read_text())
TARGETS = ("windows-x86_64", "macos-arm64")
MACOS_MINIMUM = "15.0"
MINGW = "x86_64-w64-mingw32"

# Libraries that Windows itself provides. Anything else (vulkan-1.dll, a
# compiler runtime) would be one more thing for the user to install.
WINDOWS_SYSTEM = re.compile(
    r"^(api-ms-win-(crt|core)-.*|advapi32|avrt|bcrypt|bcryptprimitives|cfgmgr32|crypt32|d3d9|d3d11"
    r"|dwmapi|dwrite|dxgi|dxva2|gdi32|imm32|kernel32|ncrypt|ntdll|ole32|oleaut32|opengl32"
    r"|propsys|secur32|setupapi|shcore|shell32|shlwapi|user32|uuid|uxtheme|version|winmm|ws2_32)"
    r"\.(dll|drv)$",
    re.IGNORECASE,
)


def for_target(group: str, target: str) -> dict:
    return {
        name: item
        for name, item in SOURCES[group].items()
        if target in item.get("targets", TARGETS)
    }


def run(*command, cwd=None, env=None) -> None:
    command = [str(part) for part in command]
    print("+", " ".join(command), flush=True)
    subprocess.run(command, cwd=cwd, env=env, check=True)


def output(*command) -> str:
    return subprocess.run(
        [str(part) for part in command], check=True, capture_output=True, text=True
    ).stdout


def fetch(name: str, item: dict, downloads: Path) -> Path:
    """Download one pinned file, with bounded retries; the hash always gates it."""
    suffix = re.search(r"\.(tar\.[a-z]+|zip)$", item["url"]).group(0)
    path = downloads / f"{name}-{item['version']}{suffix}"
    for attempt in range(4):
        if not path.is_file():
            # A stalled mirror must fail and retry, not hang the build.
            run(
                "curl", "-fsSL", "--retry", "3", "--retry-all-errors", "--connect-timeout", "20",
                "--speed-limit", "10000", "--speed-time", "30", "-o", path, item["url"],
            )
        actual = hashlib.sha256(path.read_bytes()).hexdigest()
        if actual == item["sha256"]:
            return path
        path.unlink()
        print(f"{name}: got sha256 {actual}, attempt {attempt + 1}", flush=True)
    raise SystemExit(f"{name}: checksum mismatch for {item['url']}")


def extract(archive: Path, into: Path) -> Path:
    into.mkdir(parents=True)
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as opened:
            opened.extractall(into)
    else:
        with tarfile.open(archive) as opened:
            opened.extractall(into, filter="tar")
    children = list(into.iterdir())
    return children[0] if len(children) == 1 else into


class Build:
    def __init__(self, target: str, work: Path, out: Path):
        self.target, self.work, self.out = target, work.resolve(), out.resolve()
        self.windows = target.startswith("windows")
        self.prefix = self.work / "prefix"
        for stale in ("src", "obj", "prefix", "stage"):
            shutil.rmtree(self.work / stale, ignore_errors=True)
        self.downloads = self.work / "downloads"
        for directory in (self.downloads, self.prefix, self.out):
            directory.mkdir(parents=True, exist_ok=True)
        self.archives, self.src = {}, {}
        for group in ("libraries", "prebuilt", "tools"):
            for name, item in for_target(group, target).items():
                archive = fetch(name, item, self.downloads)
                if group != "tools":
                    self.archives[name] = archive
                self.src[name] = extract(archive, self.work / "src" / name)
                for patch in item.get("patches", ()):
                    run("patch", "-p1", "--forward", "-i", HERE / patch, cwd=self.src[name])

        env = dict(os.environ)
        # Only our own static libraries may be found, never the host's.
        env["PKG_CONFIG_LIBDIR"] = str(self.prefix / "lib/pkgconfig")
        env.pop("PKG_CONFIG_PATH", None)
        maps = f"-ffile-prefix-map={self.work}=."
        if self.windows:
            env["PATH"] = f"{self.src['llvm-mingw'] / 'bin'}{os.pathsep}{env['PATH']}"
            self.cflags = ["-O2", maps, f"-I{self.prefix / 'include'}"]
            self.ldflags = ["-static", f"-L{self.prefix / 'lib'}"]
        else:
            env["MACOSX_DEPLOYMENT_TARGET"] = MACOS_MINIMUM
            self.cflags = ["-O2", maps, "-arch", "arm64", f"-I{self.prefix / 'include'}"]
            self.ldflags = ["-arch", "arm64", f"-L{self.prefix / 'lib'}"]
        self.env = env
        self.machine = self.work / "machine.ini"
        self.machine.write_text(self.machine_file())

    def machine_file(self) -> str:
        flags = f"c_args = {self.cflags}\ncpp_args = {self.cflags}\nobjc_args = {self.cflags}\n"
        links = f"c_link_args = {self.ldflags}\ncpp_link_args = {self.ldflags}\nobjc_link_args = {self.ldflags}\n"
        text = f"[built-in options]\n{flags}{links}"
        # Meson falls back to CMake packages, which finds Homebrew's libraries.
        text += "[binaries]\ncmake = 'false'\n"
        if self.windows:
            tools = "\n".join(
                f"{key} = '{MINGW}-{tool}'"
                for key, tool in (
                    ("c", "clang"), ("cpp", "clang++"), ("ar", "ar"),
                    ("strip", "strip"), ("windres", "windres"),
                )
            )
            text += (
                f"{tools}\npkg-config = 'pkg-config'\nnasm = 'nasm'\n"
                "[host_machine]\nsystem = 'windows'\ncpu_family = 'x86_64'\n"
                "cpu = 'x86_64'\nendian = 'little'\n"
            )
        return text

    def meson(self, name: str, *options: str, library: str = "static") -> Path:
        build = self.work / "obj" / name
        run(
            "meson", "setup", build, self.src[name],
            "--cross-file" if self.windows else "--native-file", self.machine,
            f"--prefix={self.prefix}", "--libdir=lib", "--buildtype=release",
            f"--default-library={library}", "--wrap-mode=nofallback",
            "-Dauto_features=disabled", *options, env=self.env,
        )
        host = re.search(
            r"-[IL] ?(/opt/homebrew|/usr/local|/usr/include)\S*",
            (build / "compile_commands.json").read_text(),
        )
        if host:
            raise SystemExit(f"{name} uses a host library: {host.group(0)}")
        run("meson", "compile", "-C", build, env=self.env)
        run("meson", "install", "-C", build, "--no-rebuild", env=self.env)
        return build

    def cmake(self, name: str, *options: str) -> None:
        build = self.work / "obj" / name
        cross = (
            ["-DCMAKE_SYSTEM_NAME=Windows", f"-DCMAKE_C_COMPILER={MINGW}-clang",
             f"-DCMAKE_CXX_COMPILER={MINGW}-clang++", f"-DCMAKE_RC_COMPILER={MINGW}-windres"]
            if self.windows
            else [f"-DCMAKE_OSX_DEPLOYMENT_TARGET={MACOS_MINIMUM}", "-DCMAKE_OSX_ARCHITECTURES=arm64"]
        )
        run(
            "cmake", "-G", "Ninja", "-S", self.src[name], "-B", build, *cross,
            "-DCMAKE_BUILD_TYPE=Release", f"-DCMAKE_INSTALL_PREFIX={self.prefix}",
            "-DCMAKE_INSTALL_LIBDIR=lib", "-DBUILD_SHARED_LIBS=OFF",
            "-DCMAKE_POLICY_VERSION_MINIMUM=3.5", *options, env=self.env,
        )
        run("cmake", "--build", build, env=self.env)
        run("cmake", "--install", build, env=self.env)

    def dependencies(self) -> None:
        if self.windows:
            source = self.src["zlib"]
            tools = [f"CC={MINGW}-clang", f"AR={MINGW}-ar", f"RANLIB={MINGW}-ranlib"]
            configure = dict(self.env, CC=f"{MINGW}-clang", AR=f"{MINGW}-ar",
                             RANLIB=f"{MINGW}-ranlib", CHOST=MINGW, CFLAGS=" ".join(self.cflags))
            run("./configure", "--static", f"--prefix={self.prefix}", cwd=source, env=configure)
            run("make", "libz.a", *tools, cwd=source, env=self.env)
            (self.prefix / "include").mkdir(exist_ok=True)
            (self.prefix / "lib/pkgconfig").mkdir(parents=True, exist_ok=True)
            shutil.copy(source / "libz.a", self.prefix / "lib")
            shutil.copy(source / "zlib.pc", self.prefix / "lib/pkgconfig")
            for header in ("zlib.h", "zconf.h"):
                shutil.copy(source / header, self.prefix / "include")
            self.cmake(
                "win-iconv", "-DWIN_ICONV_BUILD_SHARED=OFF", "-DWIN_ICONV_BUILD_EXECUTABLE=OFF"
            )
            # Headers only: libmpv opens ANGLE at run time for D3D11 decoding.
            for directory in ("EGL", "KHR"):
                shutil.copytree(
                    self.src["angle"] / "include" / directory, self.prefix / "include" / directory
                )
        self.cmake("uchardet", "-DBUILD_BINARY=OFF")
        self.meson("freetype", "-Dharfbuzz=disabled", "-Dpng=disabled", "-Dbrotli=disabled")
        self.meson("fribidi", "-Ddocs=false", "-Dbin=false", "-Dtests=false")
        self.meson(
            "harfbuzz", "-Dfreetype=enabled", "-Dtests=disabled", "-Dutilities=disabled",
            "-Ddocs=disabled",
        )
        self.meson(
            "libass", "-Dasm=enabled",
            "-Ddirectwrite=enabled" if self.windows else "-Dcoretext=enabled",
        )
        self.meson("dav1d", "-Denable_tools=false", "-Denable_tests=false")
        self.ffmpeg()
        # Git submodules that the libplacebo tarball leaves empty.
        for name, submodule in (("fast_float", "fast_float"), ("vulkan-headers", "Vulkan-Headers")):
            third_party = self.src["libplacebo"] / "3rdparty" / submodule
            shutil.rmtree(third_party, ignore_errors=True)
            shutil.copytree(self.src[name], third_party)
        self.meson("libplacebo", "-Ddemos=false", "-Dtests=false")

    def ffmpeg(self) -> None:
        build = self.work / "obj/ffmpeg"
        build.mkdir(parents=True)
        # Neither --enable-gpl, --enable-version3 nor --enable-nonfree.
        options = [
            "--enable-static", "--disable-shared", "--enable-pic", "--disable-autodetect",
            "--disable-programs", "--disable-doc", "--disable-debug", "--disable-avdevice",
            # A player needs no encoders beyond mpv's screenshot formats.
            "--disable-encoders", "--enable-encoder=png,mjpeg",
            "--enable-zlib", "--enable-libdav1d", "--pkg-config=pkg-config",
            "--pkg-config-flags=--static",
        ]
        if self.windows:
            options += [
                "--enable-cross-compile", "--arch=x86_64", "--target-os=mingw32",
                f"--cross-prefix={MINGW}-", f"--cc={MINGW}-clang", f"--cxx={MINGW}-clang++",
                "--enable-w32threads", "--enable-schannel",
                "--enable-d3d11va", "--enable-dxva2",
            ]
        else:
            options += [
                "--arch=arm64", "--cc=clang", "--enable-pthreads",
                "--enable-securetransport", "--enable-videotoolbox", "--enable-audiotoolbox",
            ]
        run(
            self.src["ffmpeg"] / "configure", f"--prefix={self.prefix}", *options,
            f"--extra-cflags={' '.join(self.cflags)}", f"--extra-ldflags={' '.join(self.ldflags)}",
            cwd=build, env=self.env,
        )
        license_line = re.search(r'#define FFMPEG_LICENSE "(.*)"', (build / "config.h").read_text())
        if license_line.group(1) != "LGPL version 2.1 or later":
            raise SystemExit(f"FFmpeg is {license_line.group(1)}")
        run("make", f"-j{os.cpu_count()}", cwd=build, env=self.env)
        run("make", "install", cwd=build, env=self.env)

    def mpv(self) -> Path:
        # auto_features is off, so what the player needs is listed here:
        # OpenGL rendering, GPU decoding without copies, and native audio.
        options = [
            "-Dgpl=false", "-Dlibmpv=true", "-Dcplayer=false", "-Dtests=false",
            "-Dbuild-date=false", "-Dgl=enabled", "-Dplain-gl=enabled",
            "-Diconv=enabled", "-Duchardet=enabled", "-Dzlib=enabled",
        ]
        if self.windows:
            options += [
                "-Dwin32-threads=enabled", "-Dgl-win32=enabled", "-Degl-angle=enabled",
                "-Degl-angle-win32=enabled", "-Dd3d-hwaccel=enabled",
                "-Dwasapi=enabled",
            ]
        else:
            options += [
                "-Dcocoa=enabled", "-Dgl-cocoa=enabled", "-Dvideotoolbox-gl=enabled",
                "-Dcoreaudio=enabled",
                # mpv's Cocoa code needs its Swift part, which uses the runtime in macOS.
                "-Dswift-build=enabled", f"-Dswift-flags=-target arm64-apple-macos{MACOS_MINIMUM}",
                "-Dmacos-10-15-4-features=enabled", "-Dmacos-11-features=enabled",
                "-Dmacos-11-3-features=enabled", "-Dmacos-12-features=enabled",
            ]
        self.meson("mpv", *options, library="shared")
        if self.windows:
            library = self.prefix / "bin/libmpv-2.dll"
            run(f"{MINGW}-strip", "--strip-unneeded", library, env=self.env)
        else:
            library = (self.prefix / "lib/libmpv.2.dylib").resolve()
            run("strip", "-x", library)
            run("install_name_tool", "-id", "@rpath/libmpv.2.dylib", library)
        return library

    def check(self, library: Path) -> None:
        """Fail on anything that would only show up on a user's machine."""
        data = library.read_bytes()
        required = [b"-Dgpl=false", b"LGPL version 2.1 or later"]
        if self.windows:
            required += [b"d3d11-egl", b"eglCreatePbufferFromClientBuffer"]
            dump = output(self.src["llvm-mingw"] / f"bin/{MINGW}-objdump", "-p", library)
            imports = set(re.findall(r"DLL Name: (\S+)", dump))
            foreign = sorted(name for name in imports if not WINDOWS_SYSTEM.match(name))
        else:
            required += [b"videotoolbox"]
            lines = output("otool", "-L", library).splitlines()[1:]
            imports = {line.split()[0] for line in lines}
            foreign = sorted(
                name for name in imports
                if not name.startswith(("/usr/lib/", "/System/Library/", "@rpath/libmpv."))
            )
            if "_CGLTexImageIOSurface2D" not in output("nm", "-u", library):
                raise SystemExit("libmpv lacks the VideoToolbox/OpenGL interop")
        missing = [text.decode() for text in required if text not in data]
        if missing or foreign or not imports:
            raise SystemExit(f"libmpv check failed: missing {missing}, foreign imports {foreign}")
        print("imports:", *sorted(imports), sep="\n  ")

    def package(self, library: Path) -> None:
        version = f"{SOURCES['libraries']['mpv']['version']}-{SOURCES['revision']}"
        name = f"kinema-libmpv-{version}-{self.target}"
        stage = self.work / "stage" / name
        (stage / "lib").mkdir(parents=True)
        if self.windows:
            shutil.copy(library, stage / "lib/libmpv-2.dll")
            for dll in ("libEGL.dll", "libGLESv2.dll"):
                shutil.copy(self.src["angle"] / "out/Release" / dll, stage / "lib")
        else:
            target = stage / "lib/libmpv.2.dylib"
            shutil.copy(library, target)
            run("codesign", "--force", "--sign", "-", "--timestamp=none", target)
        lines = []
        for group in ("libraries", "prebuilt", "tools"):
            for item_name, item in for_target(group, self.target).items():
                for file in item["license_files"]:
                    destination = stage / "licenses" / item_name / Path(file).name
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy(self.src[item_name] / file, destination)
                origin = f"\n    built from {item['upstream']} at {item['commit']}" if "commit" in item else ""
                changed = "".join(f"\n    modified by Kinema: {patch}" for patch in item.get("patches", ()))
                lines.append(f"{item_name} {item['version']}: {item['license']}\n    {item['url']}{origin}{changed}\n")
        (stage / "licenses/THIRD-PARTY.txt").write_text(
            "libmpv is built by packaging/native/build.py and used under the GNU LGPL\n"
            "2.1 or later. It statically links the libraries below. The matching source\n"
            f"is {name}-sources.tar.gz, published next to this build at\n"
            f"https://github.com/ThilinaTLM/kinema/releases/tag/native-{version}\n\n"
            + "".join(lines)
        )
        with zipfile.ZipFile(self.out / f"{name}.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zipped:
            for path in sorted(p for p in stage.rglob("*") if p.is_file()):
                info = zipfile.ZipInfo(path.relative_to(stage).as_posix(), (1980, 1, 1, 0, 0, 0))
                info.external_attr = 0o100644 << 16
                info.create_system = 3
                info.compress_type = zipfile.ZIP_DEFLATED
                zipped.writestr(info, path.read_bytes())
        with tarfile.open(self.out / f"{name}-sources.tar.gz", "w:gz") as sources:
            for archive in self.archives.values():
                sources.add(archive, f"{name}-sources/downloads/{archive.name}")
            patches = [
                patch for item in SOURCES["libraries"].values() for patch in item.get("patches", ())
            ]
            for file in ("build.py", "sources.json", *patches):
                sources.add(HERE / file, f"{name}-sources/{file}")


def main(argv: list[str]) -> int:
    if len(argv) != 3 or argv[0] not in TARGETS:
        print(__doc__, file=sys.stderr)
        return 2
    build = Build(argv[0], Path(argv[1]), Path(argv[2]))
    build.dependencies()
    library = build.mpv()
    build.check(library)
    build.package(library)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
