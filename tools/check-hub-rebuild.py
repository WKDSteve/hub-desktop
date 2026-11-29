#!/usr/bin/env python3
"""Checks that cargo builds hub-desktop again exactly when an embedded interface folder changed.

    python tools/check-hub-rebuild.py [--root <repository>] [--release]

The build script of hub-desktop embeds `ui/dist` into the binary and tells cargo which path to watch. A build script
that runs on every build makes cargo compile the crate on every build as well (half a minute without load, minutes
under load), and one that watches too little ships an old interface. This runs `cargo build -p hub-desktop` through the
cases and reads from cargo's JSON messages whether the crate was compiled or fresh:

1. a second build without a change is fresh;
2. per folder: a changed `index.html` is compiled, and so is putting it back;
3. per folder: without it the crate is compiled, and a second build is fresh;
4. per folder: moved back into place, with the old times of its files, it is compiled, and a second build is fresh.

It changes the folders of the repository while it runs and puts them back as they were (also on an error). A folder
that was not built is left out and said so. The exit code is 1 when a case went the wrong way, 2 when cargo failed.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys

CRATE = "hub-desktop"
# The folders the build script embeds, relative to the repository.
FOLDERS = ["ui/dist"]


class CargoFailed(Exception):
    """cargo failed or did not say what it did with the crate (exit 2)."""


def hub_fresh(messages: str) -> bool | None:
    """Whether cargo's JSON messages say the library of the crate was fresh; None when it is not in them."""
    fresh = None
    for line in messages.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            continue
        if msg.get("reason") != "compiler-artifact":
            continue
        target = msg.get("target") or {}
        if target.get("name") != CRATE.replace("-", "_") or "lib" not in (target.get("kind") or []):
            continue
        fresh = bool(msg.get("fresh"))
    return fresh


def build(root: str, release: bool) -> bool:
    """One cargo build; True when the crate was fresh."""
    cmd = ["cargo", "build", "--locked", "-p", CRATE, "--message-format=json"]
    if release:
        cmd.append("--release")
    run = subprocess.run(cmd, cwd=root, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if run.returncode != 0:
        sys.stderr.write(run.stderr[-4000:])
        raise CargoFailed(f"error: {' '.join(cmd)} failed with exit {run.returncode}")
    fresh = hub_fresh(run.stdout)
    if fresh is None:
        raise CargoFailed(f"error: cargo did not report the library of {CRATE}")
    return fresh


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    parser.add_argument("--release", action="store_true")
    args = parser.parse_args()
    root = os.path.abspath(args.root)
    aside_root = os.path.join(root, "target", "check-hub-rebuild")
    if os.path.exists(aside_root):
        print(f"error: {aside_root} is left from an earlier run; put its folders back or remove it", file=sys.stderr)
        return 2

    results: list[tuple[str, bool]] = []

    def expect(name: str, want_fresh: bool) -> None:
        fresh = build(root, args.release)
        ok = fresh == want_fresh
        got = "fresh" if fresh else "compiled"
        want = "fresh" if want_fresh else "compiled"
        print(f"{'ok  ' if ok else 'FAIL'} {name}: {got} (expected {want})", flush=True)
        results.append((name, ok))

    build(root, args.release)  # bring the crate up to date first
    expect("second build without a change", True)

    for folder in FOLDERS:
        path = os.path.join(root, *folder.split("/"))
        index = os.path.join(path, "index.html")
        if not os.path.isfile(index):
            print(f"note: no {folder}/index.html (not built): its cases are left out")
            continue
        aside = os.path.join(aside_root, folder.replace("/", "_"))
        original = None
        moved = False
        try:
            with open(index, "rb") as f:
                original = f.read()
            with open(index, "wb") as f:
                f.write(original + b"\n<!-- check-hub-rebuild -->\n")
            expect(f"a changed file of {folder}", False)
            with open(index, "wb") as f:
                f.write(original)
            original = None
            expect(f"{folder}: the file put back", False)

            os.makedirs(aside_root, exist_ok=True)
            os.replace(path, aside)
            moved = True
            expect(f"build without {folder}", False)
            expect(f"second build without {folder}", True)
            os.replace(aside, path)
            moved = False
            expect(f"{folder} moved back with its old times", False)
            expect(f"second build after moving {folder} back", True)
        finally:
            if original is not None:
                with open(index, "wb") as f:
                    f.write(original)
            if moved:
                if os.path.exists(path):
                    print(f"error: a new {folder} appeared meanwhile; the one of before is at {aside}", file=sys.stderr)
                else:
                    os.replace(aside, path)
            if os.path.isdir(aside_root) and not os.listdir(aside_root):
                os.rmdir(aside_root)

    failed = [name for name, ok in results if not ok]
    if failed:
        print(f"{len(failed)} of {len(results)} cases went the wrong way: {', '.join(failed)}")
        return 1
    print(f"all {len(results)} cases as expected")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except CargoFailed as failed:
        print(failed, file=sys.stderr)
        sys.exit(2)
