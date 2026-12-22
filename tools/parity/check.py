"""Fails when parity.json shows a difference that is not one of the documented ones (see README)."""

import json
import sys
from pathlib import Path

report = json.loads((Path(__file__).resolve().parents[2] / "benchmarks" / "results" / "parity.json").read_text())
bad = []
for suite, data in report["suites"].items():
    for name, counts in data["results"].items():
        # arithmetic: the scale of some zeros and quotients differs from .NET, and a few remainders of extreme operands.
        # convert: the two documented differences of the conversions out of a decimal are counted apart ("known difference").
        allowed = (
            {"identical", "same value, other scale"}
            if suite == "arithmetic"
            else {"identical", "known difference"}
            if suite == "convert"
            else {"identical"}
        )
        for kind, count in counts.items():
            limit = 1e-4 * data["cases"] if suite == "arithmetic" and kind == "different value" else None
            if name != "Python (main)" and kind not in allowed and (limit is None or count > limit):
                bad.append(f"{suite}, {name}: {count} {kind}")
    python, typescript = data["results"].get("Python"), data["results"].get("TypeScript")
    if python != typescript:
        bad.append(f"{suite}: Python and TypeScript differ: {python} / {typescript}")
print("\n".join(bad) or "parity as documented")
sys.exit(1 if bad else 0)
