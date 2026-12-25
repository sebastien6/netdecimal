"""The measuring protocol shared by every language (see benchmarks/METHOD.md): the same four operations over the same operands.

The loop is the same everywhere: ``for i in range(n): result[i] = x[i] op y[i]``, into a list that exists before the timing starts (the C# and
TypeScript harnesses do the same with an array). The cost of that loop with the operation left out (``result[i] = x[i]``) is measured with
the same protocol and subtracted, so the figures are ns of the operation itself.

Protocol: warm up by time (1.5 s, which also lets the CPU clock settle and a JIT tier up), then 5 trials of ``PASSES`` passes over all the
operands, the median trial; the collector is stopped while a trial runs.
"""

from __future__ import annotations

import gc
import time
from collections.abc import Callable
from typing import Any

OPS = ("add", "mul", "div", "round2")
WARMUP_S = 1.5
TRIALS = 5
PASSES = 60


def _loops(xs: list[Any], ys: list[Any], out: list[Any], method_round: bool) -> dict[str, Callable[[], None]]:
    n = len(xs)

    def loop() -> None:
        for i in range(n):
            out[i] = xs[i]

    def add() -> None:
        for i in range(n):
            out[i] = xs[i] + ys[i]

    def mul() -> None:
        for i in range(n):
            out[i] = xs[i] * ys[i]

    def div() -> None:
        for i in range(n):
            out[i] = xs[i] / ys[i]

    def round_function() -> None:  # decimal.Decimal: round(x * y, 2)
        for i in range(n):
            out[i] = round(xs[i] * ys[i], 2)

    def round_method() -> None:  # NetDecimal: (x * y).round(2), ToEven like Math.Round(x * y, 2)
        for i in range(n):
            out[i] = (xs[i] * ys[i]).round(2)

    return {"loop": loop, "add": add, "mul": mul, "div": div, "round2": round_method if method_round else round_function}


def median_ns(run: Callable[[], None], n: int, passes: int = PASSES) -> float:
    """Median of ``TRIALS`` trials, in ns per operation, after a warm-up of ``WARMUP_S`` seconds."""
    start = time.perf_counter()
    while time.perf_counter() - start < WARMUP_S:
        run()
    trials = []
    for _ in range(TRIALS):
        gc.collect()
        gc.disable()
        try:
            t = time.perf_counter()
            for _ in range(passes):
                run()
            trials.append((time.perf_counter() - t) / (n * passes) * 1e9)
        finally:
            gc.enable()
    return sorted(trials)[len(trials) // 2]


def measure(xs: list[Any], ys: list[Any], *, method_round: bool) -> dict[str, float]:
    """ns per operation for add, mul, div and round2, net of the loop, plus ``loop`` (its cost, for the record).

    ``method_round``: round with ``(x * y).round(2)`` (NetDecimal) instead of ``round(x * y, 2)`` (``decimal.Decimal``).
    """
    n = len(xs)
    loops = _loops(xs, ys, [None] * n, method_round)
    loop = median_ns(loops["loop"], n)
    res = {op: max(median_ns(loops[op], n) - loop, 0.0) for op in OPS}
    res["loop"] = loop
    return res
