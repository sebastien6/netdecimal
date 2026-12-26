"""The Python package's answers for the inputs of the .NET oracles. ``python eval.py arithmetic|double|single|convert|members|bits|parse|styles|format|json < inputs``."""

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
            return str(x.round(int(dp), MidpointRounding(mode)))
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


def single(line: str) -> str:
    """Answer one (decimal)float line: the text and the scale."""
    x = struct.unpack("<f", struct.pack("<I", int(line.split("|")[1], 16)))[0]
    try:
        v = NetDecimal.from_single(x, dotnet=int(os.environ.get("PARITY_DOTNET", "9")))
    except OverflowError:
        return "ERR:overflow"
    return f"{v}|{v.scale}"


INTEGERS = {
    "byte": "to_byte", "sbyte": "to_sbyte", "i16": "to_int16", "u16": "to_uint16",
    "i32": "to_int32", "u32": "to_uint32", "i64": "to_int64", "u64": "to_uint64",
}  # fmt: skip
UNARY = {
    "Sign": "sign", "IsInteger": "is_integer", "IsNegative": "is_negative", "IsPositive": "is_positive",
    "IsEvenInteger": "is_even_integer", "IsOddInteger": "is_odd_integer", "IsCanonical": "is_canonical",
}  # fmt: skip
STATIC = {"Min": "min", "Max": "max", "MinMagnitude": "min_magnitude", "MaxMagnitude": "max_magnitude"}


def convert(line: str) -> str:
    """Answer one "conv|kind|decimal" line (the conversions out of a decimal) as the oracle writes it."""
    _, kind, text = line.split("|")
    d = NetDecimal(text)
    dotnet = int(os.environ.get("PARITY_DOTNET", "9"))
    try:
        if kind in INTEGERS:
            return str(getattr(d, INTEGERS[kind])())
        if kind == "cvt32":
            return str(d.round(0).to_int32())  # Convert.ToInt32 rounds to even, the cast truncates
        if kind == "f64":
            return f"{struct.unpack('<Q', struct.pack('<d', d.to_double(dotnet=dotnet)))[0]:016x}"
        return f"{struct.unpack('<I', struct.pack('<f', d.to_single(dotnet=dotnet)))[0]:08x}"
    except OverflowError:
        return "ERR:overflow"


def members(line: str) -> str:
    """Answer one "mem|Name|a[|b[|c]]" line (sign, predicates, min and max) as the oracle writes it."""
    _, name, *args = line.split("|")
    try:
        if name in UNARY:
            r = getattr(NetDecimal(args[0]), UNARY[name])()
        elif name in STATIC:
            r = getattr(NetDecimal, STATIC[name])(*args)
        elif name == "CopySign":
            r = NetDecimal(args[0]).copy_sign(args[1])
        else:
            r = NetDecimal(args[0]).clamp(args[1], args[2])
    except ValueError:
        return "ERR:arg"
    return ("true" if r else "false") if isinstance(r, bool) else str(r)


def bits(line: str) -> str:
    """Answer one "bits|d", "frombits|lo|mid|hi|flags" or "fromparts|lo|mid|hi|neg|scale" line as the oracle writes it."""
    op, *args = line.split("|")
    try:
        if op == "bits":
            r = NetDecimal(args[0]).get_bits()
        elif op == "frombits":
            r = NetDecimal.from_bits([int(a) for a in args]).get_bits()
        else:
            r = NetDecimal.from_parts(int(args[0]), int(args[1]), int(args[2]), args[3] == "1", int(args[4])).get_bits()
    except ValueError:
        return "ERR:arg" if op == "frombits" else "ERR:range"
    return "|".join(map(str, r))


def parse(line: str) -> str:
    """Answer one "tryparse|hex of the UTF-8 text" line as the oracle writes it."""
    d = NetDecimal.try_parse(bytes.fromhex(line.split("|")[1]).decode("utf-8"))
    return "false" if d is None else "|".join(map(str, d.get_bits()))


def styles(line: str) -> str:
    """Answer one "parsex|hex of the UTF-8 text|styles|culture" line as the oracle writes it (bits, or ERR:Format, ERR:Overflow, ERR:Argument)."""
    _, hexed, flags, culture = line.split("|")
    try:
        d = NetDecimal.parse(bytes.fromhex(hexed).decode("utf-8"), int(flags), culture, dotnet=int(os.environ.get("PARITY_DOTNET", "9")))
    except OverflowError:
        return "ERR:Overflow"
    except ValueError as error:
        return "ERR:Argument" if "styles" in str(error) or "culture" in str(error) else "ERR:Format"
    return "|".join(map(str, d.get_bits()))


def fmt(line: str) -> str:
    """Answer one "fmt|decimal text|hex of the UTF-8 format|culture" line as the oracle writes it (the hex of the result, or ERR:Format)."""
    _, text, hexed, culture = line.split("|")
    try:
        result = NetDecimal(text).to_string(bytes.fromhex(hexed).decode("utf-8"), culture, dotnet=int(os.environ.get("PARITY_DOTNET", "9")))
    except ValueError as error:
        return "ERR:Range" if "1,000,000" in str(error) else "ERR:Format"
    return result.encode("utf-8").hex()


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
        "single": single,
        "convert": convert,
        "members": members,
        "bits": bits,
        "parse": parse,
        "styles": styles,
        "format": fmt,
        "json": lambda line: base64.b64encode(dumps(trees.build(json.loads(line)))).decode(),
    }[sys.argv[1]]
    for line in sys.stdin:
        print(answer(line.rstrip("\n")))


if __name__ == "__main__":
    main()
