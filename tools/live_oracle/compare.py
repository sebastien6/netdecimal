"""Compare compiled NetDecimal implementations against live .NET results.

Usage:
    compare.py inputs.txt expected.txt chart.png [runtime]
        [--typescript answers.txt]
        [--stamp "text"]

Inputs:
    Each input line contains five pipe-separated fields:
        operation|a|b|decimal_places|rounding_mode

Expected and actual answers:
    Decimal string, or ERR:overflow / ERR:div0 / ERR:format.

Comparison categories:
    - Identical output.
    - Same numeric value, different zero representation.
    - Same numeric value, different non-zero representation.
    - Different numeric value.
    - Error class differs.
    - Invalid implementation output.

Python is evaluated using the compiled NetDecimal class.

The optional TypeScript file contains the answers produced by
tools/parity/eval.mjs arithmetic for the same inputs.
When provided, the chart contains one panel per implementation.

The optional stamp is printed at the bottom of the chart to identify
the tested revision and execution date.
"""

import argparse
import collections
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
from pathlib import Path
from typing import Sequence

import matplotlib

matplotlib.use("Agg")

import matplotlib.pyplot as plt
import plotly.graph_objects as go
from plotly.subplots import make_subplots

from netdecimal import MidpointRounding, NetDecimal


# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

CATEGORIES = (
    "identical",
    "same value, other representation (zero)",
    "same value, other representation (non-zero)",
    "same value, signed zero differs",
    "DIFFERENT VALUE",
    "error class differs",
    "INVALID OUTPUT",
)

OPERATIONS = (
    "add",
    "sub",
    "mul",
    "div",
    "rem",
    "round",
    "trunc",
    "floor",
    "ceil",
    "parse",
)

COLORS = (
    "#33a02c",
    "#fdbf6f",
    "#ff7f00",
    "#e31a1c",
    "#6a3d9a",
    "#a6cee3",
    "#b15928",
)

ERRORS = frozenset({
    "ERR:overflow",
    "ERR:div0",
    "ERR:format",
})

SAMPLE_LIMIT = 4


# ---------------------------------------------------------------------------
# Data structures
# ---------------------------------------------------------------------------

@dataclass(frozen=True, slots=True)
class TestCase:
    """One arithmetic test case."""

    line_number: int
    raw: str
    operation: str
    a: str
    b: str
    decimal_places: str
    rounding_mode: str

    def arguments(self) -> tuple[str, str, str, str, str]:
        """Return the arguments expected by run()."""
        return (
            self.operation,
            self.a,
            self.b,
            self.decimal_places,
            self.rounding_mode,
        )


@dataclass(frozen=True, slots=True)
class Difference:
    """One implementation mismatch."""

    operation: str
    category: str
    input_line: str
    expected: str
    actual: str


@dataclass
class Comparison:
    """Aggregated comparison results."""

    totals: collections.Counter
    operations: dict[str, collections.Counter]
    samples: list[Difference]


# ---------------------------------------------------------------------------
# Input validation
# ---------------------------------------------------------------------------

def read_lines(path: Path) -> list[str]:
    """Read a UTF-8 text file without retaining line terminators."""
    try:
        return path.read_text(encoding="utf-8").splitlines()
    except OSError as exc:
        raise ValueError(f"Cannot read {path}: {exc}") from exc


def parse_inputs(lines: Sequence[str]) -> list[TestCase]:
    """Validate and parse all input test cases."""
    cases = []

    for line_number, line in enumerate(lines, start=1):
        fields = line.split("|")

        if len(fields) != 5:
            raise ValueError(
                f"Input line {line_number}: expected 5 fields, "
                f"received {len(fields)}: {line!r}"
            )

        operation, a, b, decimal_places, rounding_mode = fields

        if operation not in OPERATIONS:
            raise ValueError(
                f"Input line {line_number}: unknown operation "
                f"{operation!r}"
            )

        cases.append(
            TestCase(
                line_number=line_number,
                raw=line,
                operation=operation,
                a=a,
                b=b,
                decimal_places=decimal_places,
                rounding_mode=rounding_mode,
            )
        )

    if not cases:
        raise ValueError("The input file contains no test cases.")

    return cases


