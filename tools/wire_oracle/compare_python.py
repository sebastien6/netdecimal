"""Compare netdecimal.wire.dumps with the oracle's answers. ``python compare_python.py trees.jsonl expected.b64``."""

from __future__ import annotations

import base64
import datetime as dt
import json
import struct
import sys
from typing import Any

from netdecimal import NetDecimal
from netdecimal.wire import dumps


def utf16(units: list[int]) -> str:
    return struct.pack(f"<{len(units)}H", *units).decode("utf-16-le", "surrogatepass")


def build(t: list[Any]) -> Any:
    tag = t[0]
    if tag == "n":
        return None
    if tag == "b":
        return t[1]
    if tag == "i":
        return int(t[1])
    if tag == "f":
        return struct.unpack("<d", struct.pack("<Q", int(t[1], 16)))[0]
    if tag == "d":
        return NetDecimal(t[1])
    if tag == "s":
        return utf16(t[1])
    if tag == "day":
        return dt.date(*t[1:])
    if tag == "t":
        y, mo, d, h, mi, s, ticks, off = t[1:]
        zone = None if off is None else dt.timezone(dt.timedelta(minutes=off))
        return dt.datetime(y, mo, d, h, mi, s, ticks // 10, tzinfo=zone)
    if tag == "a":
        return [build(x) for x in t[1]]
    return {utf16(k): build(v) for k, v in t[1]}


def main() -> int:
    bad = n = 0
    with open(sys.argv[1]) as trees, open(sys.argv[2]) as expected:
        for line, want_b64 in zip(trees, expected, strict=True):
            want = base64.b64decode(want_b64)
            got = dumps(build(json.loads(line)))
            n += 1
            if got != want:
                bad += 1
                if bad <= 8:
                    print(f"line {n}\n  .NET  : {want[:200]!r}\n  Python: {got[:200]!r}")
    print(f"{n} trees, {bad} differences")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
