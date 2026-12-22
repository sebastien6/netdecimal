"""Generates inputs for the differential fuzz of the sign, predicate and min/max members ("mem|Name|a|b|c" per line).

Pairs are built to hit the ties, where the returned scale tells which operand was picked: the same value at two scales, opposite
values, a value and a zero. The predicates get integers at every scale (even, odd, a fraction just below), negative zeros included.

    gen_members.py N [SEED] [--no-negative-zero] > inputs.txt

``--no-negative-zero`` leaves the negative zeros out (the parity run, where the known difference of a zero without a sign is not wanted).
"""
import random
import sys

from gen import fmt, operand

UNARY = ["Sign", "IsInteger", "IsNegative", "IsPositive", "IsEvenInteger", "IsOddInteger", "IsCanonical"]
BINARY = ["Min", "Max", "MinMagnitude", "MaxMagnitude", "CopySign"]
LIM = 2**96
NEGATIVE_ZERO = True
ZEROS = ["0", "-0", "0.0", "-0.0", "0.00", "-0.000", "0.0000000000000000000000000000", "-0.0000000000000000000000000000"]


def widen(text: str, r: random.Random) -> str:
    """The same value with trailing zeros added (a larger scale), when the scale allows it."""
    digits = len(text.lstrip("-").replace(".", ""))
    scale = len(text.split(".")[1]) if "." in text else 0
    extra = r.randint(1, 28 - scale) if scale < 28 else 0
    if digits + extra > 29 or extra == 0:
        return text
    return text + ("" if "." in text else ".") + "0" * extra


def integer_like(r: random.Random) -> str:
    """A value that is an integer at some scale, or one just off it."""
    n = r.choice([0, 1, 2, 3, 10, 11, 100, r.randint(0, 10**12), r.randint(0, LIM - 1), LIM - 1, LIM - 2])
    s = r.choice([0, 0, 1, 2, 5, 10, 20, 28])
    scaled = n * 10**s
    if scaled >= LIM:
        scaled = n
        s = 0
    scaled += r.choice([0, 0, 0, 1, -1]) if scaled else 0
    return fmt(max(0, min(scaled, LIM - 1)), s, r.random() < 0.5)


def value(r: random.Random) -> str:
    k = r.random()
    if k < 0.15:
        return r.choice(ZEROS)
    if k < 0.45:
        return integer_like(r)
    return operand(r)


def pair(r: random.Random) -> tuple[str, str]:
    a = value(r)
    k = r.random()
    if k < 0.25:
        return a, widen(a, r)  # the same value, another scale
    if k < 0.40:
        return widen(a, r), a
    if k < 0.55:
        opposite = a[1:] if a.startswith("-") else "-" + a  # opposite values (and -0 for 0)
        return a, a if float(a) == 0 and not NEGATIVE_ZERO else opposite
    if k < 0.65:
        return a, r.choice(ZEROS)
    return a, value(r)


def main() -> None:
    global ZEROS, NEGATIVE_ZERO
    if "--no-negative-zero" in sys.argv:
        sys.argv.remove("--no-negative-zero")
        NEGATIVE_ZERO = False
        ZEROS = [z for z in ZEROS if not z.startswith("-")]
    n = int(sys.argv[1])
    r = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)  # nosec B311 - seeded test data, not security
    out = []
    for _ in range(n):
        a, b = pair(r)
        out.extend(f"mem|{name}|{a}" for name in UNARY)
        out.extend(f"mem|{name}|{a}|{b}" for name in BINARY)
        lo, hi = sorted((b, value(r)), key=lambda t: float(t)) if r.random() < 0.9 else (b, value(r))  # 10%: possibly lo > hi
        out.append(f"mem|Clamp|{a}|{lo}|{hi}")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
