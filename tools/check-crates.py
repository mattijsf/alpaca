#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks the workspace's crates against tools/layers.txt: each crate depends only on the
crates it may, the heavy outside crates are each used in one place, every crate with
features that are on by default also builds with them off, and the crates meant for every
system build for the browser and for Android that way.

    tools/check-crates.py            all of it
    tools/check-crates.py --layers   the dependencies only, which needs no build
"""

import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ["wasm32-unknown-unknown", "aarch64-linux-android"]


def read_layers():
    """The three sections of layers.txt: uses, only (both name -> set of names), portable."""
    uses, only, portable = {}, {}, []
    section = None
    for raw in (ROOT / "tools" / "layers.txt").read_text().splitlines():
        line = raw.split("#")[0].strip()
        if not line:
            continue
        if line.startswith("["):
            section = line.strip("[]")
        elif section == "portable":
            portable.append(line)
        else:
            name, _, rest = line.partition(":")
            {"uses": uses, "only": only}[section][name.strip()] = set(rest.split())
    return uses, only, portable


def packages():
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(out)["packages"]


def workspace():
    """Every crate of the workspace with the names of what it depends on directly. What only
    its tests depend on is left out: a test may make a zip or read a picture."""
    return {
        p["name"]: {d["name"] for d in p["dependencies"] if d.get("kind") != "dev"}
        for p in packages()
    }


def check_features():
    """A crate whose features are on by default builds with them off as well."""
    wrong = []
    for package in packages():
        if not package["features"].get("default"):
            continue
        done = subprocess.run(
            ["cargo", "clippy", "--release", "--quiet", "-p", package["name"],
             "--no-default-features", "--", "-D", "warnings"],
            cwd=ROOT, capture_output=True, text=True,
        )
        if done.returncode != 0:
            wrong.append(f"{package['name']} does not build with its default features off:\n"
                         f"{done.stderr.strip()}")
    return wrong


def check_layers(uses, only):
    crates = workspace()
    wrong = []
    for name, depends in sorted(crates.items()):
        if name not in uses:
            wrong.append(f"{name} has no line under [uses] in tools/layers.txt")
            continue
        for other in sorted(depends & set(crates)):
            if other not in uses[name]:
                wrong.append(f"{name} depends on {other}, which its line does not allow")
        for outside in sorted(depends & set(only)):
            if name not in only[outside]:
                wrong.append(f"{name} depends on {outside}, which only "
                             f"{', '.join(sorted(only[outside]))} may")
    for name in sorted(set(uses) - set(crates)):
        wrong.append(f"tools/layers.txt names {name}, which is no crate of the workspace")
    return wrong


def check_portable(portable):
    wrong = []
    installed = subprocess.run(
        ["rustup", "target", "list", "--installed"], capture_output=True, text=True,
    ).stdout.split()
    for target in TARGETS:
        if target not in installed:
            subprocess.run(["rustup", "target", "add", target], check=True,
                           capture_output=True)
        for name in portable:
            done = subprocess.run(
                ["cargo", "check", "--release", "--quiet", "-p", name,
                 "--no-default-features", "--target", target],
                cwd=ROOT, capture_output=True, text=True,
            )
            if done.returncode != 0:
                wrong.append(f"{name} does not build for {target}:\n{done.stderr.strip()}")
    return wrong


def main():
    uses, only, portable = read_layers()
    wrong = check_layers(uses, only)
    if "--layers" not in sys.argv:
        wrong += check_features()
        wrong += check_portable(portable)
    for line in wrong:
        print(f"check-crates: {line}", file=sys.stderr)
    if wrong:
        sys.exit(1)
    what = "layers hold" if "--layers" in sys.argv else (
        f"layers hold; default features can be off; {', '.join(portable)} build for "
        f"{' and '.join(TARGETS)}")
    print(f"check-crates: {what}")


if __name__ == "__main__":
    main()
