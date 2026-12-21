"""Conversions out of a decimal: the eight integer casts (truncate, OverflowError), to_double, to_single, int().

The vectors were recorded from the real runtime (System.Decimal, .NET 9 and .NET 11); no .NET is needed to replay them.
Both backends (compiled and pure Python) must give the recorded answer.
"""

import gzip
import math
import random
import struct
from pathlib import Path

import pytest

from netdecimal import MAX_VALUE, MIN_VALUE, NetDecimal, NetDecimalPy

DATA = Path(__file__).parent / "data" / "convert_vectors.txt.gz"
CLASSES = [NetDecimal, NetDecimalPy]
INTEGERS = {
    "byte": "to_byte", "sbyte": "to_sbyte", "i16": "to_int16", "u16": "to_uint16",
    "i32": "to_int32", "u32": "to_uint32", "i64": "to_int64", "u64": "to_uint64",
}  # fmt: skip


def _answer(cls: type, kind: str, text: str) -> str:
    dotnet = 11 if kind.endswith("_11") else 9
    kind = kind.removesuffix("_11")
    d = cls(text)
    try:
        if kind in INTEGERS:
            return str(getattr(d, INTEGERS[kind])())
        if kind == "cvt32":
            return str(d.round(0).to_int32())  # Convert.ToInt32: round to even, then convert
        if kind == "f64":
            return f"{struct.unpack('<Q', struct.pack('<d', d.to_double(dotnet=dotnet)))[0]:016x}"
        if kind == "f32":
            return f"{struct.unpack('<I', struct.pack('<f', d.to_single(dotnet=dotnet)))[0]:08x}"
    except OverflowError:
        return "ERR:overflow"
    raise AssertionError(kind)


@pytest.mark.parametrize("cls", CLASSES)
def test_recorded_vectors(cls: type) -> None:
    lines = [ln for ln in gzip.decompress(DATA.read_bytes()).decode().splitlines() if not ln.startswith("#")]
    assert len(lines) > 100_000
    wrong = []
    for line in lines:
        kind, text, want = line.split("|")
        got = _answer(cls, kind, text)
        if got != want:
            wrong.append((kind, text, want, got))
    assert not wrong, wrong[:5]


@pytest.mark.parametrize("cls", CLASSES)
@pytest.mark.parametrize(
    ("method", "bits", "signed"),
    [
        ("to_byte", 8, False), ("to_sbyte", 8, True), ("to_int16", 16, True), ("to_uint16", 16, False),
        ("to_int32", 32, True), ("to_uint32", 32, False), ("to_int64", 64, True), ("to_uint64", 64, False),
    ],
)  # fmt: skip
def test_limits_truncate_and_overflow(cls: type, method: str, bits: int, signed: bool) -> None:
    low, high = (-(2 ** (bits - 1)), 2 ** (bits - 1) - 1) if signed else (0, 2**bits - 1)

    def call(text: str | int) -> int:
        return getattr(cls(text), method)()

    assert call(low) == low and call(high) == high
    assert call(f"{high}.9") == high  # truncated, not rounded
    assert call(f"{low}.9") == low  # towards zero for a negative value too
    for beyond in (high + 1, low - 1):
        with pytest.raises(OverflowError):
            call(beyond)
    with pytest.raises(OverflowError):
        getattr(cls(str(MAX_VALUE)), method)()
    assert call("0.9") == 0 and call("-0.9") == 0  # an unsigned type accepts -0.9: it truncates to 0


@pytest.mark.parametrize("cls", CLASSES)
def test_int_and_float(cls: type) -> None:
    assert int(cls("2.9")) == 2 and int(cls("-2.9")) == -2 and int(cls("0.9999")) == 0 and int(cls("-0.0")) == 0
    assert int(cls(str(MAX_VALUE))) == 2**96 - 1 and int(cls(str(MIN_VALUE))) == -(2**96 - 1)
    assert float(cls("1.5")) == 1.5 and float(cls("-1.5")) == -1.5 and float(cls("0.1")) == 0.1
    assert math.isinf(float(cls(str(MAX_VALUE)))) is False and float(cls(str(MAX_VALUE))) == 7.922816251426434e28


@pytest.mark.parametrize("cls", CLASSES)
def test_single_is_the_double_narrowed(cls: type) -> None:
    d = cls("0.1")
    assert d.to_single() == struct.unpack("<f", struct.pack("<f", 0.1))[0] and d.to_single() != d.to_double()
    assert cls(str(MAX_VALUE)).to_single() == struct.unpack("<f", struct.pack("<f", 7.922816251426434e28))[0]


def test_both_backends_agree_on_random_values() -> None:
    rng = random.Random(5)
    for _ in range(20000):
        m = rng.getrandbits(rng.randint(1, 96))
        s = rng.randint(0, 28)
        text = ("-" if rng.random() < 0.5 else "") + (f"{m}e-{s}" if s else str(m))
        a, b = NetDecimal(text), NetDecimalPy(text)
        assert a.to_double() == b.to_double() and a.to_single() == b.to_single()
        assert a.to_double(dotnet=11) == b.to_double(dotnet=11) and a.to_single(dotnet=11) == b.to_single(dotnet=11)
        for name in INTEGERS.values():
            ra = rb = None
            try:
                ra = getattr(a, name)()
            except OverflowError:
                ra = "overflow"
            try:
                rb = getattr(b, name)()
            except OverflowError:
                rb = "overflow"
            assert ra == rb
        assert int(a) == int(b)


def test_x64_without_avx512_differs_by_at_most_one_unit_in_the_last_place() -> None:
    """On an x64 machine without AVX-512 the runtime converts a ``ulong`` of 2**63 or more with two roundings; on ARM64 and with
    AVX-512 it uses one. We round once. The two answers are never more than one unit in the last place apart."""
    powers = [float(f"1e{n}") for n in range(29)]
    rng = random.Random(8)
    for _ in range(20000):
        m = rng.getrandbits(96) | (1 << 63)
        s = rng.randint(0, 28)
        low = m & (2**64 - 1)
        two_roundings = (
            (float(low - 2**64) + 1.8446744073709552e19 if low >= 2**63 else float(low)) + float(m >> 64) * 1.8446744073709552e19
        ) / powers[s]
        ours = NetDecimalPy(f"{m}e-{s}").to_double()
        assert abs(ours - two_roundings) <= math.ulp(ours)


@pytest.mark.parametrize("cls", CLASSES)
def test_dotnet_11_gives_the_nearest_double(cls: type) -> None:
    from decimal import Decimal

    rng = random.Random(11)
    for _ in range(5000):
        m = rng.getrandbits(rng.randint(1, 96))
        s = rng.randint(0, 28)
        text = f"{m}e-{s}" if s else str(m)
        assert cls(text).to_double(dotnet=11) == float(Decimal(text))
    # .NET 9 and 10 compute (low + high * 2**64) / 10**scale, which is not always the nearest double
    assert cls("499633326.13769528398641369181").to_double(dotnet=11) != cls("499633326.13769528398641369181").to_double()


@pytest.mark.parametrize("cls", CLASSES)
def test_dotnet_must_be_a_version_number(cls: type) -> None:
    with pytest.raises(ValueError, match="major version"):
        cls("1").to_double(dotnet=0)
