"""Compares ``get_bits``, ``from_bits`` and ``from_parts`` (Rust and pure Python) with the output of the oracle, for the inputs of ``gen_bits.py``.

    compare_bits.py inputs.txt expected.txt [--show N] [--record vectors.txt.gz]

Each expected line is the four ints of ``GetBits`` of the result, ``ERR:arg`` (flags that are not valid) or ``ERR:range`` (a scale above 28 in
``from_parts``). One known difference is counted apart and does not fail the run: .NET keeps the sign of a zero, this library does not, so a
zero whose answer carries the sign bit comes back without it.
"""
import gzip
import sys
from collections import Counter

from netdecimal import BACKEND, NetDecimal, NetDecimalPy


def answer(cls: type, op: str, args: list[str]) -> str:
    """The answer of a class in the format of the oracle."""
    try:
        if op == "bits":
            r = cls(args[0]).get_bits()
        elif op == "frombits":
            r = cls.from_bits([int(a) for a in args]).get_bits()
        else:
            lo, mid, hi, neg, scale = args
            r = cls.from_parts(int(lo), int(mid), int(hi), neg == "1", int(scale)).get_bits()
    except ValueError:
        return "ERR:arg" if op == "frombits" else "ERR:range"
    return "|".join(map(str, r))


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
            op, *args = line.rstrip("\n").split("|")
            want = want.rstrip("\n")
            if answer(NetDecimalPy, op, args) == want:
                kept.append(f"{op}|{'|'.join(args)}|{want}")
            for label, cls in (("rust", NetDecimal), ("python", NetDecimalPy)):
                got = answer(cls, op, args)
                if got == want:
                    ok[label] += 1
                elif known(want, got):
                    explained[label] += 1
                else:
                    bad.append((label, op, args, want, got))
    if record:
        header = "# op|args...|expected, recorded from System.Decimal (.NET 8); see tools/live_oracle/compare_bits.py\n"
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
