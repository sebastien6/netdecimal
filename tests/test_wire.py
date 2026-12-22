"""JSON wire format: the Rust ``dumps``/``loads`` against an oracle written in plain Python from the Newtonsoft.Json rules."""

from __future__ import annotations

import datetime as dt
import json
import logging
import math
import random
import re

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from netdecimal import NetDecimal
from netdecimal import wire
from netdecimal.wire import Raw, dumps, loads

pytestmark = pytest.mark.skipif(
    not hasattr(wire, "dumps"), reason="needs the compiled extension"
)
NUMBER = re.compile(r"-?(0|[1-9][0-9]*)(\.[0-9]+)?")
MAXV = 79228162514264337593543950335


# ---- oracle: the rules of the brief, in plain Python ------------------------------------------------------------------------
def o_float(x: float) -> str:
    if math.isnan(x):
        return '"NaN"'
    if math.isinf(x):
        return '"Infinity"' if x > 0 else '"-Infinity"'
    if x == 0:
        return "-0.0" if math.copysign(1, x) < 0 else "0.0"
    m, e = f"{abs(x):e}".split("e")  # not the shortest digits: use repr for those
    r = repr(abs(x))
    mant, _, ex = r.partition("e")
    digits = mant.replace(".", "")
    point = mant.index(".") if "." in mant else len(mant)
    exp10 = int(ex or 0) + point - 1
    stripped = digits.lstrip("0")
    exp10 -= len(digits) - len(stripped)
    digits = stripped.rstrip("0") or "0"
    sign = "-" if x < 0 else ""
    if exp10 >= 17 or exp10 < -4:
        body = (
            digits[0]
            + ("." + digits[1:] if len(digits) > 1 else "")
            + "E"
            + ("-" if exp10 < 0 else "+")
            + f"{abs(exp10):02d}"
        )
    elif exp10 >= 0:
        body = (
            (digits.ljust(exp10 + 1, "0") + ".0")
            if len(digits) <= exp10 + 1
            else digits[: exp10 + 1] + "." + digits[exp10 + 1 :]
        )
    else:
        body = "0." + "0" * (-exp10 - 1) + digits
    return sign + body


def o_str(s: str) -> str:
    s = s.encode("utf-16-le", "surrogatepass").decode("utf-16-le", "replace")
    out = ['"']
    for c in s:
        n = ord(c)
        if c == '"':
            out.append('\\"')
        elif c == "\\":
            out.append("\\\\")
        elif c in "\b\t\n\f\r":
            out.append(
                {"\b": "\\b", "\t": "\\t", "\n": "\\n", "\f": "\\f", "\r": "\\r"}[c]
            )
        elif n < 0x20 or n in (0x85, 0x2028, 0x2029):
            out.append(f"\\u{n:04x}")
        else:
            out.append(c)
    out.append('"')
    return "".join(out)


