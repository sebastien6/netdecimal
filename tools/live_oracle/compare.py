"""Compares the compiled NetDecimal with the live .NET results of the same inputs, prints the categories and draws the chart.

    compare.py inputs.txt expected.txt chart.png [runtime label for the title] [--typescript answers.txt] [--stamp "text"]

Python is evaluated here. ``--typescript`` is the answer file of ``tools/parity/eval.mjs arithmetic`` for the same inputs: the chart then
has a second panel. ``--stamp`` is printed at the bottom of the chart (which netdecimal, when), so a new chart always differs from the old one.
"""
import argparse
import collections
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
OPS = ["add", "sub", "mul", "div", "rem", "round", "trunc", "floor", "ceil", "parse"]
COLORS = ["#33a02c", "#fdbf6f", "#ff7f00", "#e31a1c", "#6a3d9a"]


def category(expected: str, got: str) -> str:
    """The class of one answer against what .NET said."""
    if got == expected:
        return CATS[0]
    if expected.startswith("ERR") or got.startswith("ERR"):
        return CATS[4]
    want, have = Decimal(expected), Decimal(got)
    if want.compare(have) == 0:  # numeric equality: "1.0" and "1.00" differ as text but not as values
        return CATS[1] if want.is_zero() else CATS[2]
    return CATS[3]


def score(name: str, inp: list[str], exp: list[str], got: list[str]) -> dict[str, collections.Counter]:
    """Count the categories per operation, print the table and a few samples of what is really different."""
    tot: collections.Counter = collections.Counter()
    table: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    samples: dict[tuple, list] = collections.defaultdict(list)
    for line, e, r in zip(inp, exp, got, strict=True):
        op = line.split("|", 1)[0]
        c = category(e, r)
        table[op][c] += 1
        tot[c] += 1
        if c != CATS[0] and len(samples[(op, c)]) < 4:
            samples[(op, c)].append((line, e, r))
    n = len(inp)
    print(f"== {name}\n{n} cases")
    for c in CATS:
        print(f"  {c:42}{tot[c]:9}  {100 * tot[c] / n:7.3f} %")
    for (op, c), rows in sorted(samples.items()):
        if c in (CATS[3], CATS[4]):
            for line, e, r in rows:
                print("  ", op, c[:6], line, "expected", e, "got", r)
    return table


def main() -> None:
    """Score the contenders and draw one panel each."""
    ap = argparse.ArgumentParser()
    ap.add_argument("inputs")
    ap.add_argument("expected")
    ap.add_argument("chart")
    ap.add_argument("runtime", nargs="?", default="")
    ap.add_argument("--typescript", help="answers of tools/parity/eval.mjs arithmetic for the same inputs")
    ap.add_argument("--stamp", default="")
    args = ap.parse_args()
    inp = Path(args.inputs).read_text().splitlines()
    exp = Path(args.expected).read_text().splitlines()
    contenders = {"Python": [run(*line.split("|")) for line in inp]}
    if args.typescript:
        contenders["TypeScript"] = Path(args.typescript).read_text().splitlines()
    tables = {name: score(name, inp, exp, got) for name, got in contenders.items()}
    n = len(inp)
    ops = [o for o in OPS if o in tables["Python"]]
    fig, axes = plt.subplots(len(tables), 1, figsize=(11, 3.3 * len(tables) + 0.9), sharex=True, squeeze=False)
    for ax, (name, table) in zip(axes[:, 0], tables.items(), strict=True):
        bottom = [0.0] * len(ops)
        for c, col in zip(CATS, COLORS, strict=True):
            vals = [100 * table[o][c] / sum(table[o].values()) for o in ops]
            ax.bar(ops, vals, bottom=bottom, label=c, color=col)
            bottom = [x + y for x, y in zip(bottom, vals, strict=True)]
        identical = sum(table[o][CATS[0]] for o in ops)
        off = n - identical
        ax.set_ylim(80, 100.2)
        ax.set_ylabel("% of cases (axis starts at 80)")
        ax.set_title(f"{name}: {identical:,} identical" + (f", {off:,} differ (too few to see)" if off else ", none differ"), fontsize=10.5, loc="left")
    handles, labels = axes[0, 0].get_legend_handles_labels()
    fig.legend(handles, labels, fontsize=8, loc="upper center", ncols=len(labels), frameon=False, bbox_to_anchor=(0.5, 0.955))
    runtime = f" {args.runtime}" if args.runtime else ""
    fig.suptitle(f"Compiled NetDecimal (Python, TypeScript) vs live .NET{runtime} System.Decimal, {n:,} fuzzed cases" if args.typescript
                 else f"Compiled NetDecimal vs live .NET{runtime} System.Decimal, {n:,} fuzzed cases", fontsize=12)
    if args.stamp:
        fig.text(0.99, 0.008, args.stamp, ha="right", fontsize=7.5, color="#52514e")
    fig.tight_layout(rect=(0, 0.02, 1, 0.93))
    out = Path(args.chart)
    fig.savefig(out, dpi=130)
    print(out)


if __name__ == "__main__":
    main()
