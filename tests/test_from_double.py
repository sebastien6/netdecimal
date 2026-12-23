"""``NetDecimal.from_double``: the ``(decimal)double`` cast of .NET up to .NET 10 (15 significant digits), on both backends.

The 200,000 vectors were recorded from the real runtime (.NET 6, 8 and 9 give the same answers); no .NET is needed to replay them.
"""

import gzip
import math
import random
import struct
from decimal import Decimal
from pathlib import Path

import pytest

from netdecimal import BACKEND, NetDecimal, NetDecimalPy

DATA = Path(__file__).parent / "data" / "from_double_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]


def _double(hexbits: str) -> float:
    return struct.unpack("<d", struct.pack("<Q", int(hexbits, 16)))[0]


def _answer(cls: type, x: float, dotnet: int = 9) -> str:
    try:
        v = cls.from_double(x, dotnet=dotnet)  # type: ignore[attr-defined]
    except OverflowError:
        return "ERR:overflow"
    return f"{v}|{v.scale}"


EXACT = Path(__file__).parent / "data" / "from_double_exact_vectors.txt.gz"


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(("path", "dotnet"), [(DATA, 9), (DATA, 10), (DATA, 6), (DATA, 4), (EXACT, 11), (EXACT, 12)])
def test_recorded_vectors(cls: type, path: Path, dotnet: int) -> None:
    lines = [ln for ln in gzip.decompress(path.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) == 200_000
    wrong = []
    for line in lines:
        hexbits, want = line.split("|", 1)
        got = _answer(cls, _double(hexbits), dotnet)
        if got != want:
            wrong.append((hexbits, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("x", "text", "scale"),
    [
        (0.1, "0.1", 1),
        (1 / 3, "0.333333333333333", 15),
        (0.1 + 0.2, "0.3", 1),
        (123456789.123456789, "123456789.123457", 6),
        (1234567890123456789.0, "1234567890123460000", 0),
        (1e28, "10000000000000000000000000000", 0),
        (1e-28, "0.0000000000000000000000000001", 28),
        (1.5e-28, "0.0000000000000000000000000002", 28),
        (5e-29, "0", 0),
        (-0.0, "0", 0),
        (-1234.5, "-1234.5", 1),
        (4.35, "4.35", 2),
        (100.0, "100", 0),
    ],
)
def test_known_values(cls: type, x: float, text: str, scale: int) -> None:
    v = cls.from_double(x)  # type: ignore[attr-defined]
    assert str(v) == text
    assert v.scale == scale


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [math.nan, math.inf, -math.inf, 2.0**96, -(2.0**96), 1e29, 10**40])
def test_overflow(cls: type, bad: float) -> None:
    with pytest.raises(OverflowError):
        cls.from_double(bad)  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [True, "1.5", Decimal("1.5"), None, b"1", [1.0]])
def test_type_errors(cls: type, bad: object) -> None:
    with pytest.raises(TypeError):
        cls.from_double(bad)  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
def test_a_netdecimal_is_refused(cls: type) -> None:
    with pytest.raises(TypeError):
        cls.from_double(cls("1.5"))  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
def test_an_int_goes_through_a_double(cls: type) -> None:
    assert str(cls.from_double(5)) == "5"  # type: ignore[attr-defined]
    # (decimal)(double)12345678901234567890 keeps 15 digits
    assert str(cls.from_double(12345678901234567890)) == "12345678901234600000"  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
def test_floats_are_still_refused_everywhere_else(cls: type) -> None:
    with pytest.raises(TypeError):
        cls(0.1)
    with pytest.raises(TypeError):
        cls("1") + 0.1  # type: ignore[operator]


@pytest.mark.seed(2026)
def test_both_backends_agree_on_random_doubles(rng: random.Random) -> None:
    for _ in range(100_000):
        x = (
            struct.unpack("<d", struct.pack("<Q", rng.getrandbits(64)))[0]
            if rng.random() < 0.2
            else rng.uniform(-1, 1) * 10 ** rng.randint(-30, 28)
        )
        assert _answer(NetDecimal, x) == _answer(NetDecimalPy, x), x


def test_backend_is_reported() -> None:
    assert BACKEND in {"rust", "python"}


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("x", "legacy", "exact"),
    [
        (0.1, "0.1", "0.1000000000000000055511151231"),
        (1 / 3, "0.333333333333333", "0.3333333333333333148296162562"),
        (4.35, "4.35", "4.3499999999999996447286321199"),
        (0.5, "0.5", "0.5"),
        (1e22, "10000000000000000000000", "10000000000000000000000"),
        (5e-324, "0", "0"),
    ],
)
def test_the_version_chooses_the_cast(cls: type, x: float, legacy: str, exact: str) -> None:
    for v in (1, 4, 6, 8, 9, 10):
        assert str(cls.from_double(x, dotnet=v)) == legacy  # type: ignore[attr-defined]
    for v in (11, 12, 99):
        assert str(cls.from_double(x, dotnet=v)) == exact  # type: ignore[attr-defined]
    assert str(cls.from_double(x)) == legacy  # type: ignore[attr-defined]  # default: .NET 9 and earlier


@pytest.mark.parametrize("cls", CLASSES)
def test_dotnet_10_is_still_the_15_digit_cast(cls: type) -> None:
    # Measured on real .NET 3.1, 5, 6, 7, 8, 9 and 10.0.16: 0 differences; the exact cast first appears in .NET 11.0.1.
    assert str(cls.from_double(0.1, dotnet=10)) == "0.1"  # type: ignore[attr-defined]
    assert str(cls.from_double(1 / 3, dotnet=10)) == "0.333333333333333"  # type: ignore[attr-defined]
    assert str(cls.from_double(0.1, dotnet=11)) == "0.1000000000000000055511151231"  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [9.0, "9", None])
def test_dotnet_must_be_an_int(cls: type, bad: object) -> None:
    with pytest.raises(TypeError):
        cls.from_double(1.5, dotnet=bad)  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [0, -1])
def test_dotnet_must_be_positive(cls: type, bad: int) -> None:
    with pytest.raises(ValueError):
        cls.from_double(1.5, dotnet=bad)  # type: ignore[attr-defined]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [math.nan, math.inf, 1e29, -1e29])
def test_exact_overflow(cls: type, bad: float) -> None:
    with pytest.raises(OverflowError):
        cls.from_double(bad, dotnet=11)  # type: ignore[attr-defined]


@pytest.mark.seed(10)
def test_both_backends_agree_on_the_exact_cast(rng: random.Random) -> None:
    for _ in range(50_000):
        x = (
            struct.unpack("<d", struct.pack("<Q", rng.getrandbits(64)))[0]
            if rng.random() < 0.3
            else rng.uniform(-1, 1) * 10 ** rng.randint(-35, 28)
        )
        assert _answer(NetDecimal, x, 10) == _answer(NetDecimalPy, x, 10), x
