#!/usr/bin/env python3
"""Capture every design-lab scene with the UI driver, or compare two captures.

  python3 scripts/lab-baseline.py capture OUT_DIR [--profiles desktop,tablet-landscape]
          [--scenes a,b] [--light] [--binary PATH] [--jobs N]
  python3 scripts/lab-baseline.py compare BEFORE_DIR AFTER_DIR

Used by the component-library work to prove that a refactor is
pixel-identical on desktop. Scenes come from SCENES and SETTINGS_SCENES in
design_lab.rs (minus the native-player scenes, which need media).
"""
from __future__ import annotations

import argparse
import concurrent.futures as cf
import hashlib
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DRIVER = ROOT / ".nerve/skills/qa-utils/scripts/uidriver.py"
LAB = ROOT / "crates/kinema-desktop/src/design_lab.rs"
SKIP = {"player", "player-native"}


def scenes() -> list[str]:
    src = LAB.read_text()
    out: list[str] = []
    for name in ("SCENES", "SETTINGS_SCENES"):
        m = re.search(rf"const {name}: \[&str; \d+\] = \[(.*?)\];", src, re.S)
        if not m:
            sys.exit(f"cannot find {name} in {LAB}")
        out += [s for s in re.findall(r'"([^"]+)"', m.group(1)) if s not in SKIP]
    return out


def drv(session: str, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(DRIVER), "--session", session, *args],
                          capture_output=True, text=True, cwd=ROOT)


def capture_one(scene: str, profile: str, out: Path, light: bool, binary: str | None) -> str:
    tag = hashlib.sha1(f"{scene}-{profile}-{light}".encode()).hexdigest()[:10]
    session = f"bl-{tag}"
    start = ["start", "--scene", scene, "--profile", profile, "--reduce-motion"]
    if light:
        start.append("--light")
    if binary:
        start += ["--binary", binary]
    r = drv(session, *start)
    try:
        if r.returncode != 0:
            return f"FAIL start {scene}@{profile}: {(r.stderr or r.stdout).strip().splitlines()[-1:]}"
        drv(session, "settle")
        dest = out / profile / f"{scene}.png"
        dest.parent.mkdir(parents=True, exist_ok=True)
        r = drv(session, "shot", str(dest))
        if r.returncode != 0:
            return f"FAIL shot {scene}@{profile}"
        return f"ok {scene}@{profile}"
    finally:
        drv(session, "stop")


def capture(a: argparse.Namespace) -> int:
    out = Path(a.out).resolve()
    names = a.scenes.split(",") if a.scenes else scenes()
    jobs = [(s, p) for p in a.profiles.split(",") for s in names]
    failed = 0
    with cf.ThreadPoolExecutor(a.jobs) as ex:
        for msg in ex.map(lambda j: capture_one(j[0], j[1], out, a.light, a.binary), jobs):
            print(msg, flush=True)
            failed += msg.startswith("FAIL")
    print(f"{len(jobs) - failed}/{len(jobs)} captured into {out}")
    return 1 if failed else 0


def compare(a: argparse.Namespace) -> int:
    before, after = Path(a.before), Path(a.after)
    diffs = 0
    missing = 0
    for b in sorted(before.rglob("*.png")):
        rel = b.relative_to(before)
        n = after / rel
        if not n.exists():
            print(f"missing {rel}")
            missing += 1
            continue
        mark = after.parent / (after.name + "-diff") / rel
        mark.parent.mkdir(parents=True, exist_ok=True)
        r = subprocess.run([sys.executable, str(DRIVER), "diff", str(b), str(n), "--out", str(mark)],
                           capture_output=True, text=True, cwd=ROOT)
        if r.returncode != 0:
            diffs += 1
            print(f"DIFF {rel}: {r.stdout.strip() or r.stderr.strip()}")
    print(f"{diffs} differ, {missing} missing")
    return 1 if diffs or missing else 0


def main() -> int:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("capture")
    c.add_argument("out")
    c.add_argument("--profiles", default="desktop")
    c.add_argument("--scenes")
    c.add_argument("--light", action="store_true")
    c.add_argument("--binary")
    c.add_argument("--jobs", type=int, default=4)
    d = sub.add_parser("compare")
    d.add_argument("before")
    d.add_argument("after")
    a = ap.parse_args()
    return capture(a) if a.cmd == "capture" else compare(a)


if __name__ == "__main__":
    sys.exit(main())
