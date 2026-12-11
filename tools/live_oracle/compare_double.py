"""Compares ``NetDecimal.from_double`` (Rust and pure Python) with the output of the oracle, for the inputs of ``gen_double.py``.

    compare_double.py inputs.txt expected.txt [--show N] [--dotnet MAJOR]   (MAJOR 10 or more for the exact cast, 9 by default)
Each expected line is ``<decimal text>|<scale>`` or ``ERR:overflow``.
"""
import sys
from collections import Counter
from decimal import Decimal  # noqa: F401 (kept for the reader of a failure)

from netdecimal import BACKEND, NetDecimal, NetDecimalPy

import struct


def double(hexbits: str) -> float:
    """The double of 16 hex digits."""
    return struct.unpack("<d", struct.pack("<Q", int(hexbits, 16)))[0]


def run(cls: type, x: float, dotnet: int = 9) -> str:
    """The answer of a class in the format of the oracle."""
    try:
        v = cls.from_double(x, dotnet=dotnet)
    except OverflowError:
        return "ERR:overflow"
    return f"{v}|{v.scale}"


def main() -> None:
    """Compares and prints the figures."""
    inp, exp = sys.argv[1], sys.argv[2]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 10
    dotnet = int(sys.argv[sys.argv.index("--dotnet") + 1]) if "--dotnet" in sys.argv else 9
    ok, bad = Counter(), []
    with open(inp) as i, open(exp) as e:
        for n, (line, want) in enumerate(zip(i, e, strict=True)):
            h = line.split("|")[1]
            x = double(h)
            want = want.rstrip("\n")
            for name, cls in (("rust", NetDecimal), ("python", NetDecimalPy)):
                got = run(cls, x, dotnet)
                if got == want:
                    ok[name] += 1
                else:
                    bad.append((name, h, repr(x), want, got))
    print(f"backend {BACKEND}; {n + 1} cases")
    for name in ("rust", "python"):
        print(f"  {name:7} identical {ok[name]:>9}  different {sum(1 for b in bad if b[0] == name)}")
    for b in bad[:show]:
        print("  DIFF", *b)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
