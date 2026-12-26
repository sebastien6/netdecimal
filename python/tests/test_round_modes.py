"""Math.Round with the five modes of .NET Core 3.0 and later, against answers recorded from the real runtime (identical on 3.1 and 5 to 11)."""

import gzip

import pytest

from netdecimal import MidpointRounding, NetDecimal, NetDecimalPy
from paths import TESTDATA

CLASSES = [NetDecimal, NetDecimalPy]


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [
        ln
        for ln in gzip.decompress((TESTDATA / "round_vectors.txt.gz").read_bytes()).decode().splitlines()
        if not ln.startswith("#")
    ]
    assert len(lines) == 40_000
    wrong = []
    for line in lines:
        text, want = line.rsplit("|", 1)
        _, a, _, dp, mode = text.split("|")
        got = str(cls(a).round(int(dp), MidpointRounding(mode)))
        if got != want:
            wrong.append((text, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("value", "mode", "want"),
    [
        ("2.5", MidpointRounding.TO_EVEN, "2"),
        ("2.5", MidpointRounding.AWAY_FROM_ZERO, "3"),
        ("2.5", MidpointRounding.TO_ZERO, "2"),
        ("2.5", MidpointRounding.TO_NEGATIVE_INFINITY, "2"),
        ("2.5", MidpointRounding.TO_POSITIVE_INFINITY, "3"),
        ("-2.5", MidpointRounding.TO_ZERO, "-2"),
        ("-2.5", MidpointRounding.TO_NEGATIVE_INFINITY, "-3"),
        ("-2.5", MidpointRounding.TO_POSITIVE_INFINITY, "-2"),
        ("2.1", MidpointRounding.TO_POSITIVE_INFINITY, "3"),
        ("-0.1", MidpointRounding.TO_POSITIVE_INFINITY, "0"),
        ("0.1", MidpointRounding.TO_NEGATIVE_INFINITY, "0"),
        ("-2.50", MidpointRounding.TO_EVEN, "-2"),
    ],
)
def test_modes(cls: type, value: str, mode: MidpointRounding, want: str) -> None:
    assert str(cls(value).round(0, mode)) == want


@pytest.mark.parametrize("cls", CLASSES)
def test_no_digit_is_added_and_no_negative_zero(cls: type) -> None:
    assert str(cls("1.5").round(5, MidpointRounding.TO_POSITIVE_INFINITY)) == "1.5"
    assert str(cls("-0.4").round(0, MidpointRounding.TO_POSITIVE_INFINITY)) == "0"
