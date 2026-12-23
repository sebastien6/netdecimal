"""Generate interactive and static NetDecimal performance charts.

Chart 1:
    Python-level nanoseconds per operation:
    .NET reference, Python Decimal, pure-Python NetDecimal,
    and compiled NetDecimal.

Chart 2:
    Rust core Criterion estimates:
    typical and wide operands, before and after the 256-bit path.

Chart 3:
    Time to sum 1,000 values:
    Python Decimal, NetDecimal item by item, and netdecimal.total().

Run:
    make bench-python
    python benchmarks/perf.py

Outputs:
    benchmarks/results/perf.html
    benchmarks/results/perf.png

The HTML report is self-contained and works offline.
The PNG is always generated alongside it.
"""

from __future__ import annotations

import json
import random
import time
from collections.abc import Callable, Sequence
from decimal import Decimal, getcontext
from pathlib import Path
from typing import TypeVar

import netdecimal
import plotly.graph_objects as go
from netdecimal import NetDecimal, NetDecimalPy
from plotly.subplots import make_subplots


# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

ROOT = Path(__file__).resolve().parent.parent
RESULTS_DIR = ROOT / "benchmarks" / "results"
CRITERION_DIR = ROOT / "target" / "criterion"

RANDOM_SEED = 7
OPERAND_COUNT = 1_000
MEASUREMENT_PASSES = 60
SUM_ITEM_COUNT = 1_000
SUM_MEASUREMENT_PASSES = 1_000

DECIMAL_PRECISION = 28

# Reference timings in nanoseconds per operation.
# .NET System.Decimal, .NET 11, same laptop.
DOTNET_NS: dict[str, float] = {
    "add": 9.0,
    "mul": 14.0,
    "div": 81.0,
    "round2": 14.0,
}

# Criterion means before the safe 256-bit path.
# Measurements from the same laptop.
BEFORE_NS: dict[str, float] = {
    "typical/add": 4.0,
    "typical/mul": 3.0,
    "typical/div": 84.5,
    "wide/add": 388.3,
    "wide/mul": 1_400.4,
    "wide/div": 764.1,
}

OPERATIONS = tuple(DOTNET_NS)

CRITERION_CASES = (
    "typical/add",
    "typical/mul",
    "typical/div",
    "wide/add",
    "wide/mul",
    "wide/div",
)

COLORS = {
    "dotnet": "#6a3d9a",
    "decimal": "#999999",
    "pure": "#e31a1c",
    "compiled": "#1f78b4",
    "before": "#fdbf6f",
    "now": "#33a02c",
}


# ---------------------------------------------------------------------------
# Operand generation
# ---------------------------------------------------------------------------

def make_operand(rng: random.Random) -> str:
    """Generate a positive decimal with up to 8 integer digits and 6 decimals."""
    integer_digits = rng.randint(1, 8)
    decimal_digits = rng.randint(0, 6)

    integer_part = str(rng.randint(1, 9)) + "".join(
        rng.choices("0123456789", k=integer_digits - 1)
    )

    if decimal_digits == 0:
        return integer_part

    fractional_part = "".join(
        rng.choices("0123456789", k=decimal_digits)
    )

    return f"{integer_part}.{fractional_part}"


def make_operands(
    count: int,
    seed: int,
) -> tuple[list[str], list[str]]:
    """Generate reproducible operand pairs."""
    rng = random.Random(seed)

    left = [make_operand(rng) for _ in range(count)]
    right = [make_operand(rng) for _ in range(count)]

    return left, right


# ---------------------------------------------------------------------------
# Python-level benchmarks
# ---------------------------------------------------------------------------

T = TypeVar("T")


def measure(
    xs: Sequence[T],
    ys: Sequence[T],
    round_value: Callable[[T], object],
) -> dict[str, float]:
    """Measure average nanoseconds per operation.

    Each benchmark processes all operand pairs in one pass.
    The returned time includes Python iteration and result-list allocation.
    """
    if len(xs) != len(ys):
        raise ValueError(
            f"Operand lengths differ: {len(xs)} != {len(ys)}"
        )

    if not xs:
        raise ValueError("Cannot benchmark empty operand sequences.")

    operations: dict[str, Callable[[], list[object]]] = {
        "add": lambda: [x + y for x, y in zip(xs, ys, strict=True)],
        "mul": lambda: [x * y for x, y in zip(xs, ys, strict=True)],
        "div": lambda: [x / y for x, y in zip(xs, ys, strict=True)],
        "round2": lambda: [
            round_value(x * y)
            for x, y in zip(xs, ys, strict=True)
        ],
    }

    results: dict[str, float] = {}

    for name, operation in operations.items():
        # Warm-up.
        operation()

        start = time.perf_counter()

        for _ in range(MEASUREMENT_PASSES):
            operation()

        elapsed = time.perf_counter() - start

        results[name] = (
            elapsed
            / (len(xs) * MEASUREMENT_PASSES)
            * 1_000_000_000
        )

    return results


