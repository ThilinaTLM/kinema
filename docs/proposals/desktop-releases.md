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
- A `v*` tag publishes a GitHub release with a Linux x86_64 tarball and
  `SHA256SUMS` (see [releases](../architecture/development.md#releases)).
  libmpv is not bundled. There are no Windows or macOS release jobs.

## Recommendation

1. **Windows:** an installer (MSI or NSIS) with an embedded EXE icon. Decide how
   libmpv and ANGLE get there: bundle them, or use a pinned, checksummed fetch
   that the user confirms.
2. **macOS:** an app bundle with Info.plist and ICNS, signing and
   notarization. Bundle libmpv inside the app or depend on Homebrew.
3. **Linux:** AppImage and/or Flatpak. Add release history and screenshots
   to AppStream.
4. **Licensing review:** bundling libmpv or FFmpeg brings GPL/LGPL obligations,
   and patent-encumbered codecs carry their own. This review must be finished
   before anything is bundled.

Each new artifact becomes another job in the existing release workflow.

## Open questions

- Which minimum OS versions and architectures should be supported?
- Is bundling libmpv acceptable under its license, or should users install it
  themselves?
- Should there be update notifications or auto-update?
