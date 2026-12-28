#!/usr/bin/env python3
"""Tests for the pure parts of uidriver (tree model, selectors, audit rules)."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import uidriver  # noqa: E402
from uidriver import (  # noqa: E402
    DENSITIES, PROFILES, DriverError, Rect, Session, audit, build_tree, distinct_times, format_tree, image_diff,
    motion_bursts, parse_selector, sweep_density)

VIEWPORT = Rect(0, 0, 400, 300)


def node(role, name="", bounds=None, states=("enabled", "focusable"), children=()):
    return {"role": role, "name": name, "bounds": bounds, "states": list(states), "children": list(children)}


def snap(*children, viewport=VIEWPORT, scale=1.0):
    return build_tree({"children": list(children)}, viewport, scale)


def rules(findings):
    return sorted((f["rule"], f["ref"]) for f in findings)


class TreeTests(unittest.TestCase):
    def test_refs_paths_and_duplicate_siblings(self):
        s = snap(node("panel", "", [0, 0, 400, 300], children=[
            node("button", "Play", [0, 0, 50, 50]), node("button", "Play", [60, 0, 50, 50])]))
        self.assertEqual([n.ref for n in s.nodes], ["e1", "e2", "e3"])
        self.assertNotEqual(s.nodes[1].path, s.nodes[2].path)
        self.assertEqual(s.nodes[2].path[-1], ("button", "Play", 1))
        self.assertIs(s.nodes[1].parent, s.nodes[0])

    def test_visible_rect_is_clipped_by_ancestors_and_window(self):
        s = snap(node("panel", "", [0, 50, 400, 100], children=[
            node("button", "Half", [0, 125, 40, 50]), node("button", "Below", [0, 200, 40, 40])]),
            node("button", "Edge", [380, 0, 40, 20]))
        half, below, edge = s.nodes[1], s.nodes[2], s.nodes[3]
        self.assertEqual(half.visible, Rect(0, 125, 40, 25))
        self.assertTrue(below.visible.empty)
        self.assertEqual(edge.visible, Rect(380, 0, 20, 20))

    def test_unknown_bounds_are_none(self):
        s = snap(node("frame", "Window", [-1, -1, -1, -1]))
        self.assertIsNone(s.nodes[0].bounds)
        self.assertIsNone(s.nodes[0].visible)

    def test_signature_changes_with_layout(self):
        a = snap(node("button", "A", [0, 0, 10, 10]))
        b = snap(node("button", "A", [0, 1, 10, 10]))
        self.assertNotEqual(a.signature(), b.signature())
        self.assertEqual(a.signature(), snap(node("button", "A", [0, 0, 10, 10])).signature())

    def test_format_marks_hidden_and_unfocusable(self):
        s = snap(node("panel", "", [0, 0, 400, 100], children=[
            node("button", "Gone", [0, 200, 10, 10]), node("page tab", "Tab", [0, 0, 10, 10], states=("enabled",))]))
        text = format_tree(s, interactive_only=True)
        self.assertIn("e2 button 'Gone' [0, 200, 10, 10] [hidden]", text)
        self.assertIn("[not-focusable]", text)


class SelectorTests(unittest.TestCase):
    def setUp(self):
        self.s = snap(node("button", "Open Settings", [0, 0, 10, 10]), node("entry", "Search", [0, 0, 10, 10]))

    def test_forms(self):
        self.assertEqual([n.ref for n in self.s.find("button")], ["e1"])
        self.assertEqual([n.ref for n in self.s.find("button:settings")], ["e1"])
        self.assertEqual([n.ref for n in self.s.find("button=Settings")], [])
        self.assertEqual([n.ref for n in self.s.find(":search")], ["e2"])
        self.assertEqual([n.ref for n in self.s.find("~^Open")], ["e1"])
        self.assertEqual([n.ref for n in self.s.find("page tab")], [])

    def test_rejects_garbage(self):
        with self.assertRaises(DriverError):
            parse_selector("Button!")

    def test_session_names_are_validated(self):
        with self.assertRaises(DriverError):
            Session.path("../escape")
        self.assertEqual(Session.path("phone-1").name, "phone-1.json")


class AuditTests(unittest.TestCase):
    def test_unlabeled_interactive_only(self):
        s = snap(node("button", "", [0, 0, 50, 50]), node("panel", "", [0, 60, 50, 50]))
        self.assertEqual(rules(audit(s)), [("unlabeled", "e1")])

    def test_unnamed_group_of_controls(self):
        s = snap(node("page tab list", "", [0, 0, 200, 60], children=[
            node("page tab", "Movies", [0, 0, 100, 60])]),
            node("list", "", [0, 70, 200, 60]))
        self.assertEqual(rules(audit(s)), [("unlabeled", "e1")])

    def test_overlap_ignores_nesting_and_focus_rings(self):
        s = snap(
            node("button", "Card", [0, 0, 100, 100], children=[node("button", "Inner", [60, 0, 40, 40])]),
            # Hosts touching within their ring insets are fine.
            node("button", "A", [110, 0, 40, 40]), node("button", "B", [144, 0, 40, 40]),
            # A real collision.
            node("entry", "Search", [200, 0, 120, 40]), node("button", "Tab", [290, 0, 60, 40]))
        self.assertEqual([(f["rule"], f["name"], f["other"]["name"]) for f in audit(s)],
                         [("overlap", "Search", "Tab")])

    def test_small_targets_use_logical_pixels_and_profile(self):
        s = snap(node("button", "Icon", [0, 0, 72, 72]), viewport=Rect(0, 0, 800, 600), scale=2.0)
        self.assertEqual(rules(audit(s, "desktop")), [])
        self.assertEqual(rules(audit(s, "phone")), [("small-target", "e1")])

    def test_cut_off_by_window_but_not_by_scroll_container(self):
        s = snap(
            node("button", "Wide header", [300, 0, 160, 40]),
            node("button", "Below the fold", [0, 280, 40, 40]),
            node("scroll pane", "", [0, 50, 400, 200], children=[node("button", "Row item", [350, 60, 100, 100])]))
        self.assertEqual([(f["rule"], f["name"]) for f in audit(s)], [("cut-off", "Wide header")])

    def test_static_list_items_are_not_targets_but_clickable_rows_are(self):
        s = snap(node("list", "Keys", [0, 0, 400, 100], states=("enabled",), children=[
            node("list item", "Pause: Space", [0, 0, 300, 32], states=("enabled",)),
            node("list item", "Clickable", [0, 40, 300, 32], states=("enabled", "clickable")),
            node("list item", "Focusable", [0, 80, 300, 32])]))
        self.assertEqual(rules(audit(s, "tv")),
                         [("not-focusable", "e3"), ("small-target", "e3"), ("small-target", "e4")])
        self.assertNotIn("Pause", format_tree(s, interactive_only=True))

    def test_dpad_requires_focus_unless_inside_roving_container(self):
        s = snap(
            node("button", "Dead end", [0, 0, 60, 60], states=("enabled",)),
            node("page tab list", "Kind", [100, 0, 200, 60], children=[
                node("page tab", "Movies", [100, 0, 100, 60], states=("enabled",))]))
        self.assertEqual(rules(audit(s, "tv")), [("not-focusable", "e1")])
        self.assertEqual(rules(audit(s, "desktop")), [])


class DensityTests(unittest.TestCase):
    def test_sweep_keeps_the_session_density_unless_asked(self):
        self.assertEqual(sweep_density("phone", None, "pointer"), "pointer")
        self.assertEqual(sweep_density("tv", None, "touch"), "touch")
        self.assertEqual(sweep_density("phone", "tv", "pointer"), "tv")

    def test_auto_follows_the_profile_input(self):
        self.assertEqual([sweep_density(p, "auto", "pointer") for p in ("phone", "tablet", "tv", "desktop")],
                         ["touch", "touch", "tv", "pointer"])
        self.assertTrue(all(spec["density"] in DENSITIES for spec in PROFILES.values()))
        with self.assertRaises(DriverError):
            sweep_density("phone", "compact", "pointer")


class DiffTests(unittest.TestCase):
    def test_changed_pixels_bounds_and_size_mismatch(self):
        from PIL import Image
        with tempfile.TemporaryDirectory() as tmp:
            a, b, c = (Path(tmp) / n for n in ("a.png", "b.png", "c.png"))
            Image.new("RGB", (20, 10), (0, 0, 0)).save(a)
            img = Image.new("RGB", (20, 10), (0, 0, 0))
            for x in (3, 4):
                img.putpixel((x, 5), (9, 9, 9))
            img.save(b)
            Image.new("RGB", (10, 10)).save(c)
            self.assertEqual(image_diff(a, a)["changed_pixels"], 0)
            result = image_diff(a, b, Path(tmp) / "marked.png")
            self.assertEqual((result["changed_pixels"], result["bounds"]), (2, [3, 5, 2, 1]))
            self.assertTrue(Path(result["image"]).exists())
            self.assertEqual(image_diff(a, b, threshold=9)["changed_pixels"], 0)
            self.assertFalse(image_diff(a, c)["same_size"])


class FrameRateTests(unittest.TestCase):
    def test_compression_noise_is_not_a_distinct_frame(self):
        diffs = [(0.0, 3), (1 / 60, 40), (2 / 60, 12), (3 / 60, 13)]
        self.assertEqual(distinct_times(diffs), [1 / 60, 3 / 60])

    def test_bursts_split_on_stillness_and_report_rate(self):
        at_60 = [0.5 + i / 60 for i in range(13)]  # 200 ms of motion at 60 fps
        at_30 = [2.0 + i / 30 for i in range(7)]   # 200 ms at the inactive-window cap
        bursts = motion_bursts(at_60 + at_30 + [4.0])
        self.assertEqual([b["frames"] for b in bursts], [13, 7, 1])
        self.assertEqual([b["rate"] for b in bursts], [60.0, 30.0, None])
        self.assertEqual(bursts[0]["ms"], 200)

    def test_no_motion_is_no_burst(self):
        self.assertEqual(motion_bursts([]), [])


class DisplayTests(unittest.TestCase):
    def fit(self, *queries):
        """Run the fit against fake `xrandr` query outputs; return its changes."""
        replies, changes = iter(queries), []

        def run(args, **_):
            if len(args) > 1:
                changes.append(args[1:])
                return subprocess.CompletedProcess(args, 0, "", "")
            return subprocess.CompletedProcess(args, 0, next(replies), "")

        with mock.patch.object(uidriver.shutil, "which", return_value="xrandr"), \
                mock.patch.object(uidriver.subprocess, "run", run):
            uidriver._fit_output_to_screen({})
        return changes

    def test_a_small_output_is_switched_to_the_screen_size(self):
        changes = self.fit("screen connected 1280x1024+0+0\n", "screen connected 3840x2400+0+0\n")
        self.assertEqual(changes[-1], ["--output", "screen", "--mode", "3840x2400"])

    def test_nothing_changes_without_an_output_or_when_it_already_fits(self):
        self.assertEqual(self.fit("Screen 0: current 3840 x 2400\n"), [])
        self.assertEqual(self.fit("screen connected primary 3840x2400+0+0\n"), [])


class DragTests(unittest.TestCase):
    def drag(self, fail_at=None):
        session = Session("test", {"window": "7"})
        calls = []

        def x(*args, check=True):
            calls.append(args)
            if len(calls) == fail_at:
                raise DriverError("boom")
            return ""

        with mock.patch.object(session, "_x", x), mock.patch.object(uidriver.time, "sleep"):
            try:
                session.drag("10,20", "50,60", steps=2)
            except DriverError:
                pass
        return calls

    def test_moves_in_steps_between_press_and_release(self):
        calls = self.drag()
        self.assertEqual(calls[1][-4:], ("10", "20", "mousedown", "1"))
        self.assertEqual([c[-2:] for c in calls[2:-1]], [("30", "40"), ("50", "60")])
        self.assertEqual(calls[-1], ("mouseup", "1"))

    def test_the_button_is_released_when_a_move_fails(self):
        self.assertEqual(self.drag(fail_at=3)[-1], ("mouseup", "1"))


class StartFailureTests(unittest.TestCase):
    def test_an_exited_lab_fails_at_once_with_its_log(self):
        with tempfile.TemporaryDirectory() as home:
            (Path(home) / "app.log").write_text("thread 'main' panicked: no such scene\n")
            gone = subprocess.Popen([sys.executable, "-c", ""])
            gone.wait()
            session = Session("test", {"home": home, "pids": {"app": gone.pid}})
            with self.assertRaisesRegex(DriverError, "(?s)exited before the lab window.*no such scene"):
                session._wait_for_app(lambda: None, 30, "the lab window")


if __name__ == "__main__":
    unittest.main()