def validate_expected(lines: Sequence[str]) -> None:
    """Validate oracle answers before starting comparisons."""
    for line_number, answer in enumerate(lines, start=1):
        if answer in ERRORS:
            continue

        try:
            value = Decimal(answer)
        except InvalidOperation as exc:
            raise ValueError(
                f"Expected answer line {line_number} is invalid: "
                f"{answer!r}"
            ) from exc

        if not value.is_finite():
            raise ValueError(
                f"Expected answer line {line_number} is not finite: "
                f"{answer!r}"
            )


def validate_lengths(
    cases: Sequence[TestCase],
    expected: Sequence[str],
    actual: Sequence[str],
    name: str,
) -> None:
    """Ensure every implementation has exactly one answer per input."""
    if len(cases) != len(expected):
        raise ValueError(
            f"Oracle answer count mismatch: "
            f"{len(cases)} inputs, {len(expected)} expected answers."
        )

    if len(cases) != len(actual):
        raise ValueError(
            f"{name} answer count mismatch: "
            f"{len(cases)} inputs, {len(actual)} answers."
        )


# ---------------------------------------------------------------------------
# Evaluation
# ---------------------------------------------------------------------------

def run(
    op: str,
    a: str,
    b: str,
    dp: str,
    mode: str,
) -> str:
    """Evaluate one input using the compiled NetDecimal implementation."""
    try:
        x = NetDecimal(a or "0")

        match op:
            case "parse":
                result = x

            case "trunc":
                result = x.truncate()

            case "floor":
                result = x.floor()

            case "ceil":
                result = x.ceiling()

            case "round":
                rounding = (
                    MidpointRounding.AWAY_FROM_ZERO
                    if mode == "away"
                    else MidpointRounding.TO_EVEN
                )
                result = x.round(int(dp), rounding)

            case "add" | "sub" | "mul" | "div" | "rem":
                y = NetDecimal(b or "0")

                match op:
                    case "add":
                        result = x + y
                    case "sub":
                        result = x - y
                    case "mul":
                        result = x * y
                    case "div":
                        result = x / y
                    case "rem":
                        result = x % y

            case _:
                raise ValueError(f"Unsupported operation: {op}")

        return str(result)

    except OverflowError:
        return "ERR:overflow"

    except ZeroDivisionError:
        return "ERR:div0"

    except ValueError:
        return "ERR:format"


def evaluate_python(cases: Sequence[TestCase]) -> list[str]:
    """Evaluate every case using the compiled Python binding."""
    return [
        run(*case.arguments())
        for case in cases
    ]


def evaluate_typescript(path: Path) -> list[str]:
    """Load answers produced by the TypeScript implementation."""
    return read_lines(path)


# ---------------------------------------------------------------------------
# Decimal comparison
# ---------------------------------------------------------------------------

def parse_decimal(value: str) -> Decimal | None:
    """Parse a finite decimal, returning None for invalid output."""
    try:
        result = Decimal(value)
    except InvalidOperation:
        return None

    return result if result.is_finite() else None


def category(expected: str, actual: str) -> str:
    """Classify one implementation answer against the .NET oracle."""

    # Exact textual equality is the strongest match.
    if actual == expected:
        return CATEGORIES[0]

    expected_error = expected in ERRORS
    actual_error = actual in ERRORS

    # Any unexpected error representation is an invalid result.
    if actual.startswith("ERR:") and not actual_error:
        return CATEGORIES[6]

    if expected_error or actual_error:
        return CATEGORIES[5]

    want = parse_decimal(expected)
    have = parse_decimal(actual)

    if have is None:
        return CATEGORIES[6]

    if want is None:
        # The oracle should already have been validated.
        raise ValueError(
            f"Invalid oracle decimal answer: {expected!r}"
        )

    # Decimal comparison is exact; no floating-point conversion.
    if want != have:
        return CATEGORIES[4]

    # The values are numerically equal, but their representations differ.
    if want.is_zero():
        if want.is_signed() != have.is_signed():
            return CATEGORIES[3]

        return CATEGORIES[1]

    return CATEGORIES[2]


# ---------------------------------------------------------------------------
# Comparison and reporting
# ---------------------------------------------------------------------------

