"""Generates inputs for the differential fuzz of ``NetDecimal.from_double`` ("fromd|<16 hex digits of the double>|||" per line).

The shapes aim at the places where the 15-digit conversion is delicate: ties at the 15th digit, exact halves after scaling, the
boundaries of the exponent (-94 and 96), powers of ten and of two with their neighbours, subnormals, NaN and infinities.
"""
import math
import random
import struct
import sys


def bits(x: float) -> int:
    """The 64 bits of a double."""
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def from_bits(b: int) -> float:
    """The double of 64 bits."""
    return struct.unpack("<d", struct.pack("<Q", b & 0xFFFFFFFFFFFFFFFF))[0]


def neighbours(x: float, r: random.Random) -> int:
    """The bits of ``x`` moved by 0 to 2 units in the last place."""
    return bits(x) + r.choice([0, 0, 1, -1, 2, -2])


def one(r: random.Random) -> int:
    """The bits of one random input."""
    k = r.random()
    if k < 0.10:
        return r.getrandbits(64)  # any bit pattern: mostly huge, tiny, NaN
    if k < 0.40:
        digits = r.randint(1, 17)
        mant = r.randint(10 ** (digits - 1), 10**digits - 1)
        return bits(float(f"{mant}e{r.randint(-32, 30)}"))  # a decimal text as a human types it
    if k < 0.52:
        # a tie at the 15th digit: 16 digits ending in 5 (after the scaling the double is near x.5)
        mant = r.randint(10**14, 10**15 - 1) * 10 + 5
        return bits(float(f"{mant}e{r.randint(-30, 14)}"))
    if k < 0.60:
        return bits(r.randint(0, 10**15) + 0.5) if r.random() < 0.5 else bits(r.randint(0, 2**50) / 2 ** r.randint(0, 40))
    if k < 0.70:
        return neighbours(10.0 ** r.randint(-30, 30), r)
    if k < 0.78:
        return neighbours(2.0 ** r.randint(-100, 100), r)
    if k < 0.84:
        return neighbours(2.0**96 * r.choice([0.5, 0.75, 0.99, 1.0, 1.01]), r)
    if k < 0.88:
        return bits(r.random() * 10 ** r.randint(-30, 30))
    if k < 0.91:
        return r.getrandbits(52)  # positive subnormals and the zero
    if k < 0.93:
        return r.choice([0, 1 << 63, 0x7FF0000000000000, 0xFFF0000000000000, 0x7FF8000000000000, 0xFFF8000000000001, 0x7FF0000000000001])
    if k < 0.97:
        return bits(math.ldexp(r.randint(1, 2**53 - 1), r.randint(-140, 50)))
    return bits(float(r.randint(1, 10 ** r.randint(1, 30))))  # integers, converted to a double first


def main() -> None:
    """Writes N lines for the seed."""
    n, seed = int(sys.argv[1]), int(sys.argv[2])
    r = random.Random(seed)
    out = []
    for _ in range(n):
        b = one(r)
        if r.random() < 0.4:
            b |= 1 << 63  # negative
        out.append(f"fromd|{b & 0xFFFFFFFFFFFFFFFF:016x}|||")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
