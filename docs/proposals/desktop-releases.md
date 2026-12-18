# Desktop releases and distribution

**Status:** Draft · **Area:** platform

## Problem

Only Linux has a published build (a plain tarball). Windows and macOS users must
build from source, and embedded playback depends on native libraries that users
must find themselves.

## Current state

- `packaging/` has Linux `.desktop` and AppStream files and the generated icons
  (see [development](../architecture/development.md#packaging)).
- libmpv is loaded dynamically and not bundled. Windows also needs ANGLE DLLs
  next to the executable.
- Release: Cut and Release: Publish ship unsigned portable archives: a Linux
  x86_64 tarball, a Windows x86_64 zip and an ad-hoc-signed macOS arm64
  `Kinema.app` zip (see
  [releases](../architecture/development.md#releases)). Nothing is bundled.
- On Apple silicon, an app started from Finder does not find Homebrew's
  libmpv (`/opt/homebrew/lib` is not on the default dylib search path), so
  embedded playback needs `MPV_LIBRARY_PATH`. The loader could also try the
  Homebrew prefixes.

## Recommendation

1. **Windows:** an installer (MSI or NSIS) with an embedded EXE icon. Decide how
   libmpv and ANGLE get there: bundle them, or use a pinned, checksummed fetch
   that the user confirms.
2. **macOS:** Developer ID signing and notarization of the existing bundle.
   Bundle libmpv inside the app or depend on Homebrew.
3. **Linux:** AppImage and/or Flatpak. Add release history and screenshots
   to AppStream. An AppImage pays off mainly once libmpv can be bundled;
   until then it only adds a single-file launcher over the tarball.
4. **Licensing review:** bundling libmpv or FFmpeg brings GPL/LGPL obligations,
   and patent-encumbered codecs carry their own. This review must be finished
   before anything is bundled.

Each new artifact becomes another matrix entry in the Release: Cut `build` job
and an entry in `packaging/release.py`'s asset list.

## Open questions

- Which minimum OS versions and architectures should be supported?
- Is bundling libmpv acceptable under its license, or should users install it
  themselves?
- Should there be update notifications or auto-update?
