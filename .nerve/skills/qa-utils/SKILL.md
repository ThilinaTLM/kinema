---
name: qa-utils
description: >-
  Use when you need to see or check Kinema's GUI: screenshots, clicking or typing in the UI, reading its accessibility tree (buttons, inputs, tabs), recording a screen video of an interaction or animation, comparing screenshots, or checking layout at phone, tablet, TV or desktop window sizes. Works on the ui-probe design-lab scenes on Linux. Not for unit or GPUI interaction tests (`cargo test --features ui-probe-test`).
---

# QA utils

`scripts/uidriver.py` drives a Kinema design-lab scene the way Puppeteer drives a web page. It reads the UI's accessibility tree, sends real mouse and keyboard input, resizes the window, takes screenshots and recordings, and audits layout. Use it to verify GUI work with evidence instead of guessing from code.

Run it from the repository root:

```sh
D=".nerve/skills/qa-utils/scripts/uidriver.py"
```

## How it sees the UI

Each session runs the `ui-probe` lab in its own Xvfb display, with a private session D-Bus, a private accessibility (AT-SPI) bus and a temporary HOME. It never uses the user's display, buses, settings or database, and nothing it does reaches the user's desktop. Do not point it, or any other capture tool, at the user's display.

The tree comes from GPUI's AccessKit output: only elements with an `.id(..)` **and** a `.role(..)` appear, named by their `.aria_label(..)`. An element missing from the tree cannot be selected or audited. Treat that as a defect in the component and fix it there, because screen readers miss it too. Text fields do not expose their contents, so confirm typed text with a screenshot.

## Procedure

1. **Build the lab** after any Rust change, or the session runs stale code:
   `cargo build -p kinema-desktop --bin ui-probe --features ui-probe --locked`
2. **Start a session** on the scene that shows your change. Scene names are in `SCENES` and `SETTINGS_SCENES` in `crates/kinema-desktop/src/design_lab.rs`. `-live` scenes render the production views with fixture data. Prefer them when checking real screens.
   `$D start --scene browse-live --profile desktop`
   - Size: `--profile NAME` (table below) or `--size WxH`. The default is 1280×800, which is the `tablet-landscape` size, not desktop.
   - `--reduce-motion` turns UI animations off, which keeps screenshots stable. Leave it off when you check motion.
   - `--light` for Light mode, `--scale 2` for HiDPI.
   - For parallel sessions put `--session NAME` before the command on every call: `$D --session phone tree`.
3. **Observe:** `$D tree -i` lists interactive elements as `e12 button 'Settings' [x, y, w, h] [states]`. Drop `-i` to see containers too.
4. **Act** on a ref from the last `tree`/`find`, a selector, or `X,Y`. Every action waits for the UI to settle before it returns. When an action opens or closes a window (Settings, for example), the output says so with a `note:` line.
5. **Verify** with a fresh `tree`, `find`, `wait`, `shot` or `diff`. Look at screenshots yourself with your image reader. A command that exited 0 only means the input was sent.
6. **Stop** the session: `$D stop`. It kills every process and deletes the temporary HOME.

## Commands

| Goal | Command |
| --- | --- |
| Accessibility tree | `tree [-i]`, `find SELECTOR`, add `--json` for machine output |
| Windows | `windows` lists them (`*` = active), `window Settings` / `window main` switches |
| Click, hover | `click TARGET [--button 3] [--count 2] [--nth N]`, `hover TARGET` |
| Keyboard | `key Tab shift+Tab Return Escape ctrl+k` (xdotool key names), `type "text"` |
| Scroll | `scroll [TARGET] --dy 5` (wheel steps, positive is down; `--dx` sideways) |
| Window size | `resize 360x780` (logical px; the session `--scale` is applied) |
| Wait | `wait SELECTOR [--gone] [--timeout 10]`, `settle` (`settled`, `animating` or `unsettled`) |
| Screenshot | `shot out.png [--annotate]`; `--annotate` draws each ref and box |
| Recording | `record start out.mp4 [--fps 30]` … actions … `record stop --strip` |
| Look at a video | `frames video.mp4 [out.png] [--fps 4] [--crop X,Y,W,H]`: grid of timestamped frames (max 48); `--crop` enlarges one region |
| Compare images | `diff before.png after.png [--out marked.png] [--threshold N]`; exit 1 when they differ |
| Layout audit | `audit --profile phone` for the current size |
| Every size at once | `sweep [--profiles phone,tv] [--out DIR]` |

