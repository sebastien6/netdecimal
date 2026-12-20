"""Compares the compiled NetDecimal with the live .NET results of the same inputs, prints the categories and draws the chart.

    compare.py inputs.txt expected.txt chart.png [runtime label for the title]
"""
import collections
import sys
from decimal import Decimal
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

from netdecimal import MidpointRounding, NetDecimal


def run(op: str, a: str, b: str, dp: str, mode: str) -> str:
    """Evaluate one input line with the compiled class; errors are reported like the oracle does."""
    try:
        x = NetDecimal(a or "0")
        if op == "parse":
            return str(x)
        y = NetDecimal(b or "0")
        r = {"add": lambda: x + y, "sub": lambda: x - y, "mul": lambda: x * y, "div": lambda: x / y, "rem": lambda: x % y,
             "round": lambda: x.round(int(dp), MidpointRounding.AWAY_FROM_ZERO if mode == "away" else MidpointRounding.TO_EVEN),
             "trunc": x.truncate, "floor": x.floor, "ceil": x.ceiling}[op]
        return str(r())
    except OverflowError:
        return "ERR:overflow"
    except ZeroDivisionError:
        return "ERR:div0"
    except ValueError:
        return "ERR:format"


CATS = ["identical", "same value, other scale (zero result)", "same value, other scale (non-zero)", "DIFFERENT VALUE", "error class differs"]
if __name__ == "__main__":
    inp = Path(sys.argv[1]).read_text().splitlines()
    exp = Path(sys.argv[2]).read_text().splitlines()
    tot: collections.Counter = collections.Counter()
    table: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    samples: dict[tuple, list] = collections.defaultdict(list)
    for line, e in zip(inp, exp, strict=True):
        op, a, b, dp, mode = line.split("|")
        r = run(op, a, b, dp, mode)
        if r == e:
            c = CATS[0]
        elif e.startswith("ERR") or r.startswith("ERR"):
            c = CATS[4]
        elif Decimal(e) == Decimal(r):
            c = CATS[1] if Decimal(e) == 0 else CATS[2]
        else:
            c = CATS[3]
        table[op][c] += 1
        tot[c] += 1
        if c != CATS[0] and len(samples[(op, c)]) < 4:
            samples[(op, c)].append((line, e, r))
    n = len(inp)
    print(f"{n} cases")
    for c in CATS:
        print(f"  {c:42}{tot[c]:9}  {100 * tot[c] / n:7.3f} %")
    for (op, c), rows in sorted(samples.items()):
        if c in (CATS[3], CATS[4]):
            for line, e, r in rows:
                print("  ", op, c[:6], line, "expected", e, "got", r)
    ops = [o for o in ["add", "sub", "mul", "div", "rem", "round", "trunc", "floor", "ceil", "parse"] if o in table]
    fig, ax = plt.subplots(figsize=(11, 5))
    bottom = [0.0] * len(ops)
    colors = ["#33a02c", "#fdbf6f", "#ff7f00", "#e31a1c", "#6a3d9a"]
    for c, col in zip(CATS, colors, strict=True):
        vals = [100 * table[o][c] / sum(table[o].values()) for o in ops]
        ax.bar(ops, vals, bottom=bottom, label=c, color=col)
        bottom = [x + y for x, y in zip(bottom, vals, strict=True)]
    ax.set_ylim(80, 100.2)
    ax.set_ylabel("% of cases (axis starts at 80)")
    runtime = f" {sys.argv[4]}" if len(sys.argv) > 4 else ""  # optional 4th argument: the runtime, for the title
    off = n - tot[CATS[0]]
    exact = f"{tot[CATS[0]]:,} identical" + (f", {off:,} differ (too few to see)" if off else ", none differ")
    ax.set_title(f"Compiled NetDecimal vs live .NET{runtime} System.Decimal, {n:,} fuzzed cases\n{exact}")
    ax.legend(fontsize=8, loc="lower left")
    out = Path(sys.argv[3])
    fig.tight_layout()
    fig.savefig(out, dpi=130)
    print(out)
