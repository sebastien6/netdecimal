"""Draws benchmarks/results/parity.json (written by run.py) into benchmarks/results/parity.png."""

import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

RESULTS = Path(__file__).resolve().parents[2] / "benchmarks" / "results"
SERIES = [
    ("TypeScript", "TypeScript", "#2a78d6"),
    ("Python", "Python, this change", "#1baf7a"),
    ("Python (main)", "Python, before (main)", "#eda100"),
]
SUITES = [  # a suite that the report does not hold (an older report) is left out
    ("arithmetic", "Arithmetic\n+ - * / % round parse"),
    ("double", "(decimal)double cast"),
    ("single", "(decimal)float cast"),
    ("convert", "Casts and conversions\n(integers, float, double)"),
    ("members", "Members\nSign, Min, Max, IsInteger ..."),
    ("bits", "GetBits / new Decimal(int[4])"),
    ("parse", "TryParse\nNumberStyles.Number"),
    ("json", "JSON text\nvs Newtonsoft.Json"),
]
INK, MUTED, GRID = "#0b0b0b", "#52514e", "#e1e0d9"


def percent(identical: int, cases: int) -> str:
    """Never rounds a partial result up to 100 %."""
    if identical == cases:
        return "100 %"
    value = 100 * identical / cases
    return f"{value:.4f} %" if value > 99.9 else f"{value:.1f} %"


def main() -> None:
    """Draw the chart."""
    ap = argparse.ArgumentParser()
    ap.add_argument("--input", type=Path, default=RESULTS / "parity.json")
    ap.add_argument("--output", type=Path, default=RESULTS / "parity.png")
    ap.add_argument("--stamp", default="", help="printed at the bottom right: which netdecimal and when")
    ap.add_argument("--label", default="8", help="the .NET runtime that was compared, for the texts of the chart (8, or 10.0.16)")
    args = ap.parse_args()
    major = int(args.label.split(".")[0])
    report = json.loads(args.input.read_text())["suites"]
    suites = [(key, name) for key, name in SUITES if key in report]
    fig, ax = plt.subplots(figsize=(11, 1.6 + 0.62 * len(suites)))
    series = [s for s in SERIES if s[0] in report["arithmetic"]["results"]]  # "Python (main)" needs run.py --baseline
    if len(series) == 2:  # no baseline: "this change" has nothing to be compared with
        series = [(k, "Python" if k == "Python" else label, color) for k, label, color in series]
    height = 0.26
    for row, (suite, _) in enumerate(suites):
        data = report[suite]
        for i, (key, label, color) in enumerate(series):
            identical, cases = data["results"][key].get("identical", 0), data["cases"]
            y = row + (i - (len(series) - 1) / 2) * (height + 0.015)
            ax.barh(y, 100 * identical / cases, height, color=color, label=label if row == 0 else None)
            counts = data["results"][key]
            known = counts.get("known difference", 0) + counts.get("same value, other scale", 0)
            differ = cases - identical - known
            notes = ([f"{known:,} known"] if known else []) + ([f"{differ:,} different"] if differ else [])
            text = percent(identical, cases) + (f"  ({', '.join(notes)})" if notes else "  (none differ)")
            ax.text(101, y, text, va="center", fontsize=9.5, color=INK)
    ax.set_yticks(range(len(suites)), [f"{name}\n{report[s]['cases']:,} cases" for s, name in suites], color=INK)
    ax.invert_yaxis()
    ax.set_xlim(0, 128)
    ax.set_xticks(range(0, 101, 25))
    ax.set_xlabel(f"answers identical to .NET {args.label}, character for character (%)", color=MUTED)
    ax.tick_params(colors=MUTED, length=0)
    ax.xaxis.grid(True, color=GRID, linewidth=0.8)
    ax.set_axisbelow(True)
    for side in ("top", "right", "bottom"):
        ax.spines[side].set_visible(False)
    ax.spines["left"].set_color(GRID)
    ax.legend(loc="lower center", bbox_to_anchor=(0.45, 1.0), ncols=3, frameon=False, fontsize=10)
    fig.suptitle(
        f"netdecimal compared with real .NET {args.label} (System.Decimal, Newtonsoft.Json) on the same random inputs",
        color=INK,
        fontsize=12.5,
    )
    fig.text(
        0.01,
        0.012,
        "Arithmetic: the differences are remainders (%) of extreme operands, where netdecimal is mathematically exact and "
        + (f".NET {args.label} throws OverflowException." if major >= 10 else f".NET {args.label} returns a wrong value.")
        + "\nKnown: documented differences, such as negative zero, which netdecimal does not have. Different: any other (arithmetic: as above).",
        fontsize=8.5,
        color=MUTED,
    )
    if args.stamp:
        fig.text(0.99, 0.012, args.stamp, ha="right", fontsize=7.5, color=MUTED)
    fig.tight_layout(rect=(0, 0.06, 1, 0.98))
    fig.savefig(args.output, dpi=140)
    print(args.output)


if __name__ == "__main__":
    main()
