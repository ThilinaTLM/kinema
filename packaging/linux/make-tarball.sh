#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
#
# Stage the Linux x86_64 release tarball and its SHA256SUMS.
#
#   packaging/linux/make-tarball.sh VERSION BINARY OUT_DIR
#
# VERSION is the bare version (no leading "v"), BINARY the release
# `kinema-desktop` executable and OUT_DIR an existing or new directory that
# receives `kinema-VERSION-linux-x86_64.tar.gz` and `SHA256SUMS`. The binary is
# not rebuilt here. libmpv and FFmpeg are deliberately NOT bundled on Linux: the user
# installs them (licence review pending, see docs/proposals/desktop-releases.md).
#
# Output is reproducible for the same inputs: entries are sorted, owned by
# root and stamped with SOURCE_DATE_EPOCH (default: the HEAD commit time).
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: $0 VERSION BINARY OUT_DIR" >&2
  exit 2
fi
version=$1
binary=$2
out_dir=$3

if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "error: VERSION must be semver without a leading v, got '$version'" >&2
  exit 2
fi
if [[ ! -f $binary || ! -x $binary ]]; then
  echo "error: BINARY '$binary' is not an executable file" >&2
  exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
brand=$root/crates/kinema-desktop/assets/brand
app_id=dev.tlmtech.kinema
sizes=(16 24 32 48 64 128 256 512)
name=kinema-$version-linux-x86_64

: "${SOURCE_DATE_EPOCH:=$(git -C "$root" log -1 --format=%ct 2>/dev/null || echo 0)}"
export SOURCE_DATE_EPOCH

mkdir -p "$out_dir"
out_dir=$(cd "$out_dir" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
stage=$work/$name

install -D -m 0755 "$binary" "$stage/bin/kinema-desktop"
install -D -m 0644 "$root/packaging/linux/$app_id.desktop" \
  "$stage/share/applications/$app_id.desktop"
install -D -m 0644 "$root/packaging/linux/$app_id.metainfo.xml" \
  "$stage/share/metainfo/$app_id.metainfo.xml"
icons=$stage/share/icons/hicolor
for size in "${sizes[@]}"; do
  for icon in "$app_id" "$app_id-player"; do
    install -D -m 0644 "$brand/png/$size/$icon.png" "$icons/${size}x${size}/apps/$icon.png"
  done
done
install -D -m 0644 "$brand/$app_id.svg" "$icons/scalable/apps/$app_id.svg"
install -D -m 0644 "$brand/$app_id-player.svg" "$icons/scalable/apps/$app_id-player.svg"
install -D -m 0644 "$brand/$app_id-symbolic.svg" "$icons/symbolic/apps/$app_id-symbolic.svg"
install -m 0644 "$root/LICENSE" "$root/NOTICE" "$stage/"

cat >"$stage/README.txt" <<EOF
Kinema $version for Linux x86_64 (pre-release)
==============================================

Kinema is pre-1.0 software. This archive contains the kinema-desktop binary,
its desktop entry, AppStream metadata and icons, laid out as an install prefix
(bin/, share/). It was built on Ubuntu 24.04 and needs glibc 2.39 or newer.

libmpv is NOT included. Install it yourself before using embedded playback:

  Debian/Ubuntu:  sudo apt install libmpv2
  Fedora:         sudo dnf install mpv-libs
  Arch:           sudo pacman -S mpv

If libmpv is installed somewhere the loader cannot find, set MPV_LIBRARY_PATH
to the full path of libmpv.so.2. External mpv or VLC remain optional players.

Kinema also needs a Wayland or X11 session, a working Vulkan driver, and a
session D-Bus with an unlocked Secret Service (for example GNOME Keyring or
KWallet) to store provider credentials. KDE is not required. The binary links
libxkbcommon, libxkbcommon-x11 and libxcb, which desktop installs normally
provide.

Per-user install (copies into ~/.local; remove the same paths to uninstall):

  cp -r bin share ~/.local/
  update-desktop-database ~/.local/share/applications 2>/dev/null || true
  gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor 2>/dev/null || true

Make sure ~/.local/bin is on PATH; the desktop entry runs "kinema-desktop".
Or run ./bin/kinema-desktop directly from this directory.

Verify the download with the SHA256SUMS file published next to it:

  sha256sum -c SHA256SUMS

License: Apache-2.0 (see LICENSE). Third-party notices: see NOTICE.
Source: https://github.com/ThilinaTLM/kinema
EOF
chmod 0644 "$stage/README.txt"

tarball=$name.tar.gz
tar --sort=name --owner=0 --group=0 --numeric-owner \
  --mtime="@$SOURCE_DATE_EPOCH" --format=gnu \
  -C "$work" -cf - "$name" | gzip -9 -n >"$out_dir/$tarball"
(cd "$out_dir" && sha256sum "$tarball" >SHA256SUMS)
echo "$out_dir/$tarball"
