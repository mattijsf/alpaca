#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Measures what the app costs and holds it against tools/budgets.txt.

The numbers come from the `budget` example (core/app/examples/budget.rs), run three times
with the best of each taken, and from the system's own count of the memory it held. The
best of three shrugs off a build that ran just before. A machine with more to do than it
has cores measures badly whatever is done: then the numbers are printed and nothing is
failed.

    tools/budget.py          measure and check
    tools/budget.py --force  check even on a busy machine
"""

import os
import pathlib
import platform
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
RUNS = 3


def budgets():
    found = {}
    for raw in (ROOT / "tools" / "budgets.txt").read_text().splitlines():
        words = raw.split("#")[0].split()
        if len(words) == 2:
            found[words[0]] = float(words[1])
    return found


def measure(binary):
    """One run: every `name number` line it prints, and the most memory it held, in MB."""
    mac = platform.system() == "Darwin"
    done = subprocess.run(
        ["/usr/bin/time", "-l" if mac else "-v", str(binary)],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    numbers = {}
    for line in done.stdout.splitlines():
        words = line.split()
        if len(words) == 2:
            numbers[words[0]] = float(words[1])
    held = re.search(r"(\d+)\s+maximum resident set size", done.stderr) if mac else \
        re.search(r"Maximum resident set size \(kbytes\): (\d+)", done.stderr)
    if held:
        numbers["memory_mb"] = int(held.group(1)) / (1024 * 1024 if mac else 1024)
    return numbers


def main():
    subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-p", "alpaca-core", "--example", "budget"],
        cwd=ROOT, check=True,
    )
    binary = ROOT / "target" / "release" / "examples" / "budget"
    best = {}
    for _ in range(RUNS):
        for name, number in measure(binary).items():
            best[name] = min(number, best.get(name, number))
    most = budgets()
    over = []
    for name in sorted(best):
        limit = most.get(name)
        state = "no budget" if limit is None else "over" if best[name] > limit else "ok"
        if state != "ok":
            over.append(name)
        shown = "-" if limit is None else f"{limit:g}"
        print(f"  {name:28} {best[name]:9.3f}  of {shown:>6}  {state}")
    gone = sorted(set(most) - set(best))
    for name in gone:
        print(f"  {name:28} is in tools/budgets.txt and was not measured")
    load, cores = os.getloadavg()[0], os.cpu_count() or 1
    if load > cores and "--force" not in sys.argv:
        print(f"budget: the machine is busy (load {load:.1f} on {cores} cores): not checked")
        return
    if over or gone:
        print("budget: over, or without a line in tools/budgets.txt: " + ", ".join(over + gone),
              file=sys.stderr)
        sys.exit(1)
    print("budget: within every budget")


if __name__ == "__main__":
    main()
