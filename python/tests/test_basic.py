import pytest
from hypothesis import given, strategies as st

import netdecimal
from netdecimal import MAX_VALUE, MidpointRounding, NetDecimal, NetDecimalPy

digits = st.integers(min_value=-(10**20), max_value=10**20)
scales = st.integers(min_value=0, max_value=10)


def make(n: int, s: int) -> NetDecimal:
    return NetDecimal(f"{n}e-{s}") if s else NetDecimal(n)


def test_scale_is_kept() -> None:
    assert str(NetDecimal("1.50") * 2) == "3.00"
    assert str(NetDecimal("1.50") + NetDecimal("2.5")) == "4.00"


def test_overflow_and_zero_division() -> None:
    with pytest.raises(OverflowError):
        MAX_VALUE + 1
    with pytest.raises(ZeroDivisionError):
        NetDecimal(1) / 0


def test_float_is_refused() -> None:
    with pytest.raises(TypeError):
        NetDecimal(0.1)  # type: ignore[arg-type]


def test_rounding_modes() -> None:
    assert str(NetDecimal("2.5").round(0)) == "2"
    assert str(NetDecimal("2.5").round(0, MidpointRounding.AWAY_FROM_ZERO)) == "3"
    assert str(NetDecimal("-0.5").truncate()) == "0"


def test_division_scale() -> None:
    assert str(NetDecimal(1) / 3) == "0.3333333333333333333333333333"
    assert str(NetDecimal("4.00") / 2) == "2.00"


@given(digits, scales)
def test_text_round_trip(n: int, s: int) -> None:
    x = make(n, s)
    assert NetDecimal(str(x)) == x and NetDecimal(str(x)).scale == x.scale


small = st.integers(min_value=-(10**12), max_value=10**12)


@given(small, scales, small, scales)
def test_add_commutes_and_scale_is_max(n1: int, s1: int, n2: int, s2: int) -> None:
    # while the sum needs fewer than 96 bits no digit is lost, so the scale is the larger one (as in .NET)
    a, b = make(n1, s1), make(n2, s2)
    assert a + b == b + a
    assert (a + b).scale == max(a.scale, b.scale)


@given(digits, scales, digits, scales)
def test_sum_never_gains_a_decimal(n1: int, s1: int, n2: int, s2: int) -> None:
    # near the 96-bit limit .NET lowers the scale to make the sum fit; it never raises it
    a, b = make(n1, s1), make(n2, s2)
    assert (a + b).scale <= max(a.scale, b.scale)


@given(st.lists(st.tuples(small, scales), max_size=40))
def test_total_mean_dot_equal_the_item_by_item_loops(items: list[tuple[int, int]]) -> None:
    for cls in (NetDecimal, NetDecimalPy):
        values = [str(make(n, s)) for n, s in items]
        acc = cls(0)
        for v in values:
            acc = acc + v
        assert str(netdecimal.total(values)) == str(acc)
        if values:
            assert str(netdecimal.mean(values)) == str(acc / len(values))
            assert str(netdecimal.dot(values, values)) == str(sum((cls(v) * v for v in values), cls(0)))


def test_empty_and_mismatched_sequences() -> None:
    assert str(netdecimal.total([])) == "0"
    with pytest.raises(ValueError):
        netdecimal.mean([])
    with pytest.raises(ValueError):
        netdecimal.dot(["1"], ["1", "2"])
    with pytest.raises(ValueError):
        netdecimal.dot(["1", "2"], ["1"])
