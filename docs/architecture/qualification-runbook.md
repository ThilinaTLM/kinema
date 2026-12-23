# Qualification runbook

This is the manual, per-OS checklist that turns "compiles and passes CI" into
evidence for the [platform status](development.md#platform-status). Hosted CI
cannot exercise GUI rendering, GPU-surface output, the keyring, the tray, media
keys or sleep inhibition, so a person runs these checks on real hardware.

## Rules

- **Run it on a dedicated OS user account** (or a VM with GPU passthrough for
  the GPU cases). Release builds use the native app directories and the real OS
  keyring, so a personal account mixes test data with real personal records and
  credentials.
- **Results never go into the docs.** Copy the [results template](#results-template)
  into a GitHub issue titled `Qualification: <OS> <version> @ <short commit>`.
  Docs change only when a run changes a [platform status](development.md#platform-status)
  cell; that change links the issue.
- **Never paste secrets, debrid links, loopback URLs or personal paths** into the
  issue. Attach log excerpts only after reviewing them; the
  [logging allowlist](providers.md#logging-and-privacy) is a safeguard, not a
  licence to paste whole logs.
- A case passes only when every expected result holds. Record **Fail** with the
  observed behavior, **Blocked** when a prerequisite is missing (for example no
  debrid account), and **N/A** only where the case lists it. A failure in one
  case does not stop the run.
- One run covers one OS, one session type (Wayland or X11 on Linux), one GPU and
  one commit. Repeat the run for each combination you claim.

## Setup

**Build under test.** Linux: the release tarball from the
[release workflow](development.md#releases) (or a manual workflow run), unpacked
and run as `./bin/kinema-desktop`. Windows and macOS have no published build yet:
build with `cargo run -p kinema-desktop --release --locked` on the commit under
test, with the [prerequisites](development.md#prerequisites) (Windows needs the
ANGLE DLLs next to the executable and libmpv reachable).

**Data locations** (release builds; rules in [data](data.md#locations)):

| | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Data (`catalog.sqlite3`) | `~/.local/share/kinema` | `%LOCALAPPDATA%\TLMTech\Kinema\data` | `~/Library/Application Support/dev.tlmtech.kinema` |
| Config (`settings.toml`) | `~/.config/kinema` | `%LOCALAPPDATA%\TLMTech\Kinema\config` | `~/Library/Application Support/dev.tlmtech.kinema` |
| Cache (media, artwork) | `~/.cache/kinema` | `%LOCALAPPDATA%\TLMTech\Kinema\cache` | `~/Library/Caches/dev.tlmtech.kinema` |
| Logs | `~/.local/state/kinema/logs` | `%LOCALAPPDATA%\TLMTech\Kinema\logs` | `~/Library/Logs/Kinema` |

Linux honors the `XDG_*_HOME` overrides. Start each run with all four removed,
and with no keyring entries under `kinema` or `dev.tlmtech.kinema`; otherwise
the [startup check](data.md#incompatible-data) asks first.

**Test media.** Generate synthetic 1080p clips, so no third-party content is
needed (any FFmpeg with these encoders works; `libaom-av1` replaces `libsvtav1`
if needed):

```sh
for codec in libx264 libx265 libsvtav1; do
  ffmpeg -f lavfi -i testsrc2=size=1920x1080:rate=24 \
    -f lavfi -i sine=frequency=440:sample_rate=48000 \
    -t 300 -c:v "$codec" -pix_fmt yuv420p -c:a aac "kinema-1080p-$codec.mkv"
done
```

Copy one clip into a directory named `Ünïcødé 日本語 🎬` as
`Фильм – テスト (2026).mkv` for the Unicode case.

**Accounts.** The browse case needs only network access. Credentials need any
provider credential (a TMDB read access token or an OpenSubtitles API key). The missing-bytes case needs a
debrid account and a title you are authorized to stream; without one, record it
as **Blocked**.

**OS tools** used for verification:

| | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Keyring | Seahorse or KWalletManager (Secret Service) | Credential Manager → Windows Credentials | Keychain Access |
| Media keys | `playerctl` (MPRIS) | Hardware keys, media flyout (SMTC) | Hardware keys, Control Center → Now Playing |
| Sleep inhibition | `systemd-inhibit --list`, or the desktop's inhibitor list | `powercfg /requests` (elevated) | `pmset -g assertions` |
| Force kill | `kill -9 <pid>` | Task Manager → End task | Activity Monitor → Force Quit |

## Cases

Each case lists steps and the expected result. Shortcuts written `Mod+` mean
Ctrl on Linux and Windows and Cmd on macOS (GPUI `secondary-`); player shortcuts
use literal Ctrl on every OS.

### Q1. Launch

1. Start Kinema with no data, config or cache directories.
2. Quit and start it again.
3. Start it with the network disconnected.

**Expected:** the main window opens within a few seconds with the correct app
icon (taskbar/dock, window switcher) and title; the three directories are
created in the locations above. The second start reuses them. Offline, the
window opens and catalog areas show a distinct offline or failed state, never an
empty "no results" state. No crash dialog, no console window on Windows.

### Q2. Browse

1. Let the Browse grid load, then scroll to the end of several rows.
2. Open a movie detail and a series detail; switch seasons and episodes.
3. Go back with Esc, Alt+Left and Backspace; search with `Mod+F`; refresh with F5.
4. Resize the window from small to full screen; repeat at 100 % and 150–200 %
   display scaling (or a Retina display).

**Expected:** posters and backdrops load without visible stalls while scrolling;
text is never shrunk to fit; layout reflows without overlap at every size and
scale. Navigation and focus rings follow the keyboard. Failed artwork shows a
placeholder, not a blank card.

### Q3. Credentials and keyring

1. Settings → Accounts: add a provider credential, then **Test**.
2. Restart Kinema; open Settings → Accounts.
3. Inspect the OS keyring: find the entry for service `kinema`. Check that
   `settings.toml`, the data directory and today's log do not contain the secret
   (search for a unique fragment; do not paste it anywhere).
4. Lock the keyring (or deny Kinema access when the OS prompts), restart and
   open Settings → Accounts. Unlock and restart again.
5. Remove the credential.

**Expected:** the credential shows as stored after restart and Test reports the
service's verdict. It exists only in the OS keyring. A locked or denied store
shows **access denied** or **store unavailable**, distinct from **missing**, and
other features keep working. After unlocking and restarting it is present again.
Remove deletes the OS entry.

### Q4. Playback: 1080p H.264, HEVC, AV1

For each clip, with the embedded player:

1. Open it with **Open local file** (`Mod+O`).
2. Play for 60 s in windowed mode, then 60 s fullscreen (F); seek with ←/→ and
   Shift+←/→; pause and resume (Space).
3. Close the player window.
4. Once per run: make libmpv unavailable (rename it or point
   `MPV_LIBRARY_PATH` at a missing file) and try to play.

**Expected:** video is correct (no tearing, wrong colors, black frames or
stretching) and A/V stay in sync; seeks land within a second; fullscreen enters
and leaves cleanly. Run once with `KINEMA_PLAYER_DIAGNOSTICS=1` and record the
cadence summary in the issue. Without libmpv, Kinema shows an actionable error
and never falls back to another player. Record the GPU, driver and whether each
codec decoded in hardware, if you can tell.

### Q5. Seek into missing bytes

Needs a debrid account (otherwise **Blocked**).

1. Start a stream of a large file (several GB) so a managed download begins.
2. Before the download passes 20 %, seek to about 80 % with the seek rail.
3. Seek back to the start, then forward again to an unplayed region.
4. Disconnect the network for 30 s during playback, then reconnect.

**Expected:** after each seek the player shows buffering, then resumes at the
target within a reasonable time on the test connection (record it). Playback
never shows content from the wrong position. The network drop produces
buffering followed by recovery, or a clear failure; never a hang without status.

### Q6. Close and quit

1. With no playback, close the main window.
2. With playback active and a usable tray, close the main window.
3. With playback active, use `Mod+Q` (and the menu/tray Quit); choose Cancel,
   then quit for real.
4. Log out of the OS session while a video is playing.

**Expected:** behavior matches
[main window, tray and quit](runtime.md#main-window-tray-and-quit): idle close
quits; active close hides Main (or minimizes on Wayland) with a one-time notice,
or offers Minimize / Quit / Cancel when no tray exists; the quit sheet focuses
Cancel and Cancel keeps everything running. After quitting, no Kinema process
remains. Logout is not delayed by more than a few seconds. On the next launch,
resume progress of the video from step 4 is at most one checkpoint interval old.

### Q7. Tray

1. Find the tray icon; check it in light and dark panel themes.
2. Use Show/Hide, Settings and Quit.
3. Linux only: repeat on a desktop without a tray host (stock GNOME without the
   AppIndicator extension).

**Expected:** the icon is crisp and matches the panel theme; the menu has exactly
Show/Hide, Settings and Quit, and each works. Show restores Main with its state.
Without a tray host, Kinema never hides Main with no way back (see Q6).

### Q8. Media keys

1. Play a clip; use the hardware or OS play/pause, then the OS media overlay.
2. Open two players; focus each in turn and press play/pause.
3. With a series episode, check Next/Previous in the OS overlay against the
   dock's Next/Previous buttons.

**Expected:** the OS overlay shows the title, position and artwork, never a URL
or file path. Commands reach the focused player only. Next/Previous appear in
the overlay exactly when the dock's buttons are enabled, and do the same thing.
Closing the last player removes the entry.

### Q9. Sleep and idle inhibition

1. Play a clip; list the OS inhibitors.
2. Pause and wait 40 s; list again.
3. Resume, then close the player; list again.
4. Play past the display-sleep timeout without touching input.

**Expected:** an inhibitor attributed to Kinema exists while video plays, is
released about 30 s after pausing and immediately after close. The display does
not sleep during playback. An explicit lock or suspend still works while it is
held.

### Q10. Unicode paths

1. Play `Ünïcødé 日本語 🎬/Фильм – テスト (2026).mkv` with Open local file.
2. Drop an external subtitle with a Unicode name onto the player.
3. Linux and macOS: also run with the data directory under a Unicode `HOME`
   or `XDG_DATA_HOME` (Windows: a user profile with a non-ASCII name, if
   available).

**Expected:** the file plays, its name displays correctly in the title, and the
subtitle loads. Startup with Unicode data paths works. Logs contain no file
paths.

### Q11. Cache loss

1. Add titles to the Watchlist and to a new collection, mark one watched, and leave another partly
   played. Stream one title so a managed download exists.
2. Quit, delete the whole cache directory, and start Kinema.
3. Play the previously downloaded title again.

**Expected:** Collections, watched state and resume positions are intact;
artwork reloads; the Transfers popover shows no stale assets; the title
downloads again and plays. No error claims data loss.

### Q12. Shortcuts on non-US keyboard layouts

Test at least German (QWERTZ) and French (AZERTY); add any layout you use.

1. Main window: `Mod+F`, `Mod+O`, `Mod+,`, `Mod+Q`, F5, Alt+Left.
2. Player: open help with `?` and try every listed binding, especially `#`, `[`,
   `]`, `,`, `.`, Z, Shift+N and Shift+P, and keys that need AltGr or Option.
3. Hold ← and ↑ to check key repeat.
4. Type the same characters into a text field (search) and the subtitle search
   title field.

**Expected:** each binding fires on the key that produces its character on the
active layout, and no key triggers a different action. Record every binding that
is unreachable. Held keys repeat; text fields receive the typed characters and
do not trigger player shortcuts.

### Q13. Settings durability

1. Change the theme, poster size and subtitle languages; wait for the save.
2. Immediately force-kill Kinema; start it again.
3. Optional (VM only): change a setting and hard-reset the VM within 1 s of
   the save.
4. Quit; append a line of garbage to `settings.toml`; note its hash; start
   Kinema, change a setting, quit; compare the hash.

**Expected:** after a force kill every change is present. After a hard reset the
file is either the old or the new version, never empty or corrupt (Windows and
macOS have [known debt](development.md#platform-status) here; record the
result). A malformed file is reported, never rewritten on load, and explicit
saves refuse to replace it, so the hash is unchanged.

## Results template

Copy this into the issue and fill in every row.

```markdown
## Environment

- Commit / build: <short sha> / <tarball name or "cargo --release">
- OS and version: <e.g. Windows 11 24H2, macOS 15.4, Fedora 42>
- Session (Linux): <Wayland or X11, desktop and version>
- CPU / GPU / driver: <...>
- Display: <resolution and scale>
- libmpv / FFmpeg: <version and source>
- Keyring backend: <Secret Service provider, Credential Manager, Keychain>
- Keyboard layouts tested: <...>
- Tester and date: <...>

## Results

| Case | Result (Pass/Fail/Blocked/N/A) | Notes (observed behavior, timings, issue links) |
| --- | --- | --- |
| Q1 Launch | | |
| Q2 Browse | | |
| Q3 Credentials and keyring | | |
| Q4 Playback H.264 | | |
| Q4 Playback HEVC | | |
| Q4 Playback AV1 | | |
| Q4 Missing libmpv | | |
| Q5 Seek into missing bytes | | |
| Q6 Close and quit | | |
| Q7 Tray | | |
| Q8 Media keys | | |
| Q9 Sleep inhibition | | |
| Q10 Unicode paths | | |
| Q11 Cache loss | | |
| Q12 Non-US shortcuts | | |
| Q13 Settings durability | | |

## Follow-ups

- <one line per failure, linking the issue that tracks the fix>
```
