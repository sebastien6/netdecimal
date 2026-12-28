"""Builds a Python value from a tagged tree of the .NET oracle (testdata/dotnet/wire-dotnet.tsv.gz, wire-stj-dotnet.tsv.gz)."""

from __future__ import annotations

import datetime as dt
import struct
from typing import Any

from netdecimal import NetDecimal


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
    if tag in ("day", "do"):
        return dt.date(*t[1:])
    if tag in ("t", "to"):
        y, mo, d, h, mi, s, ticks, off = t[1:]
        zone = None if off is None else dt.timezone(dt.timedelta(minutes=off))
        return dt.datetime(y, mo, d, h, mi, s, ticks // 10, tzinfo=zone)
    if tag == "a":
        return [build(x) for x in t[1]]
    return {utf16(k): build(v) for k, v in t[1]}
