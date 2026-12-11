#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Says how much of each crate's source the tests reach, and holds it against
tools/coverage.txt: a crate may not drop more than two points under the share kept there.
It builds everything again with counting on, so it is run by hand and before a release,
not by the gate. It needs cargo-llvm-cov and cargo-nextest (tools/setup.sh).

    tools/coverage.py            measure and check
    tools/coverage.py --keep     measure and write tools/coverage.txt anew
"""

import json
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
KEPT = ROOT / "tools" / "coverage.txt"
ROOM = 2.0


def crate_of(path):
    """The crate a source file belongs to, by its folder; None for what is not ours."""
    try:
        parts = pathlib.Path(path).resolve().relative_to(ROOT).parts
    except ValueError:
        return None
    if parts[0] == "core" and len(parts) > 2:
        return f"core/{parts[1]}"
    if parts[:2] == ("apps", "desktop"):
        return "apps/desktop"
    return None


def measure():
    with tempfile.TemporaryDirectory() as folder:
        out = pathlib.Path(folder) / "coverage.json"
        subprocess.run(
            ["cargo", "llvm-cov", "nextest", "--workspace", "--cargo-profile", "test-release",
             "--json", "--summary-only", "--output-path", str(out)],
            cwd=ROOT, check=True,
        )
        files = json.loads(out.read_text())["data"][0]["files"]
    lines = {}
    for file in files:
        crate = crate_of(file["filename"])
        if crate is None or "/tests/" in file["filename"] or "/examples/" in file["filename"]:
            continue
        count, covered = lines.get(crate, (0, 0))
        summary = file["summary"]["lines"]
        lines[crate] = (count + summary["count"], covered + summary["covered"])
    return {crate: 100.0 * covered / count for crate, (count, covered) in lines.items() if count}


def kept():
    found = {}
    if KEPT.exists():
        for raw in KEPT.read_text().splitlines():
            words = raw.split("#")[0].split()
            if len(words) == 2:
                found[words[0]] = float(words[1])
    return found


def main():
    now = measure()
    before = kept()
    low = []
    for crate in sorted(now):
        was = before.get(crate)
        note = "" if was is None else f"  (kept: {was:.1f})"
        print(f"  {crate:16} {now[crate]:5.1f}% of its lines{note}")
        if was is not None and now[crate] < was - ROOM:
            low.append(crate)
    if "--keep" in sys.argv:
        head = [line for line in KEPT.read_text().splitlines() if line.startswith("#")] \
            if KEPT.exists() else []
        rows = [f"{crate:16} {now[crate]:.1f}" for crate in sorted(now)]
        KEPT.write_text("\n".join(head + rows) + "\n")
        print("coverage: kept in tools/coverage.txt")
    elif low:
        print("coverage: fewer lines reached than kept, by more than "
              f"{ROOM:g} points: {', '.join(low)}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
