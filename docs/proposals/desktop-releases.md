# Desktop releases and distribution

**Status:** Draft · **Area:** platform

## Problem

Releases are plain, unsigned archives. Windows and macOS warn on first launch,
there is no installer, and Linux users install libmpv themselves.

## Current state

- `packaging/` has Linux `.desktop` and AppStream files and the generated icons
  (see [development](../architecture/development.md#packaging)).
- Windows and macOS archives [bundle libmpv](../architecture/development.md#bundled-libmpv),
  and ANGLE on Windows. Linux uses the system's libmpv.
- Release: Cut and Release: Publish ship unsigned portable archives: a Linux
  x86_64 tarball, a Windows x86_64 zip and an ad-hoc-signed macOS arm64
  `Kinema.app` zip (see
  [releases](../architecture/development.md#releases)).

## Recommendation

1. **Windows:** an installer (MSI or NSIS) with an embedded EXE icon.
2. **macOS:** Developer ID signing and notarization of the existing bundle.
   Sign the bundled libmpv with the same identity.
3. **Linux:** AppImage and/or Flatpak. Add release history and screenshots
   to AppStream. An AppImage pays off mainly if it bundles libmpv, which needs a Linux
   target in `packaging/native/`; without that it only adds a single-file
   launcher over the tarball.

Each new artifact becomes another matrix entry in the Release: Cut `build` job
and an entry in `packaging/release.py`'s asset list.

## Open questions

- Which minimum OS versions and architectures should be supported?
- Should there be update notifications or auto-update?