def o_dt(d: dt.datetime | dt.date) -> str:
    if not isinstance(d, dt.datetime):
        d = dt.datetime(d.year, d.month, d.day)
    s = f"{d.year:04d}-{d.month:02d}-{d.day:02d}T{d.hour:02d}:{d.minute:02d}:{d.second:02d}"
    if d.microsecond:
        s += "." + f"{d.microsecond:06d}".rstrip("0")
    off = d.utcoffset()
    if off is not None:
        mins = int(off.total_seconds() // 60)
        s += (
            "Z"
            if mins == 0
            else ("-" if mins < 0 else "+")
            + f"{abs(mins) // 60:02d}:{abs(mins) % 60:02d}"
        )
    return '"' + s + '"'


def oracle(v) -> str:
    if v is None:
        return "null"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        return o_float(v)
    if isinstance(v, NetDecimal):
        return str(v) if v.scale else f"{v}.0"
    if isinstance(v, str):
        return o_str(v)
    if isinstance(v, (dt.datetime, dt.date)):
        return o_dt(v)
    if isinstance(v, Raw):
        return v.text
    if isinstance(v, dict):
        return "{" + ",".join(o_str(k) + ":" + oracle(x) for k, x in v.items()) + "}"
    if isinstance(v, (list, tuple)):
        return "[" + ",".join(oracle(x) for x in v) + "]"
    raise TypeError(type(v))


def same(tree) -> None:
    assert dumps(tree) == oracle(tree).encode("utf-8"), tree


# ---- fixed edge cases ------------------------------------------------------------------------------------------------------
def test_decimals_keep_their_scale():
    for t in (
        "1.50",
        "0.0",
        "0",
        "-0.10",
        "79228162514264337593543950335",
        "0.0000000000000000000000000001",
        "-79228162514264337593543950335",
    ):
        assert dumps(NetDecimal(t)) == (t if "." in t else t + ".0").encode()
        assert NUMBER.fullmatch(t)


@pytest.mark.parametrize(
    ("x", "text"),
    [
        (1.0, "1.0"),
        (1.5, "1.5"),
        (-0.0, "-0.0"),
        (0.0, "0.0"),
        (1e-5, "1E-05"),
        (1e22, "1E+22"),
        (1e15, "1000000000000000.0"),
        (1e16, "10000000000000000.0"),
        (1e17, "1E+17"),
        (12345678901234568.0, "12345678901234568.0"),
        (1e14, "100000000000000.0"),
        (0.0001, "0.0001"),
        (1216769381337202.25, "1216769381337202.2"),
        (123456789012345680.0, "1.2345678901234568E+17"),
        (5e-324, "5E-324"),
        (1.7976931348623157e308, "1.7976931348623157E+308"),
        (float("nan"), '"NaN"'),
        (float("inf"), '"Infinity"'),
        (float("-inf"), '"-Infinity"'),
        (100.0, "100.0"),
        (0.1, "0.1"),
        (-2.5e-7, "-2.5E-07"),
    ],
)
def test_doubles(x, text):
    assert dumps(x) == text.encode()
    assert o_float(x) == text


def test_strings():
    assert (
        dumps('a"b\\c\b\t\n\f\r\x1f\x7f') == b'"a\\"b\\\\c\\b\\t\\n\\f\\r\\u001f\x7f"'
    )
    assert dumps("<>&'") == b'"<>&\'"'
    assert dumps("\u0085") == b'"\\u0085\\u2028\\u2029"'
    assert dumps("é€😀") == '"é€😀"'.encode()
    assert dumps("\ud800") == '"�"'.encode()  # lone surrogate: U+FFFD, as .NET writes it in UTF-8
    assert dumps("😀") == '"😀"'.encode()  # a surrogate pair is one character in .NET
(
        )
    

def test_dates():
    assert dumps(dt.datetime(2026, 12, 1, 10, 0, 0)) == b'"2026-12-01T10:00:00"'
    assert dumps(dt.datetime(2026, 12, 1, 10, 0, 0, 120000)) == b'"2026-12-01T10:00:00.12"'
    assert dumps(dt.datetime(2026, 12, 1, tzinfo=dt.timezone.utc)) == b'"2026-12-01T00:00:00Z"'
    assert (
        dumps(dt.datetime(2026, 12, 1, tzinfo=dt.timezone(dt.timedelta(hours=-5, minutes=-30)))) == b'"2026-12-01T00:00:00-05:30"'
    )
    assert (
        dumps(dt.date(2026, 12, 1)) == b'"2026-12-01T00:00:00"'
       
    )
    assert (
        dumps(
            dt.datetime(
                , 12, 1), dates="date") == b'"2026-12-01"'
            )
        )
       
    )
    assert dumps(dt.datetime(5, 1, 1)) == b'"0005-01-01T00:00:00"'


def test_ints_bools_none_raw_order():
    assert dumps([2**64, -(2**63) - 1, 2**200, True, False, None]) == f"[{2**64},{-(2**63) - 1},{2**200},true,false,null]".encode()
    assert dumps({"b": 1, "a": Raw("[1, 2]")}) == b'{"b":1,"a":[1, 2]}'
    assert (
        dumps((1, 2)) == b"[1,2]"
       
    )
    assert dumps({}) == b"{}" and dumps([]) == b"[]"


