"""Replay of JSON recorded from the real Newtonsoft.Json and System.Text.Json on .NET 8 (data only, no .NET needed).

Recorded by netdecimal-bench (tools/wire_oracle, tools/stj_oracle).
"""

import base64
import gzip
import json
import struct
from typing import Any

import pytest

from netdecimal import NetDecimal, wire
from paths import TESTDATA
from tagged_trees import build

pytestmark = pytest.mark.skipif(not hasattr(wire, "dumps"), reason="needs the compiled extension")


def test_recorded_newtonsoft_output() -> None:
    lines = gzip.decompress((TESTDATA / "wire-dotnet.tsv.gz").read_bytes()).decode().splitlines()
    assert len(lines) == 8300
    wrong = []
    for n, line in enumerate(lines):
        tree, want = line.split("\t")
        got = wire.dumps(build(json.loads(tree)))
        if got != base64.b64decode(want):
            wrong.append((n, base64.b64decode(want)[:200], got[:200]))
    assert not wrong, (len(wrong), wrong[:3])


def _contains(tree: list, tags: tuple[str, ...]) -> bool:
    stack = [tree]
    while stack:
        t = stack.pop()
        if t[0] in tags:
            return True
        if t[0] == "a":
            stack.extend(t[1])
        elif t[0] == "o":
            stack.extend(v for _, v in t[1])
    return False


def _stj_replay(failures: list) -> int:
    """Replays wire-stj-dotnet.tsv.gz (answers of .NET 8) with ``style="stj"``; returns the number of rows replayed."""
    lines = gzip.decompress((TESTDATA / "wire-stj-dotnet.tsv.gz").read_bytes()).decode().splitlines()
    replayed = 0
    for n, line in enumerate(lines):
        cols = line.split("\t")
        sets, tree_text, want = cols[0], cols[1], cols[2]
        tree = json.loads(tree_text)
        # Python has no 32-bit float and no sub-microsecond tick; an aware datetime at offset 0 is a DateTime (Z), not a
        # DateTimeOffset.
        if _contains(tree, ("g",)) or _contains_utc_offset(tree) or _has_sub_microsecond(tree):
            continue
        value = build(tree)
        dates = "date" if _contains(tree, ("do",)) else "datetime"
        try:
            got: bytes | str = wire.dumps(value, style="stj", dates=dates, numbers_as_strings=sets == "string")
        except ValueError:
            got = "ERR"
        replayed += 1
        ok = got == (base64.b64decode(want[3:]) if want.startswith("OK:") else "ERR")
        if not ok:
            failures.append((n, sets, tree_text[:80], want[:80], got[:80]))
    return replayed


def _has_sub_microsecond(tree: list) -> bool:
    """A datetime of Python counts microseconds, .NET 100 ns ticks."""
    stack = [tree]
    while stack:
        t = stack.pop()
        if t[0] in ("t", "to") and t[7] % 10:
            return True
        if t[0] == "a":
            stack.extend(t[1])
        elif t[0] == "o":
            stack.extend(v for _, v in t[1])
    return False


def _contains_utc_offset(tree: list) -> bool:
    stack = [tree]
    while stack:
        t = stack.pop()
        if t[0] == "to" and t[-1] == 0:
            return True
        if t[0] == "a":
            stack.extend(t[1])
        elif t[0] == "o":
            stack.extend(v for _, v in t[1])
    return False


def test_recorded_system_text_json_output() -> None:
    """The ``style="stj"`` output against what real .NET 8 wrote (data only); depth cases nest 1000 levels, so a big stack."""
    import sys
    import threading

    failures: list = []
    count: list[int] = []
    old = sys.getrecursionlimit()
    sys.setrecursionlimit(50000)
    threading.stack_size(256 << 20)
    try:
        t = threading.Thread(target=lambda: count.append(_stj_replay(failures)))
        t.start()
        t.join()
    finally:
        sys.setrecursionlimit(old)
        threading.stack_size(0)
    assert count and count[0] > 150_000
    assert not failures, (len(failures), failures[:3])


def _numbers(tree: Any, out: list[str]) -> None:
    """The exact text of every number of a loaded tree, in document order."""
    if isinstance(tree, dict):
        for v in tree.values():
            _numbers(v, out)
    elif isinstance(tree, list):
        for v in tree:
            _numbers(v, out)
    elif isinstance(tree, (int, NetDecimal)) and not isinstance(tree, bool):
        out.append(str(tree))


def test_recorded_system_text_json_reader() -> None:
    """``loads(style="stj")`` against ``Utf8JsonReader`` of .NET 8 (data only): accepted or refused, and each decimal."""
    lines = gzip.decompress((TESTDATA / "read-stj-dotnet.tsv.gz").read_bytes()).decode().splitlines()
    assert len(lines) > 57_000
    wrong = []
    for n, line in enumerate(lines):
        cols = line.split("\t")
        data, want = base64.b64decode(cols[1]), cols[2]
        try:
            tree: Any = wire.loads(data, style="stj")
            got = "OK"
        except (ValueError, OverflowError):
            got = "ERR"
        events = base64.b64decode(want[3:]).decode().split(";") if want.startswith("OK:") else []
        if got == "ERR" and want.startswith("OK:"):
            # .NET read it but could not convert a string, a name or a number (lone surrogate, not UTF-8, beyond a decimal)
            if not any(e in ("Sx", "Px") or (e.startswith("N") and "|d=x" in e) for e in events):
                wrong.append((n, "refused", data[:60]))
        elif got == "OK" and not want.startswith("OK:"):
            wrong.append((n, "accepted", data[:60]))
        elif got == "OK":
            theirs = [e.split("|d=")[1].split("|")[0] for e in events if e.startswith("N")]
            ours: list[str] = []
            _numbers(tree, ours)
            if len(theirs) == len(ours) and any(t != "x" and t != o for t, o in zip(theirs, ours, strict=True)):
                wrong.append((n, "number", data[:60], theirs[:3], ours[:3]))
    assert not wrong, (len(wrong), wrong[:3])


def test_doubles_of_dotnet_core_3_and_later() -> None:
    """Newtonsoft.Json on .NET Core 3.1 writes some doubles from 1e16 to 1e25 with more digits than .NET 5 and later."""
    rows = gzip.decompress((TESTDATA / "wire_double_core3_vectors.txt.gz").read_bytes()).decode().splitlines()
    rows = [r for r in rows if not r.startswith("#")]
    assert len(rows) == 7560
    wrong = []
    different = 0
    for row in rows:
        bits, core3, later = row.split("\t")
        x = struct.unpack(">d", bytes.fromhex(bits))[0]
        if wire.dumps(x, dotnet=3) != core3.encode():
            wrong.append((bits, "3.1", core3, wire.dumps(x, dotnet=3)))
        if wire.dumps(x) != later.encode():
            wrong.append((bits, "later", later, wire.dumps(x)))
        different += core3 != later
    assert not wrong, (len(wrong), wrong[:3])
    assert different == 3559


def test_dotnet_argument_of_dumps() -> None:
    assert wire.dumps(6.1443960000000007e20, dotnet=3) == b"6.144396000000001E+20"
    assert wire.dumps(6.1443960000000007e20) == b"6.144396E+20"
    assert wire.dumps(6.1443960000000007e20, dotnet=10) == b"6.144396E+20"
    with pytest.raises(ValueError, match="dotnet"):
        wire.dumps(1.5, dotnet=0)
