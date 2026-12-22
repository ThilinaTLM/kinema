---
name: qa-utils
description: >-
  Use when you need to see or check Kinema's GUI: screenshots, clicking or typing in the UI, reading its accessibility tree (buttons, inputs, tabs), recording a screen video of an interaction or animation, comparing screenshots, or checking layout at phone, tablet, TV or desktop window sizes. Works on the ui-probe design-lab scenes on Linux. Not for unit or GPUI interaction tests (`cargo test --features ui-probe-test`).
---

# QA utils

`scripts/uidriver.py` drives a Kinema design-lab scene the way Puppeteer drives a web page: accessibility tree, real input, resizing, screenshots, recordings and layout audits. Use it to verify GUI work with evidence instead of guessing from code. Run it from the repository root:

```sh
D=".nerve/skills/qa-utils/scripts/uidriver.py"
```

## How it sees the UI

Each session runs the `ui-probe` lab in its own Xvfb display, with private session and accessibility (AT-SPI) buses and a temporary HOME, so it never touches the user's display, buses or data. Do not point it, or any other capture tool, at the user's display.

The tree comes from GPUI's AccessKit output: only elements with an `.id(..)` **and** a `.role(..)` appear, named by their `.aria_label(..)`. An element missing from the tree cannot be selected or audited. Fix that in the component, because screen readers miss it too. Text fields do not expose their contents, so confirm typed text with a screenshot.

## Procedure

1. **Build the lab** after any Rust change, or the session runs stale code:
   `cargo build -p kinema-desktop --bin ui-probe --features ui-probe --locked`
2. **Read [learnings.md](learnings.md)**: "Driver" and the section for your scene (confirmed quirks, such as unnamed elements).
3. **Start a session** on the scene that shows your change: `$D start --scene browse-live --profile desktop`. Scenes are listed in `SCENES` and `SETTINGS_SCENES` in `crates/kinema-desktop/src/design_lab.rs`; prefer `-live` scenes, which render the production views with fixture data.
   - Size: `--profile NAME` (table below) or `--size WxH`. The default, 1280×800, is `tablet-landscape`, not desktop.
   - `--reduce-motion` keeps screenshots stable; leave it off when you check motion. `--light` for Light mode, `--scale 2` for HiDPI, `--density touch|tv` for touch or TV metrics (default `pointer`, the desktop app).
   - Parallel sessions: `--session NAME` before the command on every call (`$D --session phone tree`).
   - Title bar: Xvfb gets server decorations; start with `KINEMA_LAB_FRAME=client` in the environment to see the client-drawn header and window controls.
   - Streams states: `KINEMA_LAB_STREAMS=account|checking|loading|none|failed` with a `*-streams` scene seeds account presence or a list state.
4. **Observe:** `$D tree -i` lists interactive elements as `e12 button 'Settings' [x, y, w, h] [states]`. Drop `-i` to see containers too.
5. **Act** on a ref from the last `tree`/`find`, a selector, or `X,Y`. Every action waits for the UI to settle before it returns. When an action opens or closes a window (Settings, for example), the output says so with a `note:` line.
6. **Verify** with a fresh `tree`, `find`, `wait`, `shot` or `diff`. Look at screenshots yourself with your image reader. A command that exited 0 only means the input was sent.
7. **Stop** the session: `$D stop`. It kills every process and deletes the temporary HOME.

## Commands

| Goal | Command |
| --- | --- |
| Accessibility tree | `tree [-i]`, `find SELECTOR`, add `--json` for machine output |
| Windows | `windows` lists them (`*` = active), `window Settings` / `window main` switches |
| Click, hover | `click TARGET [--button 3] [--count 2] [--nth N]`, `hover TARGET` |
| Keyboard | `key Tab shift+Tab Return Escape ctrl+k` (xdotool key names), `type "text"` |
| Drag | `drag SOURCE TARGET [--hold S]` |
| Scroll | `scroll [TARGET] --dy 5` (wheel steps, positive is down; `--dx` sideways) |
| Window size | `resize 360x780` (logical px; the session `--scale` is applied) |
| Wait | `wait SELECTOR [--gone] [--timeout 10]`, `settle` (`settled`, `animating` or `unsettled`) |
| Screenshot | `shot out.png [--annotate]`; `--annotate` draws each ref and box |
| Recording | `record start out.mp4 [--fps 30]` … actions … `record stop --strip` |
| Look at a video | `frames video.mp4 [out.png] [--fps 4] [--crop X,Y,W,H]`: grid of timestamped frames (max 48); `--crop` enlarges one region. `--rate` prints distinct frames/s per burst of motion instead |
| Compare images | `diff before.png after.png [--out marked.png] [--threshold N]`; exit 1 when they differ |
| Layout audit | `audit --profile phone` for the current size |
| Every size at once | `sweep [--profiles phone,tv] [--out DIR] [--density auto\|NAME]` |

**Targets:** a ref (`e12`), a selector, or `X,Y` in window pixels. Selectors: `role`, `role:text` (case-insensitive substring of the name), `role=Exact name`, `role~regex`; an empty role matches any (`:Settings`). Roles are AT-SPI names: `button`, `toggle button`, `entry`, `page tab`, `page tab list`, `list item`, `check box`, `radio button`, `combo box`, `menu item`, `dialog`, `scroll pane`. A ref is re-found by its role/name path, so after the UI changes a ref may report as stale. Run `tree` again then.

**Windows:** every command works on the *active* window: `tree`, input, `shot`, `record`, `audit` and `sweep`, with coordinates relative to that window. A session starts on the main window. A window that opens (Settings is a separate window) stays inactive until you run `window`. If the active window closes, the driver falls back to the main window and says so.