**Targets:** a ref (`e12`), a selector, or `X,Y` in window pixels. Selectors are `role` (any element of that role), `role:text` (case-insensitive substring of the name), `role=Exact name` and `role~regex`. Leave the role empty to match any role (`:Settings`). Roles are AT-SPI names: `button`, `toggle button`, `entry`, `page tab`, `page tab list`, `list item`, `check box`, `radio button`, `combo box`, `menu item`, `dialog`, `scroll pane`. A ref is re-found by its role/name path, so after the UI changes a ref may report as stale. Run `tree` again then.

**Windows:** every command works on the *active* window: `tree`, input, `shot`, `record`, `audit` and `sweep`, with coordinates relative to that window. A session starts on the main window. A window that opens (Settings is a separate window) stays inactive until you run `window`. If the active window closes, the driver falls back to the main window and says so.

**Recordings:** you cannot watch an MP4, so use `record stop --strip` or `frames` and read the PNG. Raise `--fps` and add `--crop` to inspect a short transition on one element. A recording captures the window that was active at `record start`, at the size it had then, so resize and switch windows before starting. Use recordings for motion, such as transitions, hover feedback or a spinner. For a static state a screenshot is cheaper.

**Comparing:** `diff` only lossless screenshots from `shot`. Frames taken from an MP4 carry compression noise and differ in a large share of pixels even when nothing moved.

**Keyboard and TV focus:** after `key Tab` or arrow keys, run `tree -i` and look for `[focused]`. If no element is focused, focus landed on an element without a role or name; record that as a defect. Confirm visible focus with `shot`.

## Layout audits

`sweep` resizes the active window through the profiles. It parks the pointer outside the window, so no card shows hover, and then writes a screenshot, an annotated screenshot and the findings for each, plus `contact.png` (all sizes in one image) and `report.json`, under `target/ui-driver/sweeps/` unless `--out` is given. Read `contact.png` first, then the annotated image of a profile with findings. Findings are boxed in red.

| Profile | Logical size | Minimum target |
| --- | --- | --- |
| `phone`, `phone-landscape` | 360×780, 780×360 | 48 |
| `tablet`, `tablet-landscape` | 800×1280, 1280×800 | 48 |
| `tv` | 960×540 (1080p at 2×) | 48, and every element must take focus |
| `desktop` | 1440×900 | 24 |

| Rule | Means | Usually fix by |
| --- | --- | --- |
| `unlabeled` | Interactive element, or a tab list, list, menu or other group of controls, without an accessible name | `.aria_label(..)` on the component |
| `overlap` | Two interactive elements collide by more than the 4 px focus-ring margin that button hosts may share. One may be completely hidden by the other: check the annotated image | Responsive layout at that size |
| `cut-off` | Pushed past the window's left or right edge rather than clipped by a container (vertical overflow is normal scrolling) | Wrapping, shrinking or collapsing |
| `small-target` | Element's full bounds are below the profile minimum | Larger metrics for touch and TV |
| `not-focusable` | TV only: an enabled element D-pad focus can't reach (items inside a focusable tab list, list or menu are exempt) | Make it focusable |

`not-focusable` checks only the elements in the tree, and grids create items as they scroll into view. Whether a remote can reach everything is a traversal question: press `Tab` and the arrow keys, and check `[focused]` and that the focused item is scrolled fully into view.

Judge findings against the change you are making. A `small-target` on touch profiles is expected until touch metrics exist, while a new `overlap` or `cut-off` at desktop size is a regression. Report counts per profile before and after your change, and look at the images: the audit only sees elements that are in the tree.

## Done

- The scene that shows your change was checked at the sizes it affects, with screenshots or a filmstrip you looked at.
- The findings your change targets are gone, and the other profiles have no new findings.
- Every session you started is stopped (`$D stop`, and `$D --session NAME stop` for named ones).
- When you report, give the paths of the evidence. Say what you verified in an image and what is only an audit count. Lab captures are review evidence, not visual baselines or proof that a platform works.

## Setup and failures

Needs Linux with `Xvfb`, `xdotool`, ImageMagick (`import`), `dbus-daemon`, `gdbus`, at-spi2-core, `python3-gi` with Atspi 2.0, Pillow and `ffmpeg`. Ubuntu: `apt install xvfb xdotool imagemagick dbus at-spi2-core python3-gi gir1.2-atspi-2.0 python3-pil ffmpeg`. A missing tool fails with its name. Errors print `error: …` and exit 2.

- `the lab process exited`: the error includes the end of the lab's log. Fix the panic, rebuild, then `stop` and `start`.
- `timed out … accessibility tree`: the scene opened but published no tree. Check the log for a Vulkan or window error.
- Tests for the driver's pure logic: `python3 .nerve/skills/qa-utils/scripts/test_uidriver.py` (also run in CI). Run them after you edit the driver.
