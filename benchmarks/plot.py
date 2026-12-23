"""Draws the performance charts into benchmarks/results/perf.png (run `make bench-python` data is measured again here).

Chart 1: ns per operation seen from Python (log scale): .NET reference, Python Decimal, pure-Python NetDecimal, compiled NetDecimal.
Chart 2: the Rust core alone (criterion estimates in target/criterion): typical and wide operands, before and after the 256-bit path.
Chart 3: a sum of 1,000 values: per-item loop against the one-call ``total``.
"""

import json
import random
import time
from decimal import Decimal, getcontext
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

import netdecimal
from netdecimal import NetDecimal, NetDecimalPy

ROOT = Path(__file__).resolve().parent.parent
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
    fig, axes = plt.subplots(1, 3, figsize=(18, 5.2))

    ax = axes[0]
    ops = list(DOTNET_NS)
    series = [(".NET System.Decimal", DOTNET_NS, "#6a3d9a"), ("Python Decimal (C)", py_dec, "#999999"),
              ("NetDecimal pure Python", pure, "#e31a1c"), ("NetDecimal compiled (Rust)", comp, "#1f78b4")]
    w = 0.2
    for i, (label, data, color) in enumerate(series):
        ax.bar([j + (i - 1.5) * w for j in range(len(ops))], [data[o] for o in ops], w, label=label, color=color)
    ax.set_xticks(range(len(ops)), ops)
    ax.set_yscale("log")
    ax.set_ylabel("ns per operation (log scale, lower is better)")
    ax.set_title("From Python: one operation")
    ax.legend(fontsize=8)

    ax = axes[1]
    names = ["typical/add", "typical/mul", "typical/div", "wide/add", "wide/mul", "wide/div"]
    after = [criterion_ns(n) for n in names]
    ax.bar([i - 0.2 for i in range(len(names))], [BEFORE_NS[n] for n in names], 0.4, label="before 256-bit path", color="#fdbf6f")
    ax.bar([i + 0.2 for i in range(len(names))], after, 0.4, label="now", color="#33a02c")
    ax.set_xticks(range(len(names)), names, rotation=25)
    ax.set_yscale("log")
    ax.set_ylabel("ns per operation (log scale)")
    ax.set_title("Rust core alone (criterion)")
    ax.legend(fontsize=8)

    ax = axes[2]
    vals = [f"{random.randint(1, 10**8)}.{random.randint(0, 999999):06d}" for _ in range(1000)]
    nds, decs = [NetDecimal(v) for v in vals], [Decimal(v) for v in vals]

    def timed(f) -> float:  # type: ignore[no-untyped-def]
        f()
        t = time.perf_counter()
        for _ in range(1000):
            f()
        return (time.perf_counter() - t) / 1000 * 1e6

    bars = [("Python sum(Decimal)", timed(lambda: sum(decs)), "#999999"),
            ("NetDecimal, item by item", timed(lambda: sum(nds, NetDecimal(0))), "#e31a1c"),
            ("netdecimal.total (one call)", timed(lambda: netdecimal.total(nds)), "#1f78b4")]
    ax.bar([x[0] for x in bars], [x[1] for x in bars], color=[x[2] for x in bars])
    for i, (_, v, _) in enumerate(bars):
        ax.text(i, v, f"{v:.1f} us", ha="center", va="bottom", fontsize=9)
    ax.set_ylabel("microseconds for 1,000 values (lower is better)")
    ax.set_title("Sum of 1,000 values")
    ax.tick_params(axis="x", labelrotation=12)

    fig.suptitle(f"netdecimal 0.2.0, backend {netdecimal.BACKEND}, Apple silicon laptop", fontsize=11)
    fig.tight_layout()
    out = ROOT / "benchmarks" / "results" / "perf.png"
    fig.savefig(out, dpi=130)
    print(out)
