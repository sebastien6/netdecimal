"""GetBits, new decimal(int[]) and new decimal(lo, mid, hi, isNegative, scale): get_bits, from_bits and from_parts.

The vectors were recorded from the real runtime (System.Decimal, .NET 8) and checked on .NET 3.1 and 5 to 11; no .NET is needed to replay
them. Both backends (compiled and pure Python) must give the recorded answer.
"""

import gzip
import random
from pathlib import Path

import pytest

from netdecimal import MAX_VALUE, MIN_VALUE, NetDecimal, NetDecimalPy

DATA = Path(__file__).parent / "data" / "bits_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]
ARGS = {"bits": 1, "frombits": 4, "fromparts": 5}


def _answer(cls: type, op: str, args: list[str]) -> str:
    try:
        if op == "bits":
            r = cls(args[0]).get_bits()
        elif op == "frombits":
            r = cls.from_bits([int(a) for a in args]).get_bits()
        else:
            lo, mid, hi, neg, scale = args
            r = cls.from_parts(int(lo), int(mid), int(hi), neg == "1", int(scale)).get_bits()
    except ValueError:
        return "ERR:arg" if op == "frombits" else "ERR:range"
    return "|".join(map(str, r))


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [ln for ln in gzip.decompress(DATA.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) > 20_000
    wrong = []
    for line in lines:
        op, *rest = line.split("|")
        n = ARGS[op]
        args, want = rest[:n], "|".join(rest[n:])  # the answer of a bits operation is four integers joined by |
        got = _answer(cls, op, args)
        if got != want:
            wrong.append((op, args, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
def test_get_bits_known_values(cls: type) -> None:
    assert cls("1.50").get_bits() == (150, 0, 0, 2 << 16)
    assert cls("-1.50").get_bits() == (150, 0, 0, -2147352576)
    assert cls("0.00").get_bits() == (0, 0, 0, 2 << 16)
    assert MAX_VALUE.get_bits() == (-1, -1, -1, 0)
    assert MIN_VALUE.get_bits() == (-1, -1, -1, -(2**31))
    assert cls("0.0000000000000000000000000001").get_bits() == (1, 0, 0, 28 << 16)
    assert cls(2**64).get_bits() == (0, 0, 1, 0)


@pytest.mark.parametrize("cls", CLASSES)
def test_from_bits_keeps_the_scale_and_round_trips(cls: type) -> None:
    assert str(cls.from_bits((150, 0, 0, 2 << 16))) == "1.50"
    assert str(cls.from_bits([150, 0, 0, -2147352576])) == "-1.50"
    assert str(cls.from_bits((5, 0, 0, 28 << 16))) == "0.0000000000000000000000000005"
    for text in ("0", "1.0", "-3.140", "79228162514264337593543950335", "-0.5000000000000000000000000000"):
        d = cls(text)
        assert str(cls.from_bits(d.get_bits())) == str(d)


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    "flags",
    [1, 0xFFFF, 1 << 24, 1 << 30, 29 << 16, 255 << 16, 0x7FFFFFFF, (1 << 24) | (2 << 16)],
)
def test_from_bits_rejects_invalid_flags(cls: type, flags: int) -> None:
    with pytest.raises(ValueError, match="Value was invalid"):
        cls.from_bits((5, 0, 0, flags))


@pytest.mark.parametrize("cls", CLASSES)
def test_from_bits_argument_errors(cls: type) -> None:
    with pytest.raises(ValueError, match="four integers"):
        cls.from_bits((1, 2, 3))
    with pytest.raises(ValueError, match="four integers"):
        cls.from_bits([1, 2, 3, 4, 5])
    for bad in ("1234", 5, None, b"abcd", {1, 2, 3, 4}, range(4)):
        with pytest.raises(TypeError):
            cls.from_bits(bad)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        cls.from_bits((1.0, 0, 0, 0))  # type: ignore[arg-type]
    with pytest.raises(OverflowError):
        cls.from_bits((2**31, 0, 0, 0))
    with pytest.raises(OverflowError):
        cls.from_bits((0, -(2**31) - 1, 0, 0))


@pytest.mark.parametrize("cls", CLASSES)
def test_from_parts(cls: type) -> None:
    assert str(cls.from_parts(150, 0, 0, False, 2)) == "1.50"
    assert str(cls.from_parts(150, 0, 0, True, 2)) == "-1.50"
    assert str(cls.from_parts(-1, -1, -1, False, 0)) == str(MAX_VALUE)
    assert str(cls.from_parts(-1, -1, -1, True, 0)) == str(MIN_VALUE)
    assert str(cls.from_parts(1, 0, 0, False, 28)) == "0.0000000000000000000000000001"
    assert str(cls.from_parts(0, 0, 0, True, 2)) == "0.00"  # a zero has no sign here (known difference)
    for scale in (29, 30, 255, -1):
        with pytest.raises(ValueError, match="Scale must be between 0 and 28"):
            cls.from_parts(1, 0, 0, False, scale)
    with pytest.raises(TypeError):
        cls.from_parts(1, 0, 0, 1, 0)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        cls.from_parts(1.5, 0, 0, False, 0)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        cls.from_parts(1, 0, 0, False, 1.0)  # type: ignore[arg-type]
    with pytest.raises(OverflowError):
        cls.from_parts(2**31, 0, 0, False, 0)


def test_both_backends_agree_on_random_words() -> None:
    r = random.Random(9)  # nosec B311 - seeded test data, not security
    for _ in range(3000):
        words = [r.choice([0, 1, -1, 2**31 - 1, -(2**31), r.randint(-(2**31), 2**31 - 1)]) for _ in range(3)]
        flags = (r.randint(0, 40) << 16) | (r.choice([0, 1 << 31, 1 << 24, 1 << 30, 1]) if r.random() < 0.5 else 0)
        flags = flags - (1 << 32) if flags >= 1 << 31 else flags
        results = []
        for cls in CLASSES:
            try:
                results.append(cls.from_bits([*words, flags]).get_bits())
            except ValueError as e:
                results.append(str(e))
        assert results[0] == results[1], (words, flags)
