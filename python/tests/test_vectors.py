"""Replay of 114,543 operations recorded from the real .NET System.Decimal (data only, no .NET needed)."""

import collections
import gzip
from decimal import Decimal

import pytest

from netdecimal import BACKEND, MidpointRounding, NetDecimal, NetDecimalPy
from paths import TESTDATA

DATA = TESTDATA
# remainder of extreme operands: .NET itself is inexact there (documented, not reproduced)
KNOWN_VALUE_DIFFS = {
    "79228162514264337593543950335",
    "79228162514264337593543950334",
}  # dividends; divisor 1.0000000000000000000000000001


def _lines(name: str) -> list[str]:
    return gzip.decompress((DATA / name).read_bytes()).decode().splitlines()


def _run(cls: type, op: str, a: str, b: str, dp: str, mode: str) -> str:
    try:
        x = cls(a or "0")
        y = cls(b or "0")
        if op == "parse":
            r = x
        elif op == "add":
            r = x + y
        elif op == "sub":
            r = x - y
        elif op == "mul":
            r = x * y
        elif op == "div":
            r = x / y
        elif op == "rem":
            r = x % y
        elif op == "round":
            r = x.round(int(dp), MidpointRounding(mode))
        elif op == "trunc":
            r = x.truncate()
        elif op == "floor":
            r = x.floor()
        else:
            r = x.ceiling()
        return str(r)
    except OverflowError:
        return "ERR:overflow"
    except ZeroDivisionError:
        return "ERR:div0"
    except ValueError:
        return "ERR:format"


@pytest.mark.parametrize("cls", [NetDecimalPy, NetDecimal], ids=["python", BACKEND])
def test_dotnet_vectors(cls: type) -> None:
    inputs = [line.split("|") for line in _lines("vector-inputs.txt.gz")]
    expected = _lines("vector-expected-dotnet.txt.gz")
    assert len(inputs) == len(expected) == 114543
    stats: collections.Counter[str] = collections.Counter()
    for (op, a, b, dp, mode), e in zip(inputs, expected, strict=True):
        r = _run(cls, op, a, b, dp, mode)
        if r == e:
            stats["identical"] += 1
        elif e.startswith("ERR") or r.startswith("ERR"):
            stats["error class"] += 1
        elif Decimal(r) == Decimal(e):
            stats["scale only"] += 1
        else:
            stats["value"] += 1
            assert (
                op == "rem"
                and b == "1.0000000000000000000000000001"
                and a.lstrip("-") in KNOWN_VALUE_DIFFS
            ), (op, a, b, e, r)
    assert stats["error class"] == 0
    # the scale of every result is .NET's too: only the known remainders differ
    assert stats["scale only"] == 0, stats
    assert stats["value"] <= 3
    assert stats["identical"] >= len(inputs) - 3, stats


def test_rust_is_at_least_as_close_to_dotnet_as_python() -> None:
    """The compiled class and the pure-Python reference may differ only where the compiled one is closer to the recorded .NET text."""
    if BACKEND != "rust":
        pytest.skip("no compiled backend")
    inputs = [line.split("|") for line in _lines("vector-inputs.txt.gz")]
    expected = _lines("vector-expected-dotnet.txt.gz")
    worse = []
    for f, e in zip(inputs, expected, strict=True):
        py, rs = _run(NetDecimalPy, *f), _run(NetDecimal, *f)
        if py != rs and rs != e:
            worse.append((f, e, py, rs))
    assert not worse, (len(worse), worse[:5])
