"""Compares the sign, predicate and min/max members (Rust and pure Python) with the output of the oracle, for the inputs of ``gen_members.py``.

    compare_members.py inputs.txt expected.txt [--show N] [--record vectors.txt.gz]
Each input line is ``mem|Name|a[|b[|c]]``; each expected line is a decimal, ``true``/``false``, an integer, ``ERR:arg`` (``Clamp`` with
low above high) or ``ERR:missing`` (the runtime does not have the member: .NET 7 added most of them; those lines are skipped).

One known difference is counted apart and does not fail the run: .NET keeps the sign of a zero (``-0m``) and this library does not, so
``IsNegative(-0)`` is ``true`` there, ``IsPositive(-0)`` is ``false`` there, ``CopySign(x, -0)`` copies a minus, and the tie rule of
``MinMagnitude`` / ``MaxMagnitude`` (``x`` wins when it is negative) sees ``-0`` as negative. The run recognises it by
a negative zero among the operands that the answer depends on.
"""
import gzip
import re
import sys
from collections import Counter

from netdecimal import BACKEND, NetDecimal, NetDecimalPy

NAMES = {
    "Sign": "sign", "IsInteger": "is_integer", "IsNegative": "is_negative", "IsPositive": "is_positive",
    "IsEvenInteger": "is_even_integer", "IsOddInteger": "is_odd_integer", "IsCanonical": "is_canonical",
}  # fmt: skip
STATIC = {"Min": "min", "Max": "max", "MinMagnitude": "min_magnitude", "MaxMagnitude": "max_magnitude"}
NEGATIVE_ZERO = re.compile(r"^-0(\.0+)?$")


def answer(cls: type, name: str, args: list[str]) -> str:
    """The answer of a class in the format of the oracle."""
    try:
        if name in NAMES:
            r = getattr(cls(args[0]), NAMES[name])()
        elif name in STATIC:
            r = getattr(cls, STATIC[name])(*args)
        elif name == "CopySign":
            r = cls(args[0]).copy_sign(args[1])
        elif name == "Clamp":
            r = cls(args[0]).clamp(args[1], args[2])
        else:
            raise ValueError(name)
    except ValueError:
        return "ERR:arg"
    if isinstance(r, bool):
        return "true" if r else "false"
    return str(r)


def known(name: str, args: list[str]) -> bool:
    """Whether a negative zero among the operands explains a mismatch."""
    relevant = args[:1] if name in ("IsNegative", "IsPositive", "MinMagnitude", "MaxMagnitude") else args[1:2] if name == "CopySign" else []
    return any(NEGATIVE_ZERO.match(a) for a in relevant)


def main() -> None:
    inp, exp = sys.argv[1], sys.argv[2]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 10
    record = sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
    ok, explained, skipped, bad, kept, n = Counter(), Counter(), 0, [], [], -1
    with open(inp) as i, open(exp) as e:
        for n, (line, want) in enumerate(zip(i, e, strict=True)):
            _, name, *args = line.rstrip("\n").split("|")
            want = want.rstrip("\n")
            if want == "ERR:missing":
                skipped += 1
                continue
            if answer(NetDecimalPy, name, args) == want:
                kept.append(f"{name}|{'|'.join(args)}|{want}")
            for label, cls in (("rust", NetDecimal), ("python", NetDecimalPy)):
                got = answer(cls, name, args)
                if got == want:
                    ok[label] += 1
                elif known(name, args):
                    explained[label] += 1
                else:
                    bad.append((label, name, args, want, got))
    if record:
        header = "# Name|args...|expected, recorded from System.Decimal (.NET 8); see tools/live_oracle/compare_members.py\n"
        with open(record, "wb") as out:
            out.write(gzip.compress((header + "\n".join(kept) + "\n").encode(), mtime=0))
        print(f"recorded {len(kept)} cases in {record}")
    print(f"backend {BACKEND}; {n + 1} cases, {skipped} skipped (member missing on that runtime)")
    for label in ("rust", "python"):
        print(f"  {label:7} identical {ok[label]:>9}  known differences (negative zero) {explained[label]:>5}  different {sum(1 for b in bad if b[0] == label)}")
    for b in bad[:show]:
        print("  DIFF", *b)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
