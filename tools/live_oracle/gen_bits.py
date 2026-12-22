"""Generates inputs for the differential fuzz of ``GetBits`` and the bit constructors, three kinds of line:

    bits|d                         decimal.GetBits(d)
    frombits|lo|mid|hi|flags       new decimal(int[] {lo, mid, hi, flags})  (flags valid and not, a scale above 28 among them)
    fromparts|lo|mid|hi|neg|scale  new decimal(lo, mid, hi, isNegative, scale)  (neg is 0 or 1; scale from 0 to 30, and 255)

    gen_bits.py N [SEED] [--no-negative-zero] > inputs.txt

Each prints the four ints of GetBits of the result (or ``ERR:arg`` / ``ERR:range``). ``--no-negative-zero`` leaves out the inputs that make a
negative zero (the parity run, where the known difference of a zero without a sign is not wanted).
"""
import random
import sys

from gen import operand

EDGE = [0, 1, -1, 2, 10, 0x7FFFFFFF, -0x80000000, 0x40000000, -0x40000000, 0xFFFF, 0x10000, 1000000000, -1000000000]
NEGATIVE_ZERO = True


def word(r: random.Random) -> int:
    k = r.random()
    if k < 0.4:
        return r.choice(EDGE)
    if k < 0.7:
        return r.randint(-0x80000000, 0x7FFFFFFF)
    return r.randint(0, 1000)


def flags(r: random.Random) -> int:
    """Valid flags most of the time; otherwise a bit that must be zero, or a scale above 28."""
    k = r.random()
    scale = r.randint(0, 28) if k < 0.6 else r.choice([0, 28, 28, 0, 1, 2])
    value = scale << 16 | (0x80000000 if r.random() < 0.5 else 0)
    if k >= 0.7 and k < 0.85:
        value |= 1 << r.choice([*range(0, 16), *range(24, 31)])  # a reserved bit
    elif k >= 0.85:
        value = (r.randint(29, 255) << 16) | (0x80000000 if r.random() < 0.5 else 0)  # a scale above 28
    elif k >= 0.60:
        value = r.getrandbits(32)  # anything
    return value - (1 << 32) if value >= 1 << 31 else value


def main() -> None:
    global NEGATIVE_ZERO
    if "--no-negative-zero" in sys.argv:
        sys.argv.remove("--no-negative-zero")
        NEGATIVE_ZERO = False
    n = int(sys.argv[1])
    r = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)  # nosec B311 - seeded test data, not security
    out = []
    for _ in range(n):
        v = operand(r) if r.random() < 0.8 else r.choice(["0", "0.00", "0.0000000000000000000000000000", "79228162514264337593543950335", "-79228162514264337593543950335"] + (["-0", "-0.0"] if NEGATIVE_ZERO else []))
        out.append(f"bits|{v}")
        lo, mid, hi, fl = word(r), word(r), word(r), flags(r)
        if not NEGATIVE_ZERO and lo == mid == hi == 0 and fl < 0:
            fl &= 0x7FFFFFFF
        out.append(f"frombits|{lo}|{mid}|{hi}|{fl}")
        lo, mid, hi = word(r), word(r), word(r)
        neg, scale = r.randint(0, 1), r.choice([*range(0, 29), *range(0, 29), 29, 30, 255])
        if not NEGATIVE_ZERO and lo == mid == hi == 0:
            neg = 0
        out.append(f"fromparts|{lo}|{mid}|{hi}|{neg}|{scale}")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
