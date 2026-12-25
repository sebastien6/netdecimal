"""Replay of JSON recorded from the real Newtonsoft.Json on .NET 8 (data only, no .NET needed). See tools/wire_oracle."""

import base64
import gzip
import importlib.util
import json
import struct

import pytest

from netdecimal import wire
from paths import TESTDATA, TOOLS

pytestmark = pytest.mark.skipif(not hasattr(wire, "dumps"), reason="needs the compiled extension")


def test_recorded_newtonsoft_output() -> None:
    spec = importlib.util.spec_from_file_location("compare_python", TOOLS / "wire_oracle" / "compare_python.py")
    assert spec is not None and spec.loader is not None
    oracle = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(oracle)
    lines = gzip.decompress((TESTDATA / "wire-dotnet.tsv.gz").read_bytes()).decode().splitlines()
    assert len(lines) == 8300
    wrong = []
    for n, line in enumerate(lines):
        tree, want = line.split("\t")
        got = wire.dumps(oracle.build(json.loads(tree)))
        if got != base64.b64decode(want):
            wrong.append((n, base64.b64decode(want)[:200], got[:200]))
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
