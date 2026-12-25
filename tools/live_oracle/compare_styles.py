"""Compare ``NetDecimal.parse`` (Rust and pure Python) with ``decimal.Parse(text, styles, culture)`` of .NET.

Usage:
    compare_styles.py inputs.txt expected.txt [--expected11 expected11.txt] [--show N] [--record vectors.txt.gz] [--dotnet N]

Each input line is ``parsex|hex of the UTF-8 text|styles|culture``; each expected line is the four ints of ``GetBits`` separated by ``|``, or
``ERR:Format``, ``ERR:Overflow`` or ``ERR:Argument`` (styles a decimal refuses). ``--expected11``: the answers of .NET 11 for the same inputs; they are checked with ``dotnet=11`` and recorded next to the others. One known difference does not fail the run: .NET keeps the sign
of a zero (``"-0"``), this library does not.
"""

import gzip
import sys
from collections import Counter

from compare_parse import known_difference

from netdecimal import BACKEND, NetDecimal, NetDecimalPy

BACKENDS = (("rust", NetDecimal), ("python", NetDecimalPy))


def answer(cls: type, text: str, styles: int, culture: str, dotnet: int) -> str:
    """The result of ``cls.parse`` in the format of the oracle."""
    if styles < 0 or styles & ~0x1FF:
        try:
            cls.parse(text, styles, culture, dotnet=dotnet)
        except ValueError:
            return "ERR:Argument"
        return "no error for invalid styles"
    try:
        return "|".join(map(str, cls.parse(text, styles, culture, dotnet=dotnet).get_bits()))
    except OverflowError:
        return "ERR:Overflow"
    except ValueError:
        return "ERR:Format"


def main() -> None:
    inp, exp = sys.argv[1], sys.argv[2]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 10
    record = sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
    dotnet = int(sys.argv[sys.argv.index("--dotnet") + 1]) if "--dotnet" in sys.argv else 9
    counts = {label: Counter() for label, _ in BACKENDS}
    differences, kept, total = [], [], 0
    exp11 = sys.argv[sys.argv.index("--expected11") + 1] if "--expected11" in sys.argv else None
    lines11 = open(exp11).read().splitlines() if exp11 else None
    with open(inp) as input_file, open(exp) as expected_file:
        for total, (line, expected) in enumerate(zip(input_file, expected_file, strict=True), start=1):
            _, hexed, styles_text, culture = line.rstrip("\n").split("|")
            want = expected.rstrip("\n")
            text = bytes.fromhex(hexed).decode("utf-8")
            styles = int(styles_text)
            want11 = lines11[total - 1] if lines11 else None
            kept.append(f"{hexed}|{styles}|{culture}|{want.replace(chr(124), chr(44))}" + (f"|{want11.replace(chr(124), chr(44))}" if want11 else ""))
            for label, cls in BACKENDS:
                checks = [(dotnet, want)] + ([(11, want11)] if want11 else [])
                for version, expect in checks:
                    got = answer(cls, text, styles, culture, version)
                    result = "identical" if got == expect else "known" if known_difference(expect, got) else "different"
                    counts[label][result] += 1
                    if result == "different":
                        differences.append((label, version, repr(text), styles, culture, expect, got))
    if record:
        header = (
            "# hex of the UTF-8 text|NumberStyles|culture|expected on .NET Core 3.1 to 10 (the 4 ints of GetBits joined by commas, or ERR:Format, ERR:Overflow, ERR:Argument)"
            "|expected on .NET 11 (when given), recorded from decimal.Parse; see tools/live_oracle/compare_styles.py\n"
        )
        with open(record, "wb") as out:
            out.write(gzip.compress((header + "\n".join(kept) + "\n").encode("utf-8"), mtime=0))
        print(f"recorded {len(kept)} cases in {record}")
    print(f"backend {BACKEND}; {total} cases")
    for label, _ in BACKENDS:
        s = counts[label]
        print(f"  {label:7} identical {s['identical']:>9}  known differences (negative zero) {s['known']:>5}  different {s['different']}")
    for d in differences[:show]:
        print("  DIFF", *d)
    if any(c["different"] for c in counts.values()):
        sys.exit(1)


if __name__ == "__main__":
    main()
