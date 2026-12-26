"""Differential-fuzz inputs for ``decimal.ToString(format, culture)``.

    gen_format.py N [SEED] [--invariant-only] [--no-negative-zero] > inputs.txt

Each line is ``fmt|<decimal text>|<hex of the UTF-8 format>|<culture>``; the oracle answers with the hex of the UTF-8 text, or ``ERR:Format``.
The decimals are the awkward ones of ``gen.operand`` plus zeros of every scale and values that round up through all the nines; the formats are
standard ones (every letter, with and without a precision), and custom ones made of the pieces of .NET's custom format strings (digit places,
group and decimal separators, ``%`` and ``‰``, exponents, sections, quotes, escapes), now and then damaged. ``--invariant-only``: the invariant
culture only (.NET Core 3.1 cannot load the ICU of this machine). ``--no-negative-zero``: unused (a decimal formats ``-0`` as ``0``); kept so that
every generator takes the same flags.
"""

import random
import sys

from gen import fmt, operand

CULTURES = ["", "en-US", "en-GB", "fr-FR", "de-DE", "es-ES", "it-IT", "pt-BR", "ja-JP"]
LETTERS = "CEFGNPR"
TOKENS = ["0", "0", "0", "#", "#", "#", ",", ".", ".", "%", "\u2030", "E+0", "E-0", "e0", "E+00", "E0", ";", ";", "'x'", '"ab"', "\\#", "\\0", " ", "-", "+", "(", ")", "$", "\u20ac", "a", "00", "##", ",0", "0,", ".0", ".#"]


def decimal(r: random.Random) -> str:
    k = r.random()
    if k < 0.12:
        return fmt(0, r.randint(0, 28), False)
    if k < 0.22:  # all nines: a carry runs through every digit
        n = r.randint(1, 28)
        return fmt(int("9" * n), r.randint(0, min(n, 28)), r.random() < 0.5)
    if k < 0.30:  # a value whose rounding lands on a power of ten, or on a half
        n = r.randint(1, 20)
        return fmt(int("9" * n + r.choice(["5", "49", "5", "50"])), min(28, n + 1), r.random() < 0.5)
    return operand(r)


def standard(r: random.Random) -> str:
    letter = r.choice(LETTERS) if r.random() < 0.93 else r.choice("DXBdxbZ")
    if r.random() < 0.5:
        letter = letter.lower()
    k = r.random()
    if k < 0.35:
        return letter
    if k < 0.9:
        return f"{letter}{r.randint(0, 30)}"
    if k < 0.97:
        return f"{letter}{r.choice([99, 100, 150, 999, 0o12])}"
    return f"{letter}{r.choice(['x', ' 1', '1 ', '1x', '-1', '+1', '00', '007'])}"


def custom(r: random.Random) -> str:
    out = "".join(r.choice(TOKENS) for _ in range(r.randint(1, 9)))
    if r.random() < 0.1:
        out = out.replace(r.choice(out), r.choice("0#,.;'\"\\E%"), 1)
    return out or "0"


def main(n: int, seed: int, invariant_only: bool) -> None:
    r = random.Random(seed)  # nosec B311 - seeded test data, not security
    cultures = CULTURES[:1] if invariant_only else CULTURES
    out = []
    for _ in range(n):
        k = r.random()
        f = "" if k < 0.02 else standard(r) if k < 0.5 else custom(r)
        out.append(f"fmt|{decimal(r)}|{f.encode('utf-8').hex()}|{r.choice(cultures)}")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main(int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 and not sys.argv[2].startswith("--") else 1, "--invariant-only" in sys.argv)