def score(
    name: str,
    cases: Sequence[TestCase],
    expected: Sequence[str],
    actual: Sequence[str],
) -> Comparison:
    """Compare an implementation and collect statistics and diagnostics."""

    validate_lengths(cases, expected, actual, name)

    totals = collections.Counter()
    operations = collections.defaultdict(collections.Counter)
    samples = []

    for case, want, got in zip(
        cases,
        expected,
        actual,
        strict=True,
    ):
        result = category(want, got)

        operations[case.operation][result] += 1
        totals[result] += 1

        if result != CATEGORIES[0] and len(samples) < SAMPLE_LIMIT * len(CATEGORIES):
            # Keep a bounded number of representative mismatches.
            count = sum(
                1 for sample in samples
                if sample.operation == case.operation
                and sample.category == result
            )

            if count < SAMPLE_LIMIT:
                samples.append(
                    Difference(
                        operation=case.operation,
                        category=result,
                        input_line=case.raw,
                        expected=want,
                        actual=got,
                    )
                )

    print(f"== {name}")
    print(f"{len(cases):,} cases")

    for result in CATEGORIES:
        count = totals[result]
        percentage = 100 * count / len(cases)

        print(
            f"  {result:55}"
            f"{count:9,}  "
            f"{percentage:7.3f} %"
        )

    for sample in samples:
        if sample.category in (
            CATEGORIES[4],
            CATEGORIES[5],
            CATEGORIES[6],
        ):
            print(
                f"  DIFF [{sample.operation}] "
                f"{sample.input_line!r} "
                f"expected={sample.expected!r} "
                f"got={sample.actual!r}"
            )

    return Comparison(
        totals=totals,
        operations=dict(operations),
        samples=samples,
    )


# ---------------------------------------------------------------------------
# Chart generation
# ---------------------------------------------------------------------------

def operation_percentages(
    table: dict[str, collections.Counter],
    operations: Sequence[str],
) -> dict[str, dict[str, float]]:
    """Calculate category percentages for every operation."""

    result = {}

    for operation in operations:
        counts = table[operation]
        total = sum(counts.values())

        if total == 0:
            raise ValueError(
                f"Operation {operation!r} has no comparison results."
            )

        result[operation] = {
            category_name: (
                100 * counts[category_name] / total
            )
            for category_name in CATEGORIES
        }

    return result


def draw_panel(
    ax: plt.Axes,
    name: str,
    comparison: Comparison,
    operations: Sequence[str],
    total_cases: int,
) -> None:
    """Draw the stacked category chart for one implementation."""

    percentages = operation_percentages(
        comparison.operations,
        operations,
    )

    bottom = [0.0] * len(operations)

    for category_name, color in zip(
        CATEGORIES,
        COLORS,
        strict=True,
    ):
        values = [
            percentages[operation][category_name]
            for operation in operations
        ]

        ax.bar(
            operations,
            values,
            bottom=bottom,
            label=category_name,
            color=color,
        )

        bottom = [
            previous + current
            for previous, current in zip(
                bottom,
                values,
                strict=True,
            )
        ]

    identical = comparison.totals[CATEGORIES[0]]
    different = total_cases - identical

    difference_text = (
        f", {different:,} differ"
        if different
        else ", none differ"
    )

    ax.set_ylim(80, 100.2)
    ax.set_ylabel("% of cases (axis starts at 80)")

    ax.set_title(
        f"{name}: {identical:,} identical{difference_text}",
        fontsize=10.5,
        loc="left",
    )


