"""Draws the performance charts into benchmarks/results/perf.png and perf.html (run `make bench-python` data is measured again here).

Chart 1: ns per operation seen from Python (log scale): .NET reference, Python Decimal, pure-Python NetDecimal, compiled NetDecimal.
Chart 2: the Rust core alone (criterion estimates in target/criterion): typical and wide operands, before and after the 256-bit path.
Chart 3: a sum of 1,000 values: per-item loop against the one-call ``total``.
"""

import json
import random
import sys
import time
from decimal import Decimal, getcontext
from pathlib import Path

import netdecimal
import plotly.graph_objects as go
from netdecimal import NetDecimal, NetDecimalPy
from plotly.subplots import make_subplots

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import charts

DOTNET_NS = {"add": 9, "mul": 14, "div": 81, "round2": 14}  # System.Decimal, .NET 11, same laptop, 1000 operands x 200 passes
BEFORE_NS = {  # criterion means of the core before the safe 256-bit path (4 Dec, same laptop)
    "typical/add": 4.0, "typical/mul": 3.0, "typical/div": 84.5, "wide/add": 388.3, "wide/mul": 1400.4, "wide/div": 764.1,
}


def operand(rng: random.Random) -> str:
    """Return a business-like number: up to 8 integer digits, scale 0 to 6."""
    ip, sc = rng.randint(1, 8), rng.randint(0, 6)
    s = str(rng.randint(1, 9)) + "".join(rng.choice("0123456789") for _ in range(ip - 1))
    return s + ("." + "".join(rng.choice("0123456789") for _ in range(sc)) if sc else "")


def measure(xs: list, ys: list, rnd) -> dict[str, float]:  # type: ignore[type-arg]
    """ns per operation for add, mul, div and round(2)."""
    ops = {
        "add": lambda: [x + y for x, y in zip(xs, ys, strict=True)],
        "mul": lambda: [x * y for x, y in zip(xs, ys, strict=True)],
        "div": lambda: [x / y for x, y in zip(xs, ys, strict=True)],
        "round2": lambda: [rnd(x * y) for x, y in zip(xs, ys, strict=True)],
    }
    out = {}
    for name, f in ops.items():
        f()
        t = time.perf_counter()
        for _ in range(60):
            f()
        out[name] = (time.perf_counter() - t) / (len(xs) * 60) * 1e9
    return out


def criterion_ns(name: str) -> float:
    """Mean time in ns of a criterion benchmark (group/function)."""
    est = json.loads((ROOT / "target" / "criterion" / name / "new" / "estimates.json").read_text())
    return float(est["mean"]["point_estimate"])


if __name__ == "__main__":
    RANDOM_SEED = 42
    rng = random.Random(RANDOM_SEED)
    a, b = [operand(rng) for _ in range(1000)], [operand(rng) for _ in range(1000)]
    getcontext().prec = 28
    py_dec = measure([Decimal(x) for x in a], [Decimal(x) for x in b], lambda d: round(d, 2))
    pure = measure([NetDecimalPy(x) for x in a], [NetDecimalPy(x) for x in b], lambda d: d.round(2))
    comp = measure([NetDecimal(x) for x in a], [NetDecimal(x) for x in b], lambda d: d.round(2))
    fig = make_subplots(rows=1, cols=3, subplot_titles=("From Python: one operation", "Rust core alone (criterion)", "Sum of 1,000 values"), horizontal_spacing=0.07)

    ops = list(DOTNET_NS)
    for label, data, color in [(".NET System.Decimal", DOTNET_NS, "#6a3d9a"), ("Python Decimal (C)", py_dec, "#999999"),
                               ("NetDecimal pure Python", pure, "#e31a1c"), ("NetDecimal compiled (Rust)", comp, "#1f78b4")]:
        fig.add_trace(go.Bar(name=label, x=ops, y=[data[o] for o in ops], marker_color=color, legendgroup="ops",
                             hovertemplate="%{y:.1f} ns<extra>" + label + "</extra>"), row=1, col=1)
    fig.update_yaxes(type="log", dtick=1, title_text="ns per operation (log scale, lower is better)", row=1, col=1)

    names = ["typical/add", "typical/mul", "typical/div", "wide/add", "wide/mul", "wide/div"]
    after = [criterion_ns(n) for n in names]
    fig.add_trace(go.Bar(name="before 256-bit path", x=names, y=[BEFORE_NS[n] for n in names], marker_color="#fdbf6f", legendgroup="core",
                         hovertemplate="%{y:.1f} ns<extra>before 256-bit path</extra>"), row=1, col=2)
    fig.add_trace(go.Bar(name="now", x=names, y=after, marker_color="#33a02c", legendgroup="core",
                         hovertemplate="%{y:.1f} ns<extra>now</extra>"), row=1, col=2)
    fig.update_yaxes(type="log", dtick=1, title_text="ns per operation (log scale)", row=1, col=2)
    fig.update_xaxes(tickangle=-25, row=1, col=2)

    vals = [f"{random.randint(1, 10**8)}.{random.randint(0, 999999):06d}" for _ in range(1000)]
    nds, decs = [NetDecimal(v) for v in vals], [Decimal(v) for v in vals]

    def timed(f) -> float:  # type: ignore[no-untyped-def]
        f()
        t = time.perf_counter()
        for _ in range(1000):
            f()
        return (time.perf_counter() - t) / 1000 * 1e6

    bars = [("Python<br>sum(Decimal)", timed(lambda: sum(decs)), "#999999"),
            ("NetDecimal,<br>item by item", timed(lambda: sum(nds, NetDecimal(0))), "#e31a1c"),
            ("netdecimal.total<br>(one call)", timed(lambda: netdecimal.total(nds)), "#1f78b4")]
    fig.add_trace(go.Bar(x=[x[0] for x in bars], y=[x[1] for x in bars], marker_color=[x[2] for x in bars], showlegend=False,
                         text=[f"{x[1]:.1f} us" for x in bars], textposition="outside", cliponaxis=False,
                         hovertemplate="%{y:.1f} us<extra></extra>"), row=1, col=3)
    fig.update_yaxes(title_text="microseconds for 1,000 values (lower is better)", row=1, col=3)

    charts.base_layout(fig, title=f"netdecimal {netdecimal.__version__}, backend {netdecimal.BACKEND}", width=1500, height=520)
    fig.update_layout(barmode="group", legend={"orientation": "h", "yanchor": "top", "y": -0.18, "xanchor": "center", "x": 0.5},
                      margin={"l": 70, "r": 30, "t": 90, "b": 120})
    charts.save(fig, ROOT / "benchmarks" / "results" / "perf.png")