def benchmark_python_implementations(
    left: Sequence[str],
    right: Sequence[str],
) -> dict[str, dict[str, float]]:
    """Benchmark Decimal and both NetDecimal implementations."""
    getcontext().prec = DECIMAL_PRECISION

    decimal_left = [Decimal(value) for value in left]
    decimal_right = [Decimal(value) for value in right]

    pure_left = [NetDecimalPy(value) for value in left]
    pure_right = [NetDecimalPy(value) for value in right]

    compiled_left = [NetDecimal(value) for value in left]
    compiled_right = [NetDecimal(value) for value in right]

    return {
        "Python Decimal (C)": measure(
            decimal_left,
            decimal_right,
            lambda value: round(value, 2),
        ),
        "NetDecimal pure Python": measure(
            pure_left,
            pure_right,
            lambda value: value.round(2),
        ),
        "NetDecimal compiled (Rust)": measure(
            compiled_left,
            compiled_right,
            lambda value: value.round(2),
        ),
    }


# ---------------------------------------------------------------------------
# Rust Criterion benchmarks
# ---------------------------------------------------------------------------

def criterion_ns(name: str) -> float:
    """Read the mean nanoseconds per operation from Criterion estimates."""
    estimates_path = (
        CRITERION_DIR
        / name
        / "new"
        / "estimates.json"
    )

    try:
        estimates = json.loads(estimates_path.read_text(encoding="utf-8"))
        return float(estimates["mean"]["point_estimate"])
    except FileNotFoundError as exc:
        raise FileNotFoundError(
            f"Missing Criterion results: {estimates_path}\n"
            "Run the Rust benchmarks before generating this chart."
        ) from exc
    except (KeyError, TypeError, ValueError, json.JSONDecodeError) as exc:
        raise ValueError(
            f"Invalid Criterion estimates file: {estimates_path}"
        ) from exc


def benchmark_rust_core() -> dict[str, float]:
    """Load current Criterion measurements."""
    return {
        name: criterion_ns(name)
        for name in CRITERION_CASES
    }


# ---------------------------------------------------------------------------
# Summation benchmark
# ---------------------------------------------------------------------------

def timed(
    operation: Callable[[], object],
    passes: int = SUM_MEASUREMENT_PASSES,
) -> float:
    """Measure average execution time in microseconds."""
    if passes <= 0:
        raise ValueError("The number of measurement passes must be positive.")

    # Warm-up.
    operation()

    start = time.perf_counter()

    for _ in range(passes):
        operation()

    elapsed = time.perf_counter() - start

    return elapsed / passes * 1_000_000


def benchmark_sum(
    rng: random.Random,
) -> list[tuple[str, float, str]]:
    """Benchmark summing 1,000 decimal values."""
    values = [
        f"{rng.randint(1, 10**8)}.{rng.randint(0, 999999):06d}"
        for _ in range(SUM_ITEM_COUNT)
    ]

    netdecimal_values = [NetDecimal(value) for value in values]
    decimal_values = [Decimal(value) for value in values]

    return [
        (
            "Python sum(Decimal)",
            timed(lambda: sum(decimal_values, Decimal(0))),
            COLORS["decimal"],
        ),
        (
            "NetDecimal, item by item",
            timed(lambda: sum(netdecimal_values, NetDecimal(0))),
            COLORS["pure"],
        ),
        (
            "netdecimal.total (one call)",
            timed(lambda: netdecimal.total(netdecimal_values)),
            COLORS["compiled"],
        ),
    ]


# ---------------------------------------------------------------------------
# Plotly charts
# ---------------------------------------------------------------------------

def add_python_chart(
    fig: go.Figure,
    measurements: dict[str, dict[str, float]],
) -> None:
    """Add Python-level operation timings."""
    series = [
        (
            ".NET System.Decimal",
            DOTNET_NS,
            COLORS["dotnet"],
        ),
        (
            "Python Decimal (C)",
            measurements["Python Decimal (C)"],
            COLORS["decimal"],
        ),
        (
            "NetDecimal pure Python",
            measurements["NetDecimal pure Python"],
            COLORS["pure"],
        ),
        (
            "NetDecimal compiled (Rust)",
            measurements["NetDecimal compiled (Rust)"],
            COLORS["compiled"],
        ),
    ]

    for label, values, color in series:
        fig.add_trace(
            go.Bar(
                name=label,
                x=list(OPERATIONS),
                y=[values[operation] for operation in OPERATIONS],
                marker_color=color,
                legendgroup="python",
                hovertemplate=(
                    "%{x}: %{y:.2f} ns"
                    f"<extra>{label}</extra>"
                ),
            ),
            row=1,
            col=1,
        )


