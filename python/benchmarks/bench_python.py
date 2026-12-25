"""Python-level benchmark: python Decimal vs the pure-Python NetDecimal vs the Rust NetDecimal (same operands, ns per operation).

Run with ``make bench-python``. The operands, the loop and the measuring protocol are the ones every language uses (benchmarks/METHOD.md):
``benchmarks/operands.txt``, 1.5 s warm-up, median of 5 trials, the cost of the loop subtracted. The .NET figures are .NET 11 on the same laptop,
measured by netdecimal-bench (``python bench/perf_matrix.py --only 11``).
"""

import sys
from collections.abc import Callable
from decimal import Decimal, getcontext
from pathlib import Path
from typing import Any

import netdecimal
from netdecimal import NetDecimal, NetDecimalPy

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks"))
import operands
import workload

DOTNET_NS = {"add": 5, "mul": 4, "div": 22, "round2": 14}


def time_one_more(xs: list[Any], ys: list[Any], f: Callable[[Any, Any], Any]) -> float:
    """ns for one more operation, a function of two operands, net of a call to a function that returns its first argument."""
    n = len(xs)
    out: list[Any] = [None] * n

    def call() -> None:
        for i in range(n):
            out[i] = f(xs[i], ys[i])

    def empty() -> None:
        for i in range(n):
            out[i] = xs[i]

    return max(workload.median_ns(call, n) - workload.median_ns(empty, n), 0.0)


def bench(label: str, xs: list, ys: list, method_round: bool, more: dict | None = None) -> None:  # type: ignore[type-arg]
    """Print ns per operation for add, mul, div and round(2), then the operations that exist in every class under another spelling."""
    res = workload.measure(xs, ys, method_round=method_round)
    cells = [f"{op} {res[op]:6.0f} ns ({res[op] / DOTNET_NS[op]:4.0f}x .NET)" for op in workload.OPS]
    cells += [f"{name} {time_one_more(xs, ys, g):6.0f} ns" for name, g in (more or {}).items()]
    print(f"{label:24}" + "  ".join(cells) + f"   [loop {res['loop']:.0f} ns]")


if __name__ == "__main__":
    a, b = operands.load()
    print("backend:", netdecimal.BACKEND)
    getcontext().prec = 28
    # the same extra operations in each class: min of two, "is it an integer", the truncating cast to a 32-bit integer, the bits (the digits for Decimal), and a text read in the syntax of decimal.TryParse (Decimal reads a plain text, the closest it has)
    bench(
        "python Decimal (C)", [Decimal(x) for x in a], [Decimal(x) for x in b], False,
        {"min": lambda x, y: min(x, y), "is_integer": lambda x, _: x == x.to_integral_value(), "to_int": lambda x, _: int(x), "get_bits": lambda x, _: x.as_tuple(), "try_parse": lambda x, _: Decimal(" 1234567.89 ")},
    )  # fmt: skip
    for label, cls in (("NetDecimal pure python", NetDecimalPy), ("NetDecimal compiled", NetDecimal)):
        bench(
            label, [cls(x) for x in a], [cls(x) for x in b], True,
            {"min": lambda x, y: cls.min(x, y), "is_integer": lambda x, _: x.is_integer(), "to_int": lambda x, _: x.to_int64(), "get_bits": lambda x, _: x.get_bits(), "try_parse": lambda x, _: cls.try_parse(" 1,234,567.89- ")},
        )  # fmt: skip
