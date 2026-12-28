"""Which .NET version has which member of System.Decimal (recorded by the reflection tool of netdecimal-bench, no .NET needed here)."""

import pytest

from paths import TESTDATA

VERSIONS = ["3.1.32", "5.0.17", "6.0.36", "7.0.20", "8.0.34", "9.0.23", "10.0.16", "11.0.1"]
LINES = [
    line.split("\t")
    for line in (TESTDATA / "decimal_members_by_version.tsv").read_text().splitlines()
    if not line.startswith("#")
]
ROWS = {member: (start, end) for _, member, start, end in LINES}
INTERFACES = {member for kind, member, _, _ in LINES if kind == "Interface"}


def first(member: str) -> str:
    return ROWS[member][0]


def major(version: str) -> int:
    return int(version.split(".")[0])


def test_recorded_on_every_supported_runtime() -> None:
    header = (TESTDATA / "decimal_members_by_version.tsv").read_text().splitlines()[0]
    for version in VERSIONS:
        assert version in header


@pytest.mark.parametrize(
    ("member", "since"),
    [
        # On every .NET Core from 3.1: what the arithmetic and rounding of this library rely on.
        ("Decimal.Round(Decimal,Int32,MidpointRounding):Decimal", 3),
        ("Decimal.Parse(String,NumberStyles,IFormatProvider):Decimal", 3),
        ("Decimal.GetBits(Decimal):Int32[]", 3),
        ("Decimal.ToDouble(Decimal):Double", 3),
        ("Decimal.ToSingle(Decimal):Single", 3),
        ("Math.Min(Decimal,Decimal):Decimal", 3),
        ("Math.Max(Decimal,Decimal):Decimal", 3),
        ("Math.Clamp(Decimal,Decimal,Decimal):Decimal", 3),
        ("Math.Sign(Decimal):Int32", 3),
        # The span forms of GetBits and of the constructor: .NET 5.
        ("Decimal.GetBits(Decimal,Span<Int32>):Int32", 5),
        ("Decimal.TryGetBits(Decimal,Span<Int32>,Int32&):Boolean", 5),
        # Generic math: .NET 7. `Math.Min` and the others above exist since 3.1, `Decimal.Min` and the rest since 7.
        ("Decimal.Min(Decimal,Decimal):Decimal", 7),
        ("Decimal.Max(Decimal,Decimal):Decimal", 7),
        ("Decimal.Clamp(Decimal,Decimal,Decimal):Decimal", 7),
        ("Decimal.Sign(Decimal):Int32", 7),
        ("Decimal.CopySign(Decimal,Decimal):Decimal", 7),
        ("Decimal.MaxMagnitude(Decimal,Decimal):Decimal", 7),
        ("Decimal.MinMagnitude(Decimal,Decimal):Decimal", 7),
        ("Decimal.IsInteger(Decimal):Boolean", 7),
        ("Decimal.IsNegative(Decimal):Boolean", 7),
        ("Decimal.IsPositive(Decimal):Boolean", 7),
        ("Decimal.IsEvenInteger(Decimal):Boolean", 7),
        ("Decimal.IsOddInteger(Decimal):Boolean", 7),
        ("Decimal.IsCanonical(Decimal):Boolean", 7),
        ("Decimal.CreateChecked(TOther):Decimal", 7),
        # Text as UTF-8 bytes: .NET 8. Partial parsing: .NET 11.
        ("Decimal.TryParse(ReadOnlySpan<Byte>,Decimal&):Boolean", 8),
        ("Decimal.Parse(ReadOnlySpan<Byte>,NumberStyles,IFormatProvider):Decimal", 8),
        ("Decimal.TryParsePartial(String,NumberStyles,IFormatProvider,Decimal&,Int32&):Boolean", 11),
    ],
)
def test_first_version_of_a_member(member: str, since: int) -> None:
    assert major(first(member)) == since, (member, first(member))


def test_nothing_is_removed_from_net_7_on() -> None:
    last = VERSIONS[-1]
    gone = [m for m, (start, end) in ROWS.items() if major(start) >= 7 and end != last]
    assert gone == []
    # The only members that disappear are the preview interfaces of .NET 6.
    removed = [m for m, (_, end) in ROWS.items() if end != last]
    assert all(m in INTERFACES for m in removed), removed


def test_members_of_3_1_are_still_there_in_11() -> None:
    old = [m for m, (start, _) in ROWS.items() if major(start) == 3]
    assert len(old) == 150
    assert all(ROWS[m][1] == VERSIONS[-1] for m in old)