def create_chart(
    comparisons: dict[str, Comparison],
    chart_path: Path,
    runtime: str,
    stamp: str,
    total_cases: int,
) -> None:
    """Always generate an interactive HTML chart and a static PNG."""

    operations = [
        operation
        for operation in OPERATIONS
        if any(
            operation in comparison.operations
            for comparison in comparisons.values()
        )
    ]

    if not operations:
        raise ValueError("No operations available for chart generation.")

    names = list(comparisons)

    fig = make_subplots(
        rows=len(names),
        cols=1,
        shared_xaxes=True,
        vertical_spacing=0.16,
        subplot_titles=names,
    )

    for row, name in enumerate(names, start=1):
        comparison = comparisons[name]

        percentages = operation_percentages(
            comparison.operations,
            operations,
        )

        for category_name, color in zip(
            CATEGORIES,
            COLORS,
            strict=True,
        ):
            counts = [
                comparison.operations[operation][category_name]
                for operation in operations
            ]

            totals = [
                sum(comparison.operations[operation].values())
                for operation in operations
            ]

            values = [
                100 * count / total
                for count, total in zip(counts, totals, strict=True)
            ]

            fig.add_trace(
                go.Bar(
                    name=category_name,
                    x=operations,
                    y=values,
                    marker_color=color,
                    legendgroup=category_name,
                    showlegend=(row == 1),
                    customdata=[
                        [count, total]
                        for count, total in zip(
                            counts,
                            totals,
                            strict=True,
                        )
                    ],
                    hovertemplate=(
                        "<b>%{x}</b><br>"
                        + category_name
                        + "<br>Percentage: %{y:.4f}%"
                        + "<br>Cases: %{customdata[0]:,}"
                        + "<br>Total: %{customdata[1]:,}"
                        + "<extra>"
                        + name
                        + "</extra>"
                    ),
                ),
                row=row,
                col=1,
            )

        identical = comparison.totals[CATEGORIES[0]]
        different = total_cases - identical

        fig.add_annotation(
            x=1,
            y=1.12,
            xref=f"x{row} domain" if row > 1 else "x domain",
            yref=f"y{row} domain" if row > 1 else "y domain",
            text=(
                f"{identical:,} identical / "
                f"{different:,} different"
            ),
            showarrow=False,
            xanchor="right",
            font=dict(size=10),
        )

        fig.update_yaxes(
            range=[80, 100.2],
            title_text="% of cases",
            row=row,
            col=1,
        )

    runtime_label = f" {runtime}" if runtime else ""

    fig.update_layout(
        title=dict(
            text=(
                f"Compiled NetDecimal ({', '.join(names)}) "
                f"vs live .NET{runtime_label} System.Decimal"
                f"<br><sup>{total_cases:,} fuzzed cases</sup>"
            ),
            x=0.5,
        ),
        barmode="stack",
        height=360 * len(names) + 130,
        template="plotly_white",
        hovermode="x unified",
        legend=dict(
            orientation="h",
            yanchor="bottom",
            y=1.02,
            xanchor="center",
            x=0.5,
        ),
        margin=dict(t=130, b=85),
    )

    fig.update_xaxes(title_text="Operation")

    if stamp:
        fig.add_annotation(
            text=stamp,
            xref="paper",
            yref="paper",
            x=1,
            y=-0.16,
            showarrow=False,
            xanchor="right",
            font=dict(size=10, color="gray"),
        )

    # HTML is the primary output.
    html_path = chart_path.with_suffix(".html")

    fig.write_html(
        str(html_path),
        include_plotlyjs=True,
        full_html=True,
    )

    # PNG is always generated alongside HTML.
    png_path = chart_path.with_suffix(".png")

    fig.write_image(
        str(png_path),
        format="png",
        scale=2,
    )

    print(f"HTML: {html_path}")
    print(f"PNG:  {png_path}")

# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def parse_arguments() -> argparse.Namespace:
    """Parse command-line arguments."""

    parser = argparse.ArgumentParser(
        description=(
            "Compare compiled NetDecimal implementations "
            "against live .NET System.Decimal results."
        )
    )

    parser.add_argument("inputs", type=Path)
    parser.add_argument("expected", type=Path)
    parser.add_argument("chart", type=Path)

    parser.add_argument(
        "runtime",
        nargs="?",
        default="",
        help="Runtime label included in the chart title.",
    )

    parser.add_argument(
        "--typescript",
        type=Path,
        help=(
            "Answers from tools/parity/eval.mjs arithmetic "
            "for the same inputs."
        ),
    )

    parser.add_argument(
        "--stamp",
        default="",
        help="Reproducibility stamp printed at the bottom of the chart.",
    )

    return parser.parse_args()


def main() -> None:
    """Run all comparisons and generate the chart."""

    args = parse_arguments()

    input_lines = read_lines(args.inputs)
    expected = read_lines(args.expected)

    cases = parse_inputs(input_lines)

    validate_lengths(
        cases,
        expected,
        expected,
        "Oracle",
    )

    validate_expected(expected)

    # Evaluate the compiled Python implementation.
    python_answers = evaluate_python(cases)

    contenders = {
        "Python": python_answers,
    }

    # Optionally include TypeScript results.
    if args.typescript is not None:
        contenders["TypeScript"] = evaluate_typescript(
            args.typescript
        )

    comparisons = {}

    # Every implementation uses exactly the same comparison logic.
    for name, answers in contenders.items():
        comparisons[name] = score(
            name,
            cases,
            expected,
            answers,
        )

    create_chart(
        comparisons=comparisons,
        chart_path=args.chart,
        runtime=args.runtime,
        stamp=args.stamp,
        total_cases=len(cases),
    )


if __name__ == "__main__":
    main()
