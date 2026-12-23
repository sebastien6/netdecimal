```python
"""Generate differential-fuzz inputs for NetDecimal.from_double.

Input format:
    fromd|<16 hexadecimal digits representing the binary64 bits>|||

The distribution targets:
    - Arbitrary IEEE-754 bit patterns.
    - Decimal values with 1–17 significant digits.
    - Decimal mantissas ending in 5.
    - Exact binary fractions and half-integers.
    - Powers of ten and their neighbours.
    - Powers of two and their neighbours.
    - The decimal exponent boundaries (-94 and 96).
    - Subnormal values, signed zero, infinities and NaNs.
"""

from __future__ import annotations

import argparse
import math
import random
import struct
import sys
from collections.abc import Callable


MASK64 = (1 << 64) - 1
SIGN_BIT = 1 << 63
FRACTION_MASK = (1 << 52) - 1

SPECIAL_VALUES = (
    0x0000000000000000,  # +0
    0x8000000000000000,  # -0
    0x7FF0000000000000,  # +infinity
    0xFFF0000000000000,  # -infinity
    0x7FF8000000000000,  # quiet NaN
    0xFFF8000000000001,  # negative quiet NaN
    0x7FF0000000000001,  # signaling NaN
)


def bits(value: float) -> int:
    """Return the IEEE-754 binary64 representation of a float."""
    return struct.unpack("<Q", struct.pack("<d", value))[0]


def from_bits(value: int) -> float:
    """Interpret a 64-bit integer as an IEEE-754 binary64 value."""
    return struct.unpack("<d", struct.pack("<Q", value & MASK64))[0]


def neighbours(value: float, rng: random.Random) -> int:
    """Return a float moved by 0, ±1 or ±2 ULPs."""
    offset = rng.choice((0, 0, 1, -1, 2, -2))
    return bits(value) + offset


def random_decimal(rng: random.Random) -> int:
    """Generate a decimal value from a randomly chosen mantissa and exponent."""
    digits = rng.randint(1, 17)
    mantissa = rng.randint(10 ** (digits - 1), 10**digits - 1)
    exponent = rng.randint(-32, 30)
    return bits(float(f"{mantissa}e{exponent}"))


def random_tie_candidate(rng: random.Random) -> int:
    """Generate decimal values with a mantissa ending in 5."""
    mantissa = rng.randint(10**14, 10**15 - 1) * 10 + 5
    exponent = rng.randint(-30, 14)
    return bits(float(f"{mantissa}e{exponent}"))


def random_half_or_fraction(rng: random.Random) -> int:
    """Generate half-integers or binary fractions."""
    if rng.random() < 0.5:
        return bits(rng.randint(0, 10**15) + 0.5)

    numerator = rng.randint(0, 2**50)
    denominator_power = rng.randint(0, 40)

    return bits(numerator / (2**denominator_power))


def random_power_of_ten(rng: random.Random) -> int:
    """Generate powers of ten and nearby representable values."""
    return neighbours(10.0 ** rng.randint(-30, 30), rng)


def random_power_of_two(rng: random.Random) -> int:
    """Generate powers of two and nearby representable values."""
    return neighbours(2.0 ** rng.randint(-100, 100), rng)


def random_exponent_boundary(rng: random.Random) -> int:
    """Generate values near the upper decimal exponent boundary."""
    value = 2.0**96 * rng.choice((0.5, 0.75, 0.99, 1.0, 1.01))
    return neighbours(value, rng)


def random_scaled_value(rng: random.Random) -> int:
    """Generate a random fraction with a decimal exponent."""
    return bits(rng.random() * 10 ** rng.randint(-30, 30))


def random_subnormal(rng: random.Random) -> int:
    """Generate positive subnormal values and zero."""
    return rng.getrandbits(52)


def random_special(rng: random.Random) -> int:
    """Choose an IEEE-754 special value."""
    return rng.choice(SPECIAL_VALUES)


def random_binary_scaled(rng: random.Random) -> int:
    """Generate values through exact powers-of-two scaling."""
    mantissa = rng.randint(1, 2**53 - 1)
    exponent = rng.randint(-140, 50)
    return bits(math.ldexp(mantissa, exponent))


def random_integer(rng: random.Random) -> int:
    """Generate an integer converted to binary64."""
    return bits(float(rng.randint(1, 10 ** rng.randint(1, 30))))


# Each entry contains a probability threshold and its generator.
DISTRIBUTION: tuple[
    tuple[float, Callable[[random.Random], int]], ...
] = (
    (0.10, lambda rng: rng.getrandbits(64)),
    (0.30, random_decimal),
    (0.12, random_tie_candidate),
    (0.08, random_half_or_fraction),
    (0.10, random_power_of_ten),
    (0.08, random_power_of_two),
    (0.06, random_exponent_boundary),
    (0.04, random_scaled_value),
    (0.03, random_subnormal),
    (0.02, random_special),
    (0.04, random_binary_scaled),
    (0.03, random_integer),
)


def one(rng: random.Random) -> int:
    """Generate one random binary64 input."""
    choice = rng.random()

    for probability, generator in DISTRIBUTION:
        if choice < probability:
            return generator(rng)

        choice -= probability

    raise RuntimeError("Invalid fuzz distribution probabilities.")


def generate(count: int, seed: int) -> list[str]:
    """Generate deterministic differential-fuzz input lines."""
    if count < 0:
        raise ValueError("The number of inputs cannot be negative.")

    rng = random.Random(seed)
    output: list[str] = []

    for _ in range(count):
        value = one(rng)

        if rng.random() < 0.4:
            value ^= SIGN_BIT

        output.append(f"fromd|{value & MASK64:016x}|||")

    return output


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Generate NetDecimal.from_double differential-fuzz inputs."
    )
    parser.add_argument("count", type=int, help="Number of inputs to generate.")
    parser.add_argument("seed", type=int, help="Random seed.")

    args = parser.parse_args()

    lines = generate(args.count, args.seed)
    sys.stdout.write("\n".join(lines))

    if lines:
        sys.stdout.write("\n")


if __name__ == "__main__":
    main()
```
