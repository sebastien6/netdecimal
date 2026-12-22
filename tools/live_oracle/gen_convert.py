
"""Generate inputs for differential fuzzing of decimal conversions.

Output format:
    conv|kind|decimal-text

Each generated decimal value is tested against every conversion kind:
    byte, sbyte, i16, u16, i32, u32, i64, u64,
    f64, f32, cvt32.

Conversion semantics:
- Integer casts truncate towards zero.
- f64: Decimal.ToDouble.
- f32: Decimal.ToSingle.
- cvt32: Convert.ToInt32 (round to nearest, ties to even).

The distributions target:
- Integer type boundaries and their neighbours.
- Fractional values around integer boundaries.
- Full 96-bit decimal mantissas.
- Binary floating-point precision boundaries.
- Midpoint rounding cases.
- Zero, signed zero and simple decimal values.

Usage:
    python gen_convert.py N
    python gen_convert.py N SEED
    python gen_convert.py N --seed SEED

Output can be redirected:
    python gen_convert.py 100000 42 > inputs.txt
"""

from __future__ import annotations

import argparse
import random
import sys
from collections.abc import Iterator, Sequence

from gen import fmt, operand


# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

KINDS: tuple[str, ...] = (
    "byte",
    "sbyte",
    "i16",
    "u16",
    "i32",
    "u32",
    "i64",
    "u64",
    "f64",
    "f32",
    "cvt32",
)

LIMITS: tuple[int, ...] = (
    2**8,
    2**7,
    2**15,
    2**16,
    2**31,
    2**32,
    2**63,
    2**64,
    2**53,
    2**24,
    2**96 - 1,
)

MAX_MANTISSA = 2**96 - 1
MAX_SCALE = 28

DEFAULT_SEED = 1

SCALE_CHOICES: tuple[int, ...] = (0, 0, 1, 2, 5, 10, 28)
BOUNDARY_FRACTIONS: tuple[int, ...] = (
    0, 0, 1, 5, 9,
)
ZERO_AND_SIMPLE_VALUES: tuple[str, ...] = (
    "0",
    "-0",
    "0.0",
    "-0.0",
    "0.00",
    "-0.000",
    "0.0000000000000000000000000000",
    "1",
    "-1",
    "0.5",
    "-0.5",
    "1.5",
    "-1.5",
    "2.5",
    "-2.5",
)

# Distribution thresholds.
#
# Keep these stable when comparing fuzzing runs across generator versions.
P_OPERAND = 0.30
P_BOUNDARY = 0.55
P_FULL_MANTISSA = 0.70
P_MIDPOINT = 0.80
P_SIMPLE = 0.88
P_RANDOM_MANTISSA = 0.94


# ---------------------------------------------------------------------------
# Value generation
# ---------------------------------------------------------------------------

def _operand_value(rng: random.Random) -> str:
    """Generate an operand using the shared generator."""

    return operand(rng)


