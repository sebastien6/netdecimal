"""Draws benchmarks/results/parity.json (written by run.py) into benchmarks/results/parity.png and parity.html."""

import argparse
import json
import sys
from pathlib import Path

import plotly.graph_objects as go

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import charts

RESULTS = Path(__file__).resolve().parents[2] / "benchmarks" / "results"
SERIES = [
    ("TypeScript", "TypeScript", "#2a78d6"),
    ("Python", "Python, this change", "#1baf7a"),
    ("Python (main)", "Python, before (main)", "#eda100"),
]
SUITES = [  # a suite that the report does not hold (an older report) is left out
    ("arithmetic", "Arithmetic<br>+ - * / % round parse"),
    ("double", "(decimal)double cast"),
    ("single", "(decimal)float cast"),
    ("convert", "Casts and conversions<br>(integers, float, double)"),
    ("members", "Members<br>Sign, Min, Max, IsInteger ..."),
    ("bits", "GetBits / new Decimal(int[4])"),
    ("parse", "TryParse<br>NumberStyles.Number"),
    ("styles", "Parse with NumberStyles<br>and 9 cultures"),
    ("format", "ToString(format, culture)<br>C E F G N P R and custom"),
    ("json", "JSON text<br>vs Newtonsoft.Json"),
]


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
    ap.add_argument("--output", type=Path, default=RESULTS / "parity.png", help="the PNG; the HTML page is written next to it")
    ap.add_argument("--stamp", default="", help="printed at the bottom right: which netdecimal and when")
    ap.add_argument("--label", default="8", help="the .NET runtime that was compared, for the texts of the chart (8, or 10.0.16)")
    args = ap.parse_args()
    major = int(args.label.split(".")[0])
    report = json.loads(args.input.read_text())["suites"]
    suites = [(key, name) for key, name in SUITES if key in report]
    series = [s for s in SERIES if s[0] in report["arithmetic"]["results"]]  # "Python (main)" needs run.py --baseline
    if len(series) == 2:  # no baseline: "this change" has nothing to be compared with
        series = [(k, "Python" if k == "Python" else label, color) for k, label, color in series]

    fig = go.Figure()
    rows = [f"{name}<br>{report[s]['cases']:,} cases" for s, name in suites]
    for key, label, color in series:
        xs, texts, hovers = [], [], []
        for suite, _ in suites:
            data = report[suite]
            counts, cases = data["results"][key], data["cases"]
            identical = counts.get("identical", 0)
            known = counts.get("known difference", 0) + counts.get("same value, other scale", 0)
            differ = cases - identical - known
            notes = ([f"{known:,} known"] if known else []) + ([f"{differ:,} different"] if differ else [])
            texts.append(percent(identical, cases) + (f"  ({', '.join(notes)})" if notes else "  (none differ)"))
            xs.append(100 * identical / cases)
            hovers.append(f"{identical:,} of {cases:,} identical<br>{known:,} known, {differ:,} different")
        fig.add_trace(
            go.Bar(
                name=label, y=rows, x=xs, orientation="h", marker_color=color, text=texts, textposition="outside", cliponaxis=False,
                textfont={"size": 11}, customdata=hovers, hovertemplate="%{customdata}<extra>" + label + "</extra>",
            )
        )
    height = 280 + 24 * len(series) * len(suites)
    charts.base_layout(
        fig,
        title=f"netdecimal compared with real .NET {args.label} (System.Decimal, Newtonsoft.Json) on the same random inputs",
        width=1180,
        height=height,
    )
    fig.update_layout(
        barmode="group",
        bargap=0.25,
        bargroupgap=0.06,
        legend={"orientation": "h", "yanchor": "bottom", "y": 1.0, "xanchor": "center", "x": 0.4},
        margin={"l": 230, "r": 30, "t": 95, "b": 170},
    )
    fig.update_xaxes(range=[0, 135], tickvals=[0, 25, 50, 75, 100], title_text=f"answers identical to .NET {args.label}, character for character (%)")
    fig.update_yaxes(autorange="reversed", showgrid=False)
    charts.footnote(
        fig,
        "Arithmetic: the differences are remainders (%) of extreme operands, where netdecimal is mathematically exact and "
        + (f".NET {args.label} throws OverflowException." if major >= 10 else f".NET {args.label} returns a wrong value.")
        + "\nKnown: documented differences, such as negative zero, which netdecimal does not have. Different: any other (arithmetic: as above).",
        y=-(95 + 60) / height,  # paper units: below the axis title
        x=0,
        size=10,
    )
    if args.stamp:
        charts.footnote(fig, args.stamp, y=-(95 + 105) / height, x=1, anchor="right", size=10)
    charts.save(fig, args.output)


if __name__ == "__main__":
    main()