def add_criterion_chart(
    fig: go.Figure,
    measurements: dict[str, float],
) -> None:
    """Add before/after Rust core Criterion timings."""
    names = list(CRITERION_CASES)

    fig.add_trace(
        go.Bar(
            name="before 256-bit path",
            x=names,
            y=[BEFORE_NS[name] for name in names],
            marker_color=COLORS["before"],
            legendgroup="criterion",
            hovertemplate=(
                "%{x}: %{y:.2f} ns"
                "<extra>before 256-bit path</extra>"
            ),
        ),
        row=1,
        col=2,
    )

    fig.add_trace(
        go.Bar(
            name="now",
            x=names,
            y=[measurements[name] for name in names],
            marker_color=COLORS["now"],
            legendgroup="criterion",
            hovertemplate=(
                "%{x}: %{y:.2f} ns"
                "<extra>now</extra>"
            ),
        ),
        row=1,
        col=2,
    )


def add_sum_chart(
    fig: go.Figure,
    measurements: list[tuple[str, float, str]],
) -> None:
    """Add the 1,000-value summation comparison."""
    labels = [label for label, _, _ in measurements]
    values = [value for _, value, _ in measurements]
    colors = [color for _, _, color in measurements]

    fig.add_trace(
        go.Bar(
            x=labels,
            y=values,
            marker_color=colors,
            showlegend=False,
            text=[f"{value:.1f} µs" for value in values],
            textposition="outside",
            cliponaxis=False,
            hovertemplate="%{x}: %{y:.2f} µs<extra></extra>",
        ),
        row=1,
        col=3,
    )


def create_figure(
    python_measurements: dict[str, dict[str, float]],
    rust_measurements: dict[str, float],
    sum_measurements: list[tuple[str, float, str]],
) -> go.Figure:
    """Create the complete three-panel performance report."""
    fig = make_subplots(
        rows=1,
        cols=3,
        subplot_titles=(
            "From Python: one operation",
            "Rust core alone (Criterion)",
            "Sum of 1,000 values",
        ),
        horizontal_spacing=0.11,
    )

    add_python_chart(fig, python_measurements)
    add_criterion_chart(fig, rust_measurements)
    add_sum_chart(fig, sum_measurements)

    fig.update_layout(
        title={
            "text": (
                f"netdecimal 0.2.0, backend {netdecimal.BACKEND}, "
                "Apple silicon laptop"
            ),
            "x": 0.5,
            "xanchor": "center",
        },
        template="plotly_white",
        barmode="group",
        width=1_800,
        height=600,
        margin={
            "t": 120,
            "b": 150,
            "l": 85,
            "r": 40,
        },
        legend={
            "font": {"size": 10},
            "orientation": "h",
            "yanchor": "bottom",
            "y": 1.08,
            "xanchor": "center",
            "x": 0.5,
        },
        font={"size": 11},
    )

    fig.update_yaxes(
        type="log",
        title_text="ns per operation (log scale, lower is better)",
        row=1,
        col=1,
    )

    fig.update_yaxes(
        type="log",
        title_text="ns per operation (log scale)",
        row=1,
        col=2,
    )

    fig.update_yaxes(
        title_text="µs for 1,000 values (lower is better)",
        row=1,
        col=3,
    )

    fig.update_xaxes(
        tickangle=25,
        row=1,
        col=2,
    )

    fig.update_xaxes(
        tickangle=12,
        row=1,
        col=3,
    )

    return fig


# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

def save_figure(fig: go.Figure) -> tuple[Path, Path]:
    """Always export both the interactive HTML and static PNG."""
    RESULTS_DIR.mkdir(parents=True, exist_ok=True)

    html_path = RESULTS_DIR / "perf.html"
    png_path = RESULTS_DIR / "perf.png"

    # Embed Plotly.js so the report works without an internet connection.
    fig.write_html(
        str(html_path),
        full_html=True,
        include_plotlyjs=True,
    )

    # High-resolution static image.
    fig.write_image(
        str(png_path),
        format="png",
        scale=2,
    )

    return html_path, png_path


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

def main() -> None:
    """Run benchmarks and generate the performance report."""
    left, right = make_operands(
        count=OPERAND_COUNT,
        seed=RANDOM_SEED,
    )

    python_measurements = benchmark_python_implementations(
        left,
        right,
    )

    rust_measurements = benchmark_rust_core()

    sum_measurements = benchmark_sum(
        random.Random(RANDOM_SEED + 1)
    )

    fig = create_figure(
        python_measurements,
        rust_measurements,
        sum_measurements,
    )

    html_path, png_path = save_figure(fig)

    print(f"HTML: {html_path}")
    print(f"PNG:  {png_path}")


if __name__ == "__main__":
    main()
