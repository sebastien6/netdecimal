"""Sign, predicates, min and max: Math.Sign, Math.Min/Max/Clamp, decimal.IsInteger, IsNegative, IsPositive, IsEvenInteger, IsOddInteger,
IsCanonical, MinMagnitude, MaxMagnitude, CopySign, and the constants ZERO, ONE, MINUS_ONE.

The vectors were recorded from the real runtime (System.Decimal, .NET 8) and checked on .NET 3.1 and 5 to 11; no .NET is needed to replay
them. Both backends (compiled and pure Python) must give the recorded answer.
"""

import gzip
import random
from decimal import Decimal
from pathlib import Path

import pytest

from netdecimal import MAX_VALUE, MIN_VALUE, MINUS_ONE, ONE, ZERO, NetDecimal, NetDecimalPy

DATA = Path(__file__).parent / "data" / "member_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]
UNARY = {
    "Sign": "sign", "IsInteger": "is_integer", "IsNegative": "is_negative", "IsPositive": "is_positive",
    "IsEvenInteger": "is_even_integer", "IsOddInteger": "is_odd_integer", "IsCanonical": "is_canonical",
}  # fmt: skip
STATIC = {"Min": "min", "Max": "max", "MinMagnitude": "min_magnitude", "MaxMagnitude": "max_magnitude"}


def _answer(cls: type, name: str, args: list[str]) -> str:
    try:
        if name in UNARY:
            r = getattr(cls(args[0]), UNARY[name])()
        elif name in STATIC:
            r = getattr(cls, STATIC[name])(*args)
        elif name == "CopySign":
            r = cls(args[0]).copy_sign(args[1])
        elif name == "Clamp":
            r = cls(args[0]).clamp(args[1], args[2])
        else:
            raise AssertionError(name)
    except ValueError:
        return "ERR:arg"
    return ("true" if r else "false") if isinstance(r, bool) else str(r)


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [ln for ln in gzip.decompress(DATA.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) > 60_000
    wrong = []
    for line in lines:
        name, *args, want = line.split("|")
        got = _answer(cls, name, args)
        if got != want:
            wrong.append((name, args, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
def test_constants_and_sign(cls: type) -> None:
    assert (cls("5").sign(), cls("-0.5").sign(), cls("0.00").sign()) == (1, -1, 0)
    assert (ZERO, ONE, MINUS_ONE) == (0, 1, -1)
    assert [str(x) for x in (ZERO, ONE, MINUS_ONE)] == ["0", "1", "-1"]
    assert MAX_VALUE.sign() == 1
    assert MIN_VALUE.sign() == -1


@pytest.mark.parametrize("cls", CLASSES)
def test_ties_keep_the_scale_of_the_operand_net_picks(cls: type) -> None:
    # Math.Min returns the second operand on a tie, Math.Max the first: the scale shows which one was picked
    assert str(cls.min("1.0", "1.00")) == "1.00"
    assert str(cls.min("1.00", "1.0")) == "1.0"
    assert str(cls.max("1.0", "1.00")) == "1.0"
    assert str(cls.max("1.00", "1.0")) == "1.00"
    assert str(cls.max_magnitude("1.0", "-1.00")) == "1.0"
    assert str(cls.max_magnitude("-1.0", "1.00")) == "1.00"
    assert str(cls.min_magnitude("1.0", "-1.00")) == "-1.00"
    assert str(cls.min_magnitude("-1.0", "1.00")) == "-1.0"


@pytest.mark.parametrize("cls", CLASSES)
def test_clamp(cls: type) -> None:
    assert str(cls("5.00").clamp("3.0", "3.00")) == "3.00"  # above: the upper bound, with its own scale
    assert str(cls("-5").clamp(-1, 1)) == "-1"
    assert str(cls("0.50").clamp(0, 1)) == "0.50"  # inside: the value itself
    assert str(cls("1.0").clamp("1.00", "1.000")) == "1.0"  # on a bound: the value itself
    with pytest.raises(ValueError, match="lower bound"):
        cls(1).clamp(3, 1)


@pytest.mark.parametrize("cls", CLASSES)
def test_predicates(cls: type) -> None:
    assert [cls(t).is_integer() for t in ("1", "1.00", "0.0000", "1.5", "-2")] == [True, True, True, False, True]
    assert [cls(t).is_even_integer() for t in ("0", "2.0", "-4", "3", "1.5")] == [True, True, True, False, False]
    assert [cls(t).is_odd_integer() for t in ("1", "-3.00", "2", "0", "1.5")] == [True, True, False, False, False]
    assert cls("79228162514264337593543950335").is_odd_integer()
    assert cls("79228162514264337593543950334").is_even_integer()
    # a zero is not negative; it is positive (decimal.IsPositive(0m) is true in .NET)
    assert (cls(0).is_negative(), cls(0).is_positive(), cls(-1).is_negative(), cls(-1).is_positive()) == (
        False,
        True,
        True,
        False,
    )
    # canonical: no trailing zero after the decimal point
    assert [cls(t).is_canonical() for t in ("1", "10", "1.5", "1.0", "1.10", "0", "0.00", "100.00")] == [
        True,
        True,
        True,
        False,
        False,
        True,
        False,
        False,
    ]


@pytest.mark.parametrize("cls", CLASSES)
def test_copy_sign(cls: type) -> None:
    assert str(cls("5.0").copy_sign(-1)) == "-5.0"
    assert str(cls("-5").copy_sign(1)) == "5"
    assert str(cls("-5").copy_sign("-0.1")) == "-5"
    assert str(cls(0).copy_sign(-1)) == "0"  # no negative zero


@pytest.mark.parametrize("cls", CLASSES)
def test_operands_follow_the_other_methods(cls: type) -> None:
    assert str(cls.min(1, Decimal("2.5"))) == "1"
    assert str(cls.max("3", 2)) == "3"
    for bad in (1.5, True, None):
        with pytest.raises(TypeError):
            cls.min(1, bad)  # type: ignore[arg-type]


def test_both_backends_agree_on_random_values() -> None:
    r = random.Random(5)  # nosec B311 - seeded test data, not security
    for _ in range(3000):
        a, b, c = (
            f"{r.choice(['', '-'])}{r.randint(0, 10 ** r.randint(1, 28))}.{r.randint(0, 10 ** r.randint(0, 6))}" for _ in range(3)
        )
        for name in UNARY:
            assert _answer(NetDecimal, name, [a]) == _answer(NetDecimalPy, name, [a])
        for name in (*STATIC, "CopySign"):
            assert _answer(NetDecimal, name, [a, b]) == _answer(NetDecimalPy, name, [a, b])
        assert _answer(NetDecimal, "Clamp", [a, b, c]) == _answer(NetDecimalPy, "Clamp", [a, b, c])


def test_pure_python_negation_and_abs_do_not_round_29_digit_values() -> None:
    # the context precision of the decimal module is 28 digits: -x and abs(x) must not go through it
    big = NetDecimalPy("79228162514264337593543950335")
    assert str(-big) == "-79228162514264337593543950335"
    assert str(abs(-big)) == "79228162514264337593543950335"
    assert str(-NetDecimalPy("-79228162514264337593543950335")) == "79228162514264337593543950335"
