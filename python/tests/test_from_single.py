"""``NetDecimal.from_single``: the ``(decimal)float`` cast of .NET (7 significant digits up to .NET 10, exact from .NET 11), on both backends.

The 50,000 vectors of each mode were recorded from the real runtime (.NET Core 3.1, 5, 6, 7, 9 and 10 give the same answers; .NET 11 is
exact); no .NET is needed to replay them.
"""

import gzip
import struct
from pathlib import Path

import pytest

from netdecimal import NetDecimal, NetDecimalPy
from paths import TESTDATA

LEGACY = TESTDATA / "from_single_vectors.txt.gz"
EXACT = TESTDATA / "from_single_exact_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]


def _single(hexbits: str) -> float:
    return struct.unpack("<f", struct.pack("<I", int(hexbits, 16)))[0]


def _answer(cls: type, x: float, dotnet: int = 9) -> str:
    try:
        v = cls.from_single(x, dotnet=dotnet)  # type: ignore[attr-defined]
    except OverflowError:
        return "ERR:overflow"
    return f"{v}|{v.scale}"


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(("path", "dotnet"), [(LEGACY, 9), (LEGACY, 10), (LEGACY, 6), (LEGACY, 4), (EXACT, 11), (EXACT, 12)])
def test_recorded_vectors(cls: type, path: Path, dotnet: int) -> None:
    lines = [ln for ln in gzip.decompress(path.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) == 50_000
    wrong = []
    for line in lines:
        hexbits, want = line.split("|", 1)
        got = _answer(cls, _single(hexbits), dotnet)
        if got != want:
            wrong.append((hexbits, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("x", "text", "scale"),
    [
        (0.1, "0.1", 1),
        (1 / 3, "0.3333333", 7),
        (0.3, "0.3", 1),
        (-2.5, "-2.5", 1),
        (16777216, "16777220", 0),
        (123456789.0, "123456800", 0),
        (1e-10, "0.0000000001", 10),
        (100.0, "100", 0),
        (1234567.9, "1234568", 0),
        (0.0, "0", 0),
        (1e-30, "0", 0),
    ],
)
def test_seven_digits_up_to_net10(cls: type, x: float, text: str, scale: int) -> None:
    v = cls.from_single(x)
    assert (str(v), v.scale) == (text, scale)


@pytest.mark.parametrize("cls", CLASSES)
def test_net11_is_exact(cls: type) -> None:
    assert str(cls.from_single(0.1, dotnet=11)) == "0.100000001490116119384765625"
    assert str(cls.from_single(1234567.9, dotnet=11)) == "1234567.875"
    assert str(cls.from_single(16777216, dotnet=11)) == "16777216"


@pytest.mark.parametrize("cls", CLASSES)
def test_a_float_is_narrowed_to_32_bits_first(cls: type) -> None:
    """A Python float is a double: ``(float)x`` rounds it to 32 bits before the cast, so these two give the same decimal."""
    assert cls.from_single(0.1 + 1e-12, dotnet=11) == cls.from_single(0.1, dotnet=11)


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [float("nan"), float("inf"), float("-inf"), 3.5e38, 1e300, 10**400, 2.0**96])
def test_overflow(cls: type, bad: float) -> None:
    with pytest.raises(OverflowError):
        cls.from_single(bad)


@pytest.mark.parametrize("cls", CLASSES)
def test_arguments(cls: type) -> None:
    for bad in ("1", None, True):
        with pytest.raises(TypeError):
            cls.from_single(bad)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        cls.from_single(1.0, dotnet=9.5)  # type: ignore[arg-type]
    with pytest.raises(ValueError):
        cls.from_single(1.0, dotnet=0)
