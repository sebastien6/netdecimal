"""Compares ``to_string(format, culture)`` of the compiled and the pure-Python ``NetDecimal`` with the answers of the live oracle.

    compare_format.py inputs.txt expected.txt [--show N] [--dotnet N] [--record vectors.txt.gz]

``inputs.txt`` comes from ``gen_format.py``, ``expected.txt`` from the oracle (``Oracle.dll < inputs.txt``). ``--record`` writes
``input|expected`` pairs (every input field is plain hex or ASCII) for ``testdata/dotnet``.
"""

import gzip
import sys
from collections import Counter

from netdecimal import NetDecimal, NetDecimalPy

BACKENDS = [("rust", NetDecimal), ("python", NetDecimalPy)]


def answer(cls: type, text: str, fmt: str, culture: str, dotnet: int = 9) -> str:
    try:
        return cls(text).to_string(fmt, culture, dotnet=dotnet).encode("utf-8").hex()
    except ValueError as e:
        return "ERR:Range" if "1,000,000" in str(e) else "ERR:Format"


def main() -> None:
    inp, exp = sys.argv[1], sys.argv[2]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 5
    dotnet = int(sys.argv[sys.argv.index("--dotnet") + 1]) if "--dotnet" in sys.argv else 9
    record = sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
    counts = {label: Counter() for label, _ in BACKENDS}
    differences, kept = [], []
    with open(inp) as a, open(exp) as b:
        for line, want in zip(a, b, strict=True):
            line, want = line.rstrip("\n"), want.rstrip("\n")
            _, text, hexed, culture = line.split("|")
            fmt = bytes.fromhex(hexed).decode("utf-8")
            kept.append(f"{text}|{hexed}|{culture}|{want}")
            for label, cls in BACKENDS:
                got = answer(cls, text, fmt, culture, dotnet)
                ok = got == want
                counts[label]["identical" if ok else "different"] += 1
                if not ok:
                    differences.append((label, text, fmt, culture, bytes.fromhex(want).decode() if not want.startswith("ERR") else want, bytes.fromhex(got).decode() if not got.startswith("ERR") else got))
    for label, c in counts.items():
        print(f"  {label:7} identical {c['identical']:>8}  different {c['different']}")
    for d in differences[:show]:
        print("   ", d)
    if record:
        head = "# decimal text|hex of the UTF-8 format|culture|hex of the UTF-8 result, or ERR:Format; recorded from decimal.ToString(format, culture), see tools/live_oracle/compare_format.py\n"
        with gzip.GzipFile(record, "wb", mtime=0) as f:
            f.write((head + "\n".join(kept) + "\n").encode())
        print(f"recorded {len(kept)} cases in {record}")
    sys.exit(1 if any(c["different"] for c in counts.values()) else 0)


if __name__ == "__main__":
    main()
