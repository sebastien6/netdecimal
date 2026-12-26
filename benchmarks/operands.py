"""The operands every benchmark of every language reads: ``benchmarks/operands.txt``, 1,000 lines ``x|y`` (seed 7).

``python benchmarks/operands.py`` writes the file again (it is committed, so the Python, TypeScript and .NET runs read the same bytes).
Business-like numbers: up to 8 integer digits, scale 0 to 6, never zero (so a division never fails).
"""

from __future__ import annotations

import random
from pathlib import Path

FILE = Path(__file__).resolve().parent / "operands.txt"
COUNT = 1000
SEED = 7


def operand(rng: random.Random) -> str:
    """Return a business-like number: up to 8 integer digits, scale 0 to 6."""
    ip, sc = rng.randint(1, 8), rng.randint(0, 6)
    s = str(rng.randint(1, 9)) + "".join(rng.choice("0123456789") for _ in range(ip - 1))
    return s + ("." + "".join(rng.choice("0123456789") for _ in range(sc)) if sc else "")


def generate() -> list[tuple[str, str]]:
    """The pairs of the file, from the seed."""
    rng = random.Random(SEED)  # nosec B311 - seeded benchmark data, not security
    xs = [operand(rng) for _ in range(COUNT)]
    ys = [operand(rng) for _ in range(COUNT)]
    return list(zip(xs, ys, strict=True))


def load(path: Path = FILE) -> tuple[list[str], list[str]]:
    """The two operand lists, as text, from the shared file."""
    pairs = [line.split("|") for line in path.read_text().splitlines() if line]
    return [p[0] for p in pairs], [p[1] for p in pairs]


if __name__ == "__main__":
    FILE.write_text("".join(f"{x}|{y}\n" for x, y in generate()))
    print(f"{COUNT} pairs written to {FILE}")
