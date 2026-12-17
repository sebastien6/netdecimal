"""Replay of JSON recorded from the real Newtonsoft.Json on .NET 8 (data only, no .NET needed). See tools/wire_oracle."""

import base64
import gzip
import importlib.util
import json
from pathlib import Path

import pytest

from netdecimal import wire

ROOT = Path(__file__).resolve().parent.parent
pytestmark = pytest.mark.skipif(not hasattr(wire, "dumps"), reason="needs the compiled extension")


def test_recorded_newtonsoft_output() -> None:
    spec = importlib.util.spec_from_file_location("compare_python", ROOT / "tools" / "wire_oracle" / "compare_python.py")
    assert spec is not None and spec.loader is not None
    oracle = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(oracle)
    lines = gzip.decompress((ROOT / "tests" / "data" / "wire-dotnet.tsv.gz").read_bytes()).decode().splitlines()
    assert len(lines) == 8300
    wrong = []
    for n, line in enumerate(lines):
        tree, want = line.split("\t")
        got = wire.dumps(oracle.build(json.loads(tree)))
        if got != base64.b64decode(want):
            wrong.append((n, base64.b64decode(want)[:200], got[:200]))
    assert not wrong, (len(wrong), wrong[:3])
