"""try_parse: decimal.TryParse in the invariant culture (NumberStyles.Number).

The vectors were recorded from the real runtime (System.Decimal, .NET 8) and checked on .NET 3.1 and 5 to 11; no .NET is needed to replay
them. Both backends (compiled and pure Python) must give the recorded answer.
"""

import gzip
from pathlib import Path

import pytest

from netdecimal import NetDecimal, NetDecimalPy

DATA = Path(__file__).parent / "data" / "parse_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]


def _answer(cls: type, text: str) -> str:
    d = cls.try_parse(text)
    return "false" if d is None else "|".join(map(str, d.get_bits()))


def _same(want: str, got: str) -> bool:
    """Equal, or the one known difference: .NET keeps the sign of a zero (``-0``), this type has none."""
    if want == got:
        return True
    w = want.split("|")
    return len(w) == 4 and w[:3] == ["0", "0", "0"] and int(w[3]) < 0 and got == f"0|0|0|{int(w[3]) & 0x7FFFFFFF}"


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [ln for ln in gzip.decompress(DATA.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) >= 10_000
    wrong = []
    for line in lines:
        hexed, *rest = line.split("|")
        text, want = bytes.fromhex(hexed).decode("utf-8"), "|".join(rest)
        got = _answer(cls, text)
        if not _same(want, got):
            wrong.append((text, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("text", "want"),
    [
        ("1.5", "1.5"),
        (" 1.5 ", "1.5"),
        ("+1.5", "1.5"),
        ("-1.5", "-1.5"),
        ("1.5-", "-1.5"),
        ("1 -", "-1"),
        ("1,000.5", "1000.5"),
        ("1,0,0", "100"),
        ("1,,0", "10"),
        (".5", "0.5"),
        ("5.", "5"),
        ("1.50", "1.50"),
        ("1\t", "1"),
        ("1\0\0", "1"),
        ("79228162514264337593543950335", "79228162514264337593543950335"),
        ("0.00000000000000000000000000005", "0.0000000000000000000000000000"),
        ("0.00000000000000000000000000015", "0.0000000000000000000000000002"),
    ],
)
def test_accepted(cls: type, text: str, want: str) -> None:
    d = cls.try_parse(text)
    assert d is not None
    assert str(d) == want


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    "text",
    [
        "", " ", ".", ",", ",1", "-", "+", "1e3", "1.5E+2", "$1", "(1.5)", "1 5", "- 1", "-1-", "+-1", "1.2.3", "1.5,5", "NaN",
        "Infinity", "٣", "１", "1_0", "\u00a01", "1\u00a0", "\0 1", "79228162514264337593543950336", "-79228162514264337593543950336",
    ],
)  # fmt: skip
def test_refused(cls: type, text: str) -> None:
    assert cls.try_parse(text) is None


@pytest.mark.parametrize("cls", CLASSES)
def test_stricter_than_the_constructor(cls: type) -> None:
    """The constructor reads an exponent; try_parse follows decimal.TryParse and does not."""
    assert str(cls("1.5e3")) == "1500"
    assert cls.try_parse("1.5e3") is None


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [None, 1, 1.5, b"1", ["1"]])
def test_not_a_string(cls: type, bad: object) -> None:
    with pytest.raises(TypeError):
        cls.try_parse(bad)


@pytest.mark.parametrize("cls", CLASSES)
def test_lone_surrogate_is_not_a_number(cls: type) -> None:
    assert cls.try_parse("1\ud800") is None


def test_backends_agree_on_odd_text() -> None:
    for text in [
        "1",
        "-0",
        "-0.00",
        " \t\n1,234.5600 ",
        "1-",
        "0,0",
        ",",
        "9" * 40,
        "0." + "0" * 40 + "1",
        "1" + "0" * 30 + ".5",
    ]:
        a, b = NetDecimal.try_parse(text), NetDecimalPy.try_parse(text)
        assert (a is None) == (b is None)
        if a is not None and b is not None:
            assert a.get_bits() == b.get_bits()
