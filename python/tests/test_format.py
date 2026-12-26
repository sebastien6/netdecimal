"""``to_string(format, culture)``: decimal.ToString(format, provider) of .NET, against answers recorded from the real runtimes.

Recorded with ICU 74 / CLDR 44 on .NET 5, 6 and 8 (.NET 7 to 11 answer alike; checked on 3.1 for the invariant culture). No .NET is needed to replay
them. Both backends must agree with them.
"""

import gzip

import pytest

from netdecimal import NetDecimal, NetDecimalPy
from paths import TESTDATA

CLASSES = [NetDecimal, NetDecimalPy]


def _answer(cls: type, text: str, fmt: str, culture: str, dotnet: int) -> str:
    try:
        return cls(text).to_string(fmt, culture, dotnet=dotnet).encode("utf-8").hex()
    except ValueError as e:
        return "ERR:Range" if "1,000,000" in str(e) else "ERR:Format"


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [
        ln
        for ln in gzip.decompress((TESTDATA / "format_vectors.txt.gz").read_bytes()).decode().splitlines()
        if not ln.startswith("#")
    ]
    assert len(lines) == 30_000
    wrong = []
    for line in lines:
        text, hexed, culture, new, six, five = line.split("|")
        fmt = bytes.fromhex(hexed).decode("utf-8")
        for dotnet, want in ((9, new), (11, new), (6, six), (5, five), (3, five)):
            if culture and dotnet == 3:
                continue  # .NET Core 3.1 cannot load the ICU data here: only the invariant culture was checked on it
            got = _answer(cls, text, fmt, culture, dotnet)
            if got != want:
                wrong.append((text, fmt, culture, dotnet, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("value", "fmt", "culture", "want"),
    [
        ("1234.5678", "N2", "en-US", "1,234.57"),
        ("1234.5678", "N2", "de-DE", "1.234,57"),
        ("1234.5678", "N2", "fr-FR", "1\u202f234,57"),
        ("1234.5", "C", "en-US", "$1,234.50"),
        ("1234.5", "C", "de-DE", "1.234,50 \u20ac"),
        ("-1234.5", "C", "en-US", "-$1,234.50"),
        ("-1234.5", "C", "de-DE", "-1.234,50 \u20ac"),
        ("1234.5", "C", "ja-JP", "\uffe51,235"),
        ("1234.5", "C", "pt-BR", "R$ 1.234,50"),
        ("0.256", "P1", "", "25.6 %"),
        ("0.256", "P1", "en-US", "25.6%"),
        ("1234.5678", "F1", "", "1234.6"),
        ("1234.5678", "E3", "", "1.235E+003"),
        ("1234.5678", "e2", "", "1.23e+003"),
        ("1.50", "G", "", "1.50"),
        ("1.50", "R", "", "1.50"),
        ("1.50", "", "", "1.50"),
        ("1234.5678", "#,##0.00", "", "1,234.57"),
        ("0.5", "0.0%", "", "50.0%"),
        ("1234.5678", "0.###E+00", "", "1.235E+03"),
        ("-5", "0;(0)", "", "(5)"),
        ("0", "0;(0);zero", "", "zero"),
        ("1234", "'#'0", "", "#1234"),
        ("2.5", "0", "", "3"),
        ("-2.5", "0", "", "-3"),
        ("0.0000001", "F2", "", "0.00"),
        ("-0.001", "F2", "", "0.00"),
    ],
)
def test_examples(cls: type, value: str, fmt: str, culture: str, want: str) -> None:
    assert cls(value).to_string(fmt, culture) == want


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("fmt", ["D", "X", "B2", "d5", "Z", "x8"])
def test_formats_a_decimal_refuses(cls: type, fmt: str) -> None:
    with pytest.raises(ValueError, match="bad format"):
        cls("1").to_string(fmt)


@pytest.mark.parametrize("cls", CLASSES)
def test_old_runtimes(cls: type) -> None:
    assert cls("1.5").to_string("R") == "1.5"
    with pytest.raises(ValueError, match="bad format"):
        cls("1.5").to_string("R", dotnet=6)
    assert (
        cls("1.5").to_string("F100", dotnet=5) == "F102"
    )  # a custom format before .NET 6: the literals F and 1, then two digit places
    assert cls("1.5").to_string("F3", dotnet=5) == "1.500"


@pytest.mark.parametrize("cls", CLASSES)
def test_precision_limit_and_culture(cls: type) -> None:
    with pytest.raises(ValueError, match="1,000,000"):
        cls("1").to_string("F2000000")
    assert len(cls("1").to_string("F1000000")) == 1_000_002
    with pytest.raises(ValueError, match="unknown culture"):
        cls("1").to_string("N2", "xx-YY")
    with pytest.raises(TypeError):
        cls("1").to_string(5)  # type: ignore[arg-type]