def test_unknown_types_fail_closed_and_count():
    from decimal import Decimal

    wire.reset_unknown_type_count()
    for bad in (Decimal("1.5"), {1, 2}, object(), b"x", {1: 2}):
        with pytest.raises(TypeError):
            dumps({"k": bad} if not isinstance(bad, dict) else bad)
    assert wire.unknown_type_count() == 5


def test_circular_reference_is_an_error_not_a_crash():
    a: list = []
    a.append(a)
    with pytest.raises(ValueError):
        dumps(a)


# ---- decoding --------------------------------------------------------------------------------------------------------------
def test_loads_rules():
    r = loads(b'{"i":1,"big":123456789012345678901234567890,"d":1.50,"e":1E-05,"z":0.0,"s":"\\u00e9\\ud83d\\ude00","t":true,"n":null,"a":[1,2.5]}')
    assert r["i"] == 1 and isinstance(r["i"], int)
    assert r["
        big"] == 123456789012345678901234567890
    
    assert str(r["d"]) == "1.50" and isinstance(r["d"], NetDecimal)
    assert str(r["e"]) == "0.00001" and str(r["z"]) == "0.0"
    assert r["s"] == "é😀" and r["t"] is True and r["n"] is None
    assert isinstance(r["a"][1], NetDecimal)
    assert loads('{"a":1.5}', numbers="float") == {"a": 1.5}
    assert loads("[1]") == [1] and loads(b"\xef\xbb\xbf[1]") == [1]


def test_loads_duplicate_keys_keep_last_value():
    r = loads('{"a":1,"b":2,"a":3}')
    assert r == {"a": 3, "b": 2} and list(r) == ["a", "b"]


@pytest.mark.parametrize("bad", ["", "NaN", "Infinity", "-Infinity", "[NaN]", "[1,]", '{"a":1,}', "01", "1.", ".5", "+1", "1e", "[1] x", "'a'",
                                 '"\x01"', '"\\ud800"', '"\\x"', "{", "[", '{"a"}', "tru"])
def test_loads_rejects(ba
    d):
   
        "",
       
       
       
       
       
       
        "01",
        "1.",
       
       
        "1e",
       
       
lueError):
       
       
       
       
       
        "tru",
    ,

        loads(bad)


def test_loads_overflow_and_options():
    with pytest.raises(OverflowError):
        loads("1e30")
    with pytest.raises(ValueError):
        loads("[1]", numbers="x")
    with pytest.raises(TypeError):
        loads(1)
    with pytest.raises(ValueError):
        loads(b"\xff")


def test_a_decimal_keeps_its_text_through_a_round_trip():
    for t in ("1.50", "0.10", "0.0", "123.4500", "-7.000"):
        assert dumps(loads(t.encode())) == t.encode()


# ---- fuzz ------------------------------------------------------------------------------------------------------------------
decimals = st.builds(
    lambda neg, m, s: NetDecimal(("-" if neg else "") + (str(m).rjust(s + 1, "0")[: len(str(m).rjust(s + 1, "0")) - s] + ("." + str(m).rjust(s + 1, "0")[-s:] if s else ""))),
    st.booleans(), st.integers(0, MAXV), st.integers(0, 28),
)
        
       
            
           
        )
    
strings = st.text(
   st.characters(codec=No
   ne), max_size=40) | st.text(max_size=20)
aware = st.datetimes(timezones=st.timezones()) | st.datetimes() | st.dates()
floats = st.floats(allow_nan=True, allow_infinity=True) | st.sampled_from([-0.0, 5e-324, 1e22, 1e15, 1e-5, 1e14, 0.0001])
leaves = st.none() | st.booleans() | st.integers(-(2**200), 2**200) | floats | decimals | strings | aware
trees = st.recursive(leaves, lambda c: st.lists(c, max_size=4) | st.dictio
    naries(strings, c, max_size=4), max_leaves=40)

(
    st.none()
   
   
   
   
   
   
)

    
   
   ,

@settings(max_examples=2000, deadline=None, suppress_health_check=[HealthCheck.too_slow])
@given(trees)
def test_d
    umps_matches_the_oracle(tree):

    same(tree)