def _boundary_value(rng: random.Random) -> str:
    """Generate a value around an integer or floating-point boundary."""

    base = rng.choice(LIMITS) + rng.choice((-2, -1, 0, 0, 1, 2))
    scale = rng.choice(SCALE_CHOICES)

    if scale:
        fraction = rng.choice(
            BOUNDARY_FRACTIONS + (10**scale // 2, 10**scale - 1)
        )
        mantissa = base * 10**scale + fraction
    else:
        mantissa = base

    # Decimal mantissas are unsigned; the sign is applied separately.
    mantissa = max(0, min(mantissa, MAX_MANTISSA))

    return fmt(mantissa, scale, rng.random() < 0.5)


def _full_mantissa_value(rng: random.Random) -> str:
    """Generate a full-width 96-bit mantissa."""

    mantissa = rng.getrandbits(96)
    scale = rng.randint(0, MAX_SCALE)

    return fmt(mantissa, scale, rng.random() < 0.5)


def _midpoint_value(rng: random.Random) -> str:
    """Generate values immediately below, at and above rounding midpoints."""

    n = rng.randint(0, 10 ** rng.randint(1, 12))
    scale = rng.randint(1, 10)

    midpoint = 5 * 10 ** (scale - 1)

    mantissa = (
        n * 10**scale
        + rng.choice(
            (
                midpoint,
                midpoint - 1,
                midpoint + 1,
                0,
            )
        )
    )

    return fmt(mantissa, scale, rng.random() < 0.5)


def _simple_value(rng: random.Random) -> str:
    """Generate zero, signed zero and simple decimal values."""

    return rng.choice(ZERO_AND_SIMPLE_VALUES)


def _random_mantissa_value(rng: random.Random) -> str:
    """Generate a random mantissa and a selected decimal scale."""

    mantissa = rng.getrandbits(rng.randint(1, 96))
    scale = rng.choice((0, 0, 1, 3, 8, 15, 28))

    return fmt(mantissa, scale, rng.random() < 0.5)


def _power_of_ten_value(rng: random.Random) -> str:
    """Generate powers of ten with optional decimal scaling."""

    exponent = rng.randint(0, MAX_SCALE)
    mantissa = 10**exponent

    scale = rng.randint(0, MAX_SCALE) if rng.random() < 0.5 else 0

    return fmt(mantissa, scale, rng.random() < 0.5)


def value(rng: random.Random) -> str:
    """Generate one decimal value using the configured distribution."""

    probability = rng.random()

    if probability < P_OPERAND:
        return _operand_value(rng)

    if probability < P_BOUNDARY:
        return _boundary_value(rng)

    if probability < P_FULL_MANTISSA:
        return _full_mantissa_value(rng)

    if probability < P_MIDPOINT:
        return _midpoint_value(rng)

    if probability < P_SIMPLE:
        return _simple_value(rng)

    if probability < P_RANDOM_MANTISSA:
        return _random_mantissa_value(rng)

    return _power_of_ten_value(rng)


# ---------------------------------------------------------------------------
# Input generation
# ---------------------------------------------------------------------------

def generate_values(
    count: int,
    rng: random.Random,
) -> Iterator[str]:
    """Yield exactly count decimal values."""

    for _ in range(count):
        yield value(rng)


def generate_lines(
    count: int,
    rng: random.Random,
    kinds: Sequence[str] = KINDS,
) -> Iterator[str]:
    """Yield differential-fuzz input lines.

    Every generated decimal value is emitted once per conversion kind.
    """

    for decimal_text in generate_values(count, rng):
        for kind in kinds:
            yield f"conv|{kind}|{decimal_text}\n"


# ---------------------------------------------------------------------------
# Command-line interface
# ---------------------------------------------------------------------------

def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    """Parse command-line arguments."""

    parser = argparse.ArgumentParser(
        description="Generate differential decimal conversion fuzz inputs."
    )

    parser.add_argument(
        "count",
        type=int,
        help="Number of decimal values to generate.",
    )

    parser.add_argument(
        "legacy_seed",
        nargs="?",
        type=int,
        help=argparse.SUPPRESS,
    )

    parser.add_argument(
        "--seed",
        type=int,
        default=None,
        help=f"Random seed (default: {DEFAULT_SEED}).",
    )

    args = parser.parse_args(argv)

    if args.count < 0:
        parser.error("count must be non-negative")

    if args.seed is not None and args.legacy_seed is not None:
        parser.error("specify the seed either positionally or with --seed")

    if args.seed is None:
        args.seed = (
            args.legacy_seed
            if args.legacy_seed is not None
            else DEFAULT_SEED
        )

    return args


def main(argv: Sequence[str] | None = None) -> None:
    """Generate and stream differential-fuzz input to stdout."""

    args = parse_args(argv)

    # B311: Mersenne Twister is intentional here.
    # This generator creates reproducible test data, not security tokens.
    rng = random.Random(args.seed)  # nosec B311

    sys.stdout.writelines(
        generate_lines(args.count, rng)
    )


if __name__ == "__main__":
    main()
