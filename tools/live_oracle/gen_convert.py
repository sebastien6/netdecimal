"""Generates inputs for the differential fuzz of the conversions out of a decimal ("conv|kind|decimal text" per line).

Every value is written once per kind: byte, sbyte, i16, u16, i32, u32, i64, u64 (the explicit casts, which truncate), f64 and f32
(ToDouble, ToSingle) and cvt32 (Convert.ToInt32, which rounds to even). The shapes aim at the limits of each integer type, with a
fraction just below and above them, and at mantissas that need all 96 bits, where the double conversion can round twice.

    gen_convert.py N [SEED] > inputs.txt
"""
import random
import sys

from gen import fmt, operand

KINDS = ["byte", "sbyte", "i16", "u16", "i32", "u32", "i64", "u64", "f64", "f32", "cvt32"]
LIMITS = [2**8, 2**7, 2**15, 2**16, 2**31, 2**32, 2**63, 2**64, 2**53, 2**24, 2**96 - 1]
LIM = 2**96


def value(r: random.Random) -> str:
    """One value of a random shape."""
    k = r.random()
    if k < 0.30:
        return operand(r)
    if k < 0.55:
        # next to a limit of a type: the limit and its neighbours, with a fraction (truncation) and a sign
        base = r.choice(LIMITS) + r.choice([-2, -1, 0, 0, 1, 2])
        s = r.choice([0, 0, 1, 2, 5, 10, 28])
        u = base * 10**s + r.choice([0, 0, 1, 5, 9, 10**s // 2, 10**s - 1]) if s else base
        u = max(0, min(u, LIM - 1))
        return fmt(u, s, r.random() < 0.5)
    if k < 0.70:
        # a full 96-bit mantissa with a scale: the double is (low64 + high * 2^64) / 10^scale, with two roundings
        u = r.getrandbits(96)
        return fmt(u, r.randint(0, 28), r.random() < 0.5)
    if k < 0.80:
        # just above and below a half, an integer, a power of ten
        n = r.randint(0, 10**r.randint(1, 12))
        s = r.randint(1, 10)
        return fmt(n * 10**s + r.choice([5 * 10 ** (s - 1), 5 * 10 ** (s - 1) - 1, 5 * 10 ** (s - 1) + 1, 0]), s, r.random() < 0.5)
    if k < 0.88:
        return r.choice(["0", "-0", "0.0", "-0.0", "0.00", "-0.000", "0.0000000000000000000000000000", "1", "-1", "0.5", "-0.5", "1.5", "-1.5", "2.5", "-2.5"])
    if k < 0.94:
        return fmt(r.getrandbits(r.randint(1, 96)), r.choice([0, 0, 1, 3, 8, 15, 28]), r.random() < 0.5)
    return fmt(10 ** r.randint(0, 28), r.randint(0, 28) if r.random() < 0.5 else 0, r.random() < 0.5)


def main() -> None:
    """Writes the lines for N values."""
    n = int(sys.argv[1])
    r = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    out = []
    for _ in range(n):
        v = value(r)
        out.extend(f"conv|{kind}|{v}" for kind in KINDS)
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
