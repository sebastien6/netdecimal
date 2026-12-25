"""parse / try_parse with NumberStyles and a culture: decimal.Parse(text, styles, culture) of .NET.

The vectors were recorded from the real runtimes (.NET 5 to 10 for every culture, .NET 8 for the 3.1 to 10 answers, .NET 11 for the second answer; .NET Core 3.1
only runs with the invariant culture here) with the machine's ICU 74 / CLDR 44 data. No .NET is needed to replay them. Both backends must agree.
"""

import gzip

import pytest

from netdecimal import NetDecimal, NetDecimalPy, NumberStyles
from paths import TESTDATA

DATA = TESTDATA / "parse_styles_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]


def _answer(cls: type, text: str, styles: int, culture: str, dotnet: int) -> str:
    try:
        d = cls.parse(text, styles, culture, dotnet=dotnet)
    except OverflowError:
        return "ERR:Overflow"
    except ValueError as e:
        return "ERR:Argument" if "styles" in str(e) else "ERR:Format"
    return ",".join(map(str, d.get_bits()))


def _same(want: str, got: str) -> bool:
    """Equal, or the one known difference: .NET keeps the sign of a zero (``-0``), this type has none."""
    if want == got:
        return True
    w = want.split(",")
    return len(w) == 4 and w[:3] == ["0", "0", "0"] and int(w[3]) < 0 and got == f"0,0,0,{int(w[3]) & 0x7FFFFFFF}"


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [ln for ln in gzip.decompress(DATA.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) >= 30_000
    wrong = []
    for line in lines:
        hexed, styles, culture, want, want11 = line.split("|")
        text = bytes.fromhex(hexed).decode("utf-8")
        for dotnet, expected in ((9, want), (11, want11)):
            got = _answer(cls, text, int(styles), culture, dotnet)
            if not _same(expected, got):
                wrong.append((text, styles, culture, dotnet, expected, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("text", "styles", "culture", "want"),
    [
        ("(1.5)", NumberStyles.ALLOW_PARENTHESES | NumberStyles.ALLOW_DECIMAL_POINT, "", "-1.5"),
        ("1e3", NumberStyles.FLOAT, "", "1000"),
        ("1.5E-2", NumberStyles.FLOAT, "", "0.015"),
        ("$1,234.50", NumberStyles.CURRENCY, "en-US", "1234.50"),
        ("£1,234.50", NumberStyles.CURRENCY, "en-GB", "1234.50"),
        ("1.234,5", NumberStyles.NUMBER, "de-DE", "1234.5"),
        ("1.234,5 €", NumberStyles.CURRENCY, "de-DE", "1234.5"),
        ("1\u202f234,5", NumberStyles.NUMBER, "fr-FR", "1234.5"),
        ("R$ 1.234,50", NumberStyles.CURRENCY, "pt-BR", "1234.50"),
        ("\uffe51,234", NumberStyles.CURRENCY, "ja-JP", "1234"),
        ("\u00a41", NumberStyles.CURRENCY, "", "1"),
        ("  12  ", NumberStyles.INTEGER, "", "12"),
        ("12", NumberStyles.NONE, "", "12"),
        ("-12", NumberStyles.INTEGER, "", "-12"),
        ("1,000", NumberStyles.NUMBER, "en-us", "1000"),
    ],
)
def test_accepted(cls: type, text: str, styles: int, culture: str, want: str) -> None:
    assert str(cls.parse(text, styles, culture)) == want
    d = cls.try_parse(text, styles, culture)
    assert d is not None
    assert str(d) == want


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("text", "styles", "culture"),
    [
        (" 1", NumberStyles.NONE, ""),
        ("-1", NumberStyles.NONE, ""),
        ("1.5", NumberStyles.INTEGER, ""),
        ("1,000", NumberStyles.INTEGER, ""),
        ("1e3", NumberStyles.NUMBER, ""),
        ("$1", NumberStyles.NUMBER, "en-US"),
        ("1.2.3", NumberStyles.NUMBER, "en-US"),
        ("1,2,3", NumberStyles.NUMBER, "de-DE"),
        ("(1.5", NumberStyles.ANY, ""),
        ("", NumberStyles.ANY, ""),
    ],
)
def test_refused(cls: type, text: str, styles: int, culture: str) -> None:
    assert cls.try_parse(text, styles, culture) is None
    with pytest.raises(ValueError, match="not a valid decimal"):
        cls.parse(text, styles, culture)


@pytest.mark.parametrize("cls", CLASSES)
def test_default_is_the_number_style_of_the_invariant_culture(cls: type) -> None:
    assert str(cls.parse(" 1,000.5- ")) == "-1000.5"
    assert cls.try_parse("1e3") is None


@pytest.mark.parametrize("cls", CLASSES)
def test_overflow(cls: type) -> None:
    with pytest.raises(OverflowError):
        cls.parse("79228162514264337593543950336")
    assert cls.try_parse("79228162514264337593543950336") is None
    with pytest.raises(OverflowError):
        cls.parse("1e29", NumberStyles.FLOAT)


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("styles", [0x200, 0x203, 0x400, -1, 0x1FF + 0x200])
def test_styles_a_decimal_refuses(cls: type, styles: int) -> None:
    for call in (cls.parse, cls.try_parse):
        with pytest.raises(ValueError, match="styles"):
            call("1", styles)


@pytest.mark.parametrize("cls", CLASSES)
def test_unknown_culture(cls: type) -> None:
    for call in (cls.parse, cls.try_parse):
        with pytest.raises(ValueError, match="unknown culture"):
            call("1", NumberStyles.NUMBER, "xx-YY")


@pytest.mark.parametrize("cls", CLASSES)
def test_dotnet_11_treats_the_spaces_alike(cls: type) -> None:
    """Before .NET 11 only a plain space matches a no-break space of the culture; from 11 they are interchangeable."""
    text = "1\u00a0234,5"
    assert cls.try_parse("1 234,5", NumberStyles.NUMBER, "fr-FR", dotnet=9) is not None
    assert cls.try_parse(text, NumberStyles.NUMBER, "fr-FR", dotnet=9) is None
    assert str(cls.try_parse(text, NumberStyles.NUMBER, "fr-FR", dotnet=11)) == "1234.5"


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize("bad", [None, 1, b"1"])
def test_not_a_string(cls: type, bad: object) -> None:
    with pytest.raises(TypeError):
        cls.parse(bad)
    with pytest.raises(TypeError):
        cls.try_parse(bad)


def test_flags() -> None:
    assert NumberStyles.NUMBER == 0x6F
    assert NumberStyles.CURRENCY == 0x17F
    assert NumberStyles.FLOAT == 0xA7
    assert NumberStyles.INTEGER == 0x7
    assert NumberStyles.ANY == 0x1FF
    assert NumberStyles.ALLOW_HEX_SPECIFIER == 0x200