**Recordings** are for motion (transitions, hover feedback, spinners); a screenshot is cheaper for a static state. You cannot watch an MP4, so read the PNG from `record stop --strip` or `frames`; raise `--fps` and add `--crop` for a short transition on one element. A recording keeps the window and size it had at `record start`, so resize and switch windows first. The active window is X-focused, so it renders at up to 60 fps (GPUI caps unfocused windows at 30): check smoothness with `record start --fps 60` and `frames --rate --crop` on the animating element, at 1024×640 or smaller, since larger windows can be limited by Xvfb presentation (about 30 fps at 1440×900).

**Comparing:** `diff` only lossless screenshots from `shot`. MP4 frames carry compression noise, so they differ even when nothing moved.

**Keyboard and TV focus:** after `key Tab` or arrow keys, run `tree -i` and look for `[focused]`. If no element is focused, focus landed on an element without a role or name; record that as a defect. Confirm visible focus with `shot`.

## Layout audits

`sweep` resizes the active window through the profiles at the session's density, with the pointer parked outside it, and writes per profile a screenshot, an annotated screenshot (findings boxed in red) and the findings, plus `contact.png` (all sizes) and `report.json`, to `target/ui-driver/sweeps/` or `--out`. Read `contact.png` first, then the annotated image of each profile with findings.

With `--density auto` it relaunches the lab at each profile's density (column below; UI state resets), and `--density NAME` uses one density everywhere.

| Profile | Logical size | Minimum target | `auto` density |
| --- | --- | --- | --- |
| `phone`, `phone-landscape` | 360×780, 780×360 | 48 | touch |
| `tablet`, `tablet-landscape` | 800×1280, 1280×800 | 48 | touch |
| `tv` | 960×540 (1080p at 2×) | 48, and every element must take focus | tv |
| `desktop` | 1440×900 | 24 | pointer |

| Rule | Means | Usually fix by |
| --- | --- | --- |
| `unlabeled` | Interactive element, or a tab list, list, menu or other group of controls, without an accessible name | `.aria_label(..)` on the component |
| `overlap` | Two interactive elements collide by more than the 4 px focus-ring margin that button hosts may share. One may be completely hidden by the other: check the annotated image | Responsive layout at that size |
| `cut-off` | Pushed past the window's left or right edge rather than clipped by a container (vertical overflow is normal scrolling) | Wrapping, shrinking or collapsing |
| `small-target` | Element's full bounds are below the profile minimum | Larger metrics for touch and TV |
| `not-focusable` | TV only: an enabled element D-pad focus can't reach (items inside a focusable tab list, list or menu are exempt) | Make it focusable |

`not-focusable` checks only the elements in the tree, and grids create items as they scroll into view. To check that a remote reaches everything, press `Tab` and the arrow keys, and check `[focused]` and that the focused item is scrolled fully into view.

Judge findings against your change: `small-target` on touch profiles is expected at pointer density (use `--density auto` to audit touch metrics), while a new `overlap` or `cut-off` at desktop size is a regression. Report counts per profile before and after, and look at the images, because the audit sees only elements in the tree.

## Done

- Anything this skill got wrong, lacked, or cost you time on is fixed (next section).
- The scene that shows your change was checked at the sizes it affects, with screenshots or a filmstrip you looked at.
- The findings your change targets are gone, and the other profiles have no new findings.
- Every session you started is stopped (`$D stop`, and `$D --session NAME stop` for named ones).
- When you report, give the paths of the evidence. Say what you verified in an image and what is only an audit count. Lab captures are review evidence, not visual baselines or proof that a platform works.

## Setup and failures

Needs Linux. Ubuntu: `apt install xvfb x11-xserver-utils xdotool imagemagick dbus at-spi2-core python3-gi gir1.2-atspi-2.0 python3-pil ffmpeg`. A missing tool fails with its name. Errors print `error: …` and exit 2.

- `the lab process exited`: the error ends with the lab's log. An unknown `--scene` panics with the list of scenes; otherwise fix the panic, rebuild, then `stop` and `start`.
- `timed out … accessibility tree`: the scene opened but published no tree. Check the log for a Vulkan or window error.

## Improve this skill

This skill improves through use. When it misled you, lacked something you needed, or cost you time, fix it before you finish, so the next agent does not pay again. Keep it small: every agent reads all of `SKILL.md` on every QA task.

| You learned | Do |
| --- | --- |
| The driver has a bug or lacks a capability, and the fix is small | Fix `scripts/uidriver.py`, add a test to `scripts/test_uidriver.py`, and update the command table if the interface changed. A fixed tool needs no warning text. |
| Text in this skill is wrong or misled you | Correct it in place. |
| A way of using the driver that holds for any scene | One or two sentences in the section of `SKILL.md` it belongs to. |
| A quirk of one scene or window | An entry in [learnings.md](learnings.md), in the format at its top. |
| A defect in Kinema itself | Report it to the user. If agents need a workaround until it is fixed, also add a learnings entry, to be deleted with the fix. |

- Record only what you confirmed by running it, not guesses or failures you could not reproduce.
- Replace before you add: change the sentence or entry that already covers the topic, and delete what has gone stale (a workaround for something now fixed, a sentence the driver no longer matches).
- Budget: `SKILL.md` under 2,000 words (`wc -w`), `learnings.md` under 30 entries. At the limit, merge, move or delete something first.
- Ask the user before you change the isolation rules in "How it sees the UI", drop a check from "Done", or make a large driver change (a new dependency or subsystem).
- After a driver change, run `python3 .nerve/skills/qa-utils/scripts/test_uidriver.py` (CI runs it too) and use the changed command in a session.
- List your changes to the skill in your report. In Nerve the user must re-approve the skill (Settings → Skills) before agents get the new version.
