"""Performance guard that does not depend on the machine.

Each operation is timed next to the standard library `decimal` on the same run, and the ratio is compared with the ratio
recorded in `python/tests/data/perf_baseline.json`. A change that makes an operation clearly slower relative to `decimal` fails; a
faster or a noisy machine does not. Record again after a deliberate change with
`NETDECIMAL_RECORD_PERF=1 pytest tests/test_perf_baseline.py`.

orjson is not part of this: being slower than a library that relies on unsafe code is an accepted price (see test_wire).
"""

from __future__ import annotations

import json
import os
import time
from decimal import Decimal
from pathlib import Path

import pytest

import netdecimal
from netdecimal import NetDecimal

BASELINE = Path(__file__).parent / "data" / "perf_baseline.json"
TOLERANCE = 1.6  # a ratio may grow by 60 % before the test fails
LOOPS = 20000


def _best(fn, repeat: int = 9) -> float:
    times = []
    for _ in range(repeat):
        start = time.perf_counter()
        fn()
        times.append(time.perf_counter() - start)
    return min(times)


def _ratios() -> dict[str, float]:
    a, b = NetDecimal("123456.78"), NetDecimal("3.14159")
    x, y = Decimal("123456.78"), Decimal("3.14159")
    cases = {
        "add": (lambda: a + b, lambda: x + y),
        "mul": (lambda: a * b, lambda: x * y),
        "div": (lambda: a / b, lambda: x / y),
        "round": (lambda: a.round(2), lambda: round(x, 2)),
    }
    result = {}
    for name, (ours, ref) in cases.items():

        def run_ours(f=ours):
            for _ in range(LOOPS):
                f()

        def run_ref(f=ref):
            for _ in range(LOOPS):
                f()

        result[name] = round(_best(run_ours) / _best(run_ref), 3)
    return result


@pytest.mark.skipif(netdecimal.BACKEND != "rust", reason="the baseline describes the compiled backend")
def test_speed_against_stdlib_decimal_has_not_regressed():
    measured = _ratios()
    if os.environ.get("NETDECIMAL_RECORD_PERF") == "1":
        BASELINE.write_text(
            json.dumps({"unit": "time of NetDecimal / time of decimal.Decimal, same run", "ratios": measured}, indent=2) + "\n"
        )
        return
    baseline = json.loads(BASELINE.read_text())["ratios"]
    slower = {k: (measured[k], baseline[k]) for k in baseline if measured[k] > baseline[k] * TOLERANCE}
    assert not slower, f"slower than the recorded baseline (measured, recorded): {slower}"
