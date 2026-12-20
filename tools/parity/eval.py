"""The Python package's answers for the inputs of the .NET oracles. ``python eval.py arithmetic|double|json < inputs``."""

import base64
import importlib.util
import json
import os
import struct
import sys
from pathlib import Path

from netdecimal import MidpointRounding, NetDecimal
from netdecimal.wire import dumps

TOOLS = Path(__file__).resolve().parent.parent


def arithmetic(line: str) -> str:
    """Answer one "op|a|b|dp|mode" line as the .NET oracle writes it."""
    op, a, b, dp, mode = line.split("|")
    try:
        x, y = NetDecimal(a or "0"), NetDecimal(b or "0")
        if op == "parse":
            return str(x)
        if op == "add":
            return str(x + y)
        if op == "sub":
            return str(x - y)
        if op == "mul":
            return str(x * y)
        if op == "div":
            return str(x / y)
        if op == "rem":
            return str(x % y)
        if op == "round":
            return str(x.round(int(dp), MidpointRounding.AWAY_FROM_ZERO if mode == "away" else MidpointRounding.TO_EVEN))
        return str({"trunc": x.truncate, "floor": x.floor, "ceil": x.ceiling}[op]())
    except OverflowError:
        return "ERR:overflow"
    except ZeroDivisionError:
        return "ERR:div0"
    except ValueError:
        return "ERR:format"


def double(line: str) -> str:
    """Answer one (decimal)double line: the text and the scale."""
    x = struct.unpack("<d", struct.pack("<Q", int(line.split("|")[1], 16)))[0]
    try:
        v = NetDecimal.from_double(x, dotnet=int(os.environ.get("PARITY_DOTNET", "9")))  # the .NET major being compared
    except OverflowError:
        return "ERR:overflow"
    return f"{v}|{v.scale}"


def main() -> None:
    """Answer every line of standard input."""
    spec = importlib.util.spec_from_file_location("trees", TOOLS / "wire_oracle" / "compare_python.py")
    if spec is None or spec.loader is None:
        raise ImportError("cannot load tools/wire_oracle/compare_python.py")
    trees = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(trees)
    answer = {
        "arithmetic": arithmetic,
        "double": double,
        "json": lambda line: base64.b64encode(dumps(trees.build(json.loads(line)))).decode(),
    }[sys.argv[1]]
    for line in sys.stdin:
        print(answer(line.rstrip("\n")))


if __name__ == "__main__":
    main()
