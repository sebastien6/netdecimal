"""Generates inputs for the differential fuzz of ``try_parse`` (``decimal.TryParse`` with ``NumberStyles.Number``, invariant culture).

    gen_parse.py N [SEED] [--no-negative-zero] > inputs.txt

Each line is ``tryparse|<hex of the UTF-8 bytes of the text>``, so spaces, ``|``, control characters and non-ASCII text travel safely. About
half of the texts are well formed numbers (signs on either side, white space, commas, ties beyond the 28th decimal, the edges of the range); the
others are those texts with a character inserted, replaced or removed, or built from the pieces that must be refused (an exponent, a
currency symbol, parentheses, digits of other scripts). The oracle prints ``false`` or the four ints of ``GetBits`` of the value.
``--no-negative-zero`` leaves out the texts that give a zero with a sign (the parity run, where that known difference is not wanted).
"""
import random
import sys
from decimal import Decimal, InvalidOperation

from gen import operand

WHITE = [" ", "\t", "\n", "\v", "\f", "\r"]
ODD_WHITE = ["\u00a0", "\u2003", "\x85", "\u3000", "\0", "\x1c", "\x1f", "\u200b"]
JUNK = ["e", "E", "e5", "E+3", "e-2", "$", "€", "(", ")", "_", "'", "٣", "１", "०", "٫", "٬", "−", "‐", "+", "-", "..", ",,", ".", ",", "x", "∞", "NaN", "Infinity"]
EDGES = [
    "0", "00", "0.0", "0.00", "-0", "+0", "79228162514264337593543950335", "79228162514264337593543950336", "79228162514264337593543950335.4",
    "79228162514264337593543950335.5", "7922816251426433759354395033.5", "7922816251426433759354395033.55", "0.0000000000000000000000000001",
    "0.00000000000000000000000000005", "0.00000000000000000000000000015", "0.00000000000000000000000000025", "0.000000000000000000000000000051",
    "0.0000000000000000000000000000500000000000000000000001", "1.00000000000000000000000000005", "9.99999999999999999999999999995",
    "1,000", "1,0,0", "1,,0", ",1", "1,", ".5", "5.", ".", ",", "1.5.5", "1,5.5", "1.5,5", "1 000", "- 1", "1 -", "1-", "-1-", "+-1", "1+",
]


def digits(r: random.Random, lo: int = 1, hi: int = 40) -> str:
    return "".join(r.choice("0123456789") for _ in range(r.randint(lo, hi)))


def commas(r: random.Random, s: str) -> str:
    """Commas between the digits, in groups of three or anywhere."""
    if r.random() < 0.5:
        return ",".join(s[max(0, i - 3):i] for i in range(len(s) % 3 or 3, len(s) + 3, 3)) if len(s) > 3 else s
    return "".join(c + ("," if r.random() < 0.2 else "") for c in s)


def number(r: random.Random) -> str:
    k = r.random()
    if k < 0.25:
        return r.choice(EDGES)
    if k < 0.55:
        body = operand(r).lstrip("-")
        if "e" in body.lower():
            body = digits(r, 1, 20) + "." + digits(r, 0, 32)
    else:
        body = digits(r, 0, 30) + r.choice(["", ".", ".", ".,"]) + digits(r, 0, 32)
    if r.random() < 0.3 and "." not in body[:1]:
        head, _, tail = body.partition(".")
        body = commas(r, head) + ("." + tail if "." in body else "")
    return body


def structured(r: random.Random) -> str:
    body = number(r)
    sign = r.choice(["", "", "-", "+"])
    lead_white = "".join(r.choices(WHITE, k=r.choice([0, 0, 1, 2])))
    trail_white = "".join(r.choices(WHITE, k=r.choice([0, 0, 1, 2])))
    k = r.random()
    if k < 0.5:
        return lead_white + sign + body + trail_white
    if k < 0.75:
        return lead_white + body + r.choice(["", " ", "\t"]) + sign + trail_white
    return lead_white + sign + r.choice(["", " "]) + body + trail_white


def mutate(r: random.Random, s: str) -> str:
    for _ in range(r.choice([1, 1, 2, 3])):
        k = r.random()
        pos = r.randint(0, len(s))
        piece = r.choice(JUNK + ODD_WHITE + WHITE + list("0123456789"))
        if k < 0.5 or not s:
            s = s[:pos] + piece + s[pos:]
        elif k < 0.75:
            s = s[:pos] + piece + s[pos + 1:]
        else:
            s = s[:pos] + s[pos + 1:]
    return s


def text(r: random.Random) -> str:
    s = structured(r)
    k = r.random()
    if k < 0.5:
        return s
    if k < 0.9:
        return mutate(r, s)
    return r.choice(ODD_WHITE) + s if r.random() < 0.5 else s + r.choice(ODD_WHITE) + r.choice(["", "\0", " ", "1"])


def rounds_to_zero(t: str) -> bool:
    """Whether a text with a minus sign reads as a zero (a zero, or a magnitude under half of the last decimal): .NET keeps that sign."""
    if "-" not in t:
        return False
    try:
        return Decimal("".join(c for c in t if c in "0123456789.")) < Decimal("0.0000000000000000000000000001")
    except InvalidOperation:
        return False


def main() -> None:
    drop_negative_zero = "--no-negative-zero" in sys.argv
    if drop_negative_zero:
        sys.argv.remove("--no-negative-zero")
    n = int(sys.argv[1])
    r = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)  # nosec B311 - seeded test data, not security
    out = []
    while len(out) < n:
        t = text(r)
        if drop_negative_zero and rounds_to_zero(t):
            continue
        out.append("tryparse|" + t.encode("utf-8").hex())
    print("\n".join(out))


if __name__ == "__main__":
    main()
