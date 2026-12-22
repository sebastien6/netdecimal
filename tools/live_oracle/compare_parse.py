"""Compares ``try_parse`` (Rust and pure Python) with the output of the oracle, for the inputs of ``gen_parse.py``.

    compare_parse.py inputs.txt expected.txt [--show N] [--record vectors.txt.gz]

Each expected line is ``false`` or the four ints of ``GetBits`` of the value. One known difference is counted apart and does not fail the run:
.NET keeps the sign of a zero (``"-0"``), this library does not, so a zero whose answer carries the sign bit comes back without it.
"""
import gzip
import sys
from collections import Counter

from netdecimal import BACKEND, NetDecimal, NetDecimalPy


def answer(cls: type, text: str) -> str:
    """The answer of a class in the format of the oracle."""
    d = cls.try_parse(text)
    return "false" if d is None else "|".join(map(str, d.get_bits()))


def known(want: str, got: str) -> bool:
    """A zero that .NET gave a sign (the sign bit of the flags) and this library did not."""
    w = want.split("|")
    if len(w) != 4 or w[:3] != ["0", "0", "0"]:
        return False
    flags = int(w[3])
    return flags < 0 and got == f"0|0|0|{flags & 0x7FFFFFFF}"


def main() -> None:
    inp, exp = sys.argv[1], sys.argv[2]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 10
    record = sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
    ok, explained, bad, kept, n = Counter(), Counter(), [], [], -1
    with open(inp) as i, open(exp) as e:
        for n, (line, want) in enumerate(zip(i, e, strict=True)):
            _, hexed = line.rstrip("\n").split("|")
            want = want.rstrip("\n")
            text = bytes.fromhex(hexed).decode("utf-8")
            kept.append(f"{hexed}|{want}")
            for label, cls in (("rust", NetDecimal), ("python", NetDecimalPy)):
                got = answer(cls, text)
                if got == want:
                    ok[label] += 1
                elif known(want, got):
                    explained[label] += 1
                else:
                    bad.append((label, repr(text), want, got))
    if record:
        header = "# hex of the UTF-8 text|expected (false, or the 4 ints of GetBits), recorded from System.Decimal (.NET 8); see tools/live_oracle/compare_parse.py\n"
        with open(record, "wb") as out:
            out.write(gzip.compress((header + "\n".join(kept) + "\n").encode(), mtime=0))
        print(f"recorded {len(kept)} cases in {record}")
    print(f"backend {BACKEND}; {n + 1} cases")
    for label in ("rust", "python"):
        print(f"  {label:7} identical {ok[label]:>9}  known differences (negative zero) {explained[label]:>5}  different {sum(1 for b in bad if b[0] == label)}")
    for b in bad[:show]:
        print("  DIFF", *b)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
