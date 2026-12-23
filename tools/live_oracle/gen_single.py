"""Generate differential-fuzz inputs for NetDecimal.from_single, the ``(decimal)float`` cast.

Input format:
    froms|<8 hexadecimal digits of the binary32 bits>|||

The distribution targets arbitrary bit patterns, decimal values of 1 to 9 significant digits, mantissas of 7 digits ending in 5 (the
rounding ties), integers, powers of ten and of two with their neighbours, the exponent boundaries (-94 and 96), the subnormals, signed
zero, the infinities and the NaNs.
"""

from __future__ import annotations

import argparse
import math
import random
import struct
import sys
from collections.abc import Callable

MASK32 = (1 << 32) - 1
SIGN_BIT = 1 << 31

SPECIAL_VALUES = (
    0x00000000,  # +0
    0x80000000,  # -0
    0x7F800000,  # +infinity
    0xFF800000,  # -infinity
    0x7FC00000,  # quiet NaN
    0xFFC00001,  # negative quiet NaN
    0x7F800001,  # signaling NaN
)


def bits(value: float) -> int:
    """The binary32 bits of the float nearest to ``value`` (an infinity when it is out of range)."""
    try:
        return struct.unpack("<I", struct.pack("<f", value))[0]
    except OverflowError:
        return 0x7F800000


def neighbours(value: float, rng: random.Random) -> int:
    """The float moved by 0, 1 or 2 units in the last place."""
    return bits(value) + rng.choice((0, 0, 1, -1, 2, -2))


def random_decimal(rng: random.Random) -> int:
    """A random mantissa of 1 to 9 digits and a decimal exponent."""
    digits = rng.randint(1, 9)
    return bits(float(f"{rng.randint(10 ** (digits - 1), 10**digits - 1)}e{rng.randint(-32, 30)}"))


def random_tie_candidate(rng: random.Random) -> int:
    """Seven digits, then a 5: the value is near a tie of the 7-digit rounding."""
    return bits(float(f"{rng.randint(10**6, 10**7 - 1) * 10 + 5}e{rng.randint(-30, 14)}"))


def random_integer(rng: random.Random) -> int:
    """An integer converted to binary32."""
    return bits(float(rng.randint(1, 10 ** rng.randint(1, 30))))


def random_power_of_ten(rng: random.Random) -> int:
    """A power of ten and its neighbours."""
    return neighbours(10.0 ** rng.randint(-30, 30), rng)


def random_power_of_two(rng: random.Random) -> int:
    """A power of two and its neighbours."""
    return neighbours(2.0 ** rng.randint(-100, 100), rng)


def random_exponent_boundary(rng: random.Random) -> int:
    """Values near the upper limit (2**96) and the lower one (2**-94) of the cast."""
    value = rng.choice((2.0**96, 2.0**-94, 2.0**-95)) * rng.choice((0.5, 0.75, 0.99, 1.0, 1.01, 1.5))
    return neighbours(value, rng)


def random_scaled_value(rng: random.Random) -> int:
    """A random fraction times a power of ten."""
    return bits(rng.random() * 10 ** rng.randint(-30, 30))


def random_subnormal(rng: random.Random) -> int:
    """A subnormal float, or zero."""
    return rng.getrandbits(23)


def random_special(rng: random.Random) -> int:
    """A special value."""
    return rng.choice(SPECIAL_VALUES)


def random_binary_scaled(rng: random.Random) -> int:
    """An exact power-of-two scaling of a 24-bit integer."""
    return bits(math.ldexp(rng.randint(1, 2**24 - 1), rng.randint(-140, 50)))


# Each entry holds a probability and its generator.
DISTRIBUTION: tuple[tuple[float, Callable[[random.Random], int]], ...] = (
    (0.10, lambda rng: rng.getrandbits(32)),
    (0.30, random_decimal),
    (0.15, random_tie_candidate),
    (0.10, random_power_of_ten),
    (0.08, random_power_of_two),
    (0.06, random_exponent_boundary),
    (0.05, random_scaled_value),
    (0.03, random_subnormal),
    (0.02, random_special),
    (0.07, random_binary_scaled),
    (0.04, random_integer),
)


def one(rng: random.Random) -> int:
    """One random binary32 input."""
    choice = rng.random()
    for probability, generator in DISTRIBUTION:
        if choice < probability:
            return generator(rng)
        choice -= probability
    raise RuntimeError("Invalid fuzz distribution probabilities.")


def generate(count: int, seed: int) -> list[str]:
    """Deterministic input lines."""
    if count < 0:
        raise ValueError("The number of inputs cannot be negative.")
    rng = random.Random(seed)
    output: list[str] = []
    for _ in range(count):
        value = one(rng)
        if rng.random() < 0.4:
            value ^= SIGN_BIT
        output.append(f"froms|{value & MASK32:08x}|||")
    return output


def main(argv: list[str] | None = None) -> int:
    """Print the generated lines."""
    parser = argparse.ArgumentParser(description="Generate NetDecimal.from_single differential-fuzz inputs.")
    parser.add_argument("count", type=int, help="Number of inputs to generate.")
    parser.add_argument("seed", type=int, help="Random seed.")
    args = parser.parse_args(argv)
    sys.stdout.write("\n".join(generate(args.count, args.seed)) + ("\n" if args.count else ""))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
