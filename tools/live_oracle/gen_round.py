"""Differential-fuzz inputs for ``Math.Round(decimal, decimals, MidpointRounding)`` with the five modes of .NET Core 3.0 and later.

    gen_round.py N [SEED] > inputs.txt

Each line is ``round|<a>||<decimals 0-28>|<even|away|zero|down|up>`` (the format of ``gen.py``); the operands are the awkward ones of ``gen.operand``
and, a third of the time, a value cut to just above, at or just below a midpoint of the digit that is rounded.
"""

import random
import sys

from gen import fmt, operand

MODES = ["even", "away", "zero", "down", "up"]


def main(n: int, seed: int) -> None:
    r = random.Random(seed)  # nosec B311 - seeded test data, not security
    out = []
    for _ in range(n):
        dp = r.randint(0, 28)
        if dp < 28 and r.random() < 0.35:
            # a digit string that ends in a 5 followed by zeros, or by one more digit: the midpoint and its neighbours
            scale = min(28, dp + r.randint(1, 4))
            head = r.randint(0, 10 ** r.randint(1, 20))
            tail = 5 * 10 ** (scale - dp - 1) + r.choice([0, 0, 0, 1, -1])
            u = head * 10 ** (scale - dp) + max(tail, 0)
            a = fmt(min(u, 2**96 - 1), scale, r.random() < 0.5)
        else:
            a = operand(r)
        out.append(f"round|{a}||{dp}|{r.choice(MODES)}")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main(int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 1)