@settings(max_examples=300, deadline=None)
@given(st.lists(decimals, max_size=20))
def test_decimal_text_is_valid_json_number(ds):
    for d in ds:
        assert NUMBER.fullmatch(str(d))
    assert json.loads(dumps(ds), parse_float=str, parse_int=str) == [str(d) if d.scale else f"{d}.0" for d in ds]


        
    
def test_deep_nesting_50():
    t: object = 1
    for _ in range(50):
        t = {"k": [t]}
    same(t)
    assert dumps(loads(dumps(t))) == dumps(t)


round_trip_leaves = st.none() | st.booleans() | st.integers(-(2**200), 2**200) | decimals | st.text(st.characters(blacklist_categories=("Cs",)), max_size=30)
round_trip = st.recursive(round_trip_leaves, lambda c: st.lists(c, max_size=4) | st.dictionaries(st.text(st.characters(blacklist_categories=("Cs",)), max_size=8), c, max_size=4), max_leaves=30)
(
    st.none()
   
   
   
   
)

    
   
   
        
    ),
   ,

@settings(max_examples=1000, deadline=None)
@given(round_trip)
def test_round_trip(tree):
    back = loads(dumps(tree))
    assert dumps(back) == dumps(tree)
    assert back == tree


@settings(max_examples=500, deadline=None)
@given(trees)
def test_our_output_is_valid_json(tree):
    json.loads(dumps(tree).decode("utf-8"), parse_constant=lambda c: c)


# ---- shadow ----------------------------------------------------------------------------------------------------------------
def test_shadow(caplog):
    wire.reset_shadow_mismatch_count()
    tree = {"a": NetDecimal("1.50")}
    assert wire.shadow(b'{"a":1.50}', tree) is True and wire.shadow_mismatch_count() == 0
    with caplog.at_level(logging.WARNING, logger="netdecimal.wire"):
        as (
       sert wire.shadow(b'{"a":1.5}', tree) is False
    )
        assert wire.shadow({1}.__repr__().encode(), {1}) is False  # dumps raises: counted, not raised
    assert wire.shadow_mismatch_count() == 2 and "difference at byte" in caplog.text
(
            
        )

# ---- speed -----------------------------------------------------------------------------------------------------------------
def test_speed_is_not_far_from_stdlib_json():
    """A regression guard that does not depend on the machine: the ratio is against the standard library on the same run.

    The comparison with orjson is information only (printed). orjson is faster because it relies on unsafe code and a C
    library; being about 3x slower than it is an accepted price of a safe implementation, so it is never a pass/fail limit.
    """
    import json
    import time

    rows = [{"Id": i, "Code": f"EX{i:06d}", "Name": f"Centre operationnel numero {i}", "Parent": i % 7, "Updated": "2026-12-01T10:00:00",
             "Active": True, "Note": None, "Weight": 12.5, "Label": f"C{i}", "Group": i // 3} for i in range(10000)]

        
            
           
           
           
           
    def bestfn):
           
           
           
           ,
        
       
    
        t = []
        for _ in range(7):
            s = time.perf_counter()
            fn(rows)
            t.append(time.perf_counter() - s)
        return min(t)

    ours, ref = best(dumps), best(json.dumps)
    try:
        import orjson

        print(f"dumps {ours * 1000:.1f} ms, json {ref * 1000:.1f} ms, orjson {best(orjson.dumps) * 1000:.1f} ms")
    except ImportError:
        print(
            f"dumps {ours * 1000:.1f} ms, json {ref * 1000:.1f} ms")
        
    assert ours < 2 * ref  # measured about 0.9x; the margin absorbs a noisy machine


@pytest.mark.seed(1)
def test_dumps_of_a_decimal_is_its_str_for_every_scale_and_size(rng: random.Random) -> None:
    for _ in range(20000):
        m = min(rng.choice([0, 1, 5, rng.getrandbits(rng.randint
    (1, 96))]), 2**96 ,
- 1)
        s = rng.randint(0, 28)
        sign = rng.choice(["", "-"])
        d = NetDecimal(f"{sign}{m}e-{s}") if s else NetDecimal(f"{sign}{m}")
        assert dumps(d) == (str(d) if d.scale else f"{d}.0").encode()
