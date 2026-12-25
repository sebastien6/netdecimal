"""Generates inputs for the differential fuzz of ``parse`` with any ``NumberStyles`` and one of the cultures of the table.

    gen_styles.py N [SEED] [--invariant-only] [--no-negative-zero] > inputs.txt

Each line is ``parsex|<hex of the UTF-8 text>|<styles>|<culture>``. The styles are the named composites (Integer, Number, Float, Currency, Any,
None), random combinations of the nine flags and, now and then, flags a decimal refuses (the hexadecimal specifier, an unknown bit). The texts
are numbers written with the separators of the culture (and sometimes of another one), with signs, parentheses, currency symbols, white space
and exponents placed before, after or in the middle, then damaged now and then. The oracle prints the four ints of ``GetBits`` or ``ERR:...``.
``--invariant-only``: the invariant culture only (.NET Core 3.1 cannot load the ICU of this machine). ``--no-negative-zero``: leave out the
texts that give a zero with a sign (the parity run, where that known difference is not wanted).
"""

import random
import sys

from gen_parse import JUNK, ODD_WHITE, WHITE, mutate, number, rounds_to_zero

# name -> (currency symbol, decimal separator, group separator), as ICU 74 (CLDR 44) writes them
CULTURES = {
    "": ("\u00a4", ".", ","),
    "en-US": ("$", ".", ","),
    "en-GB": ("\u00a3", ".", ","),
    "fr-FR": ("\u20ac", ",", "\u202f"),
    "de-DE": ("\u20ac", ",", "."),
    "es-ES": ("\u20ac", ",", "."),
    "it-IT": ("\u20ac", ",", "."),
    "pt-BR": ("R$", ",", "."),
    "ja-JP": ("\uffe5", ".", ","),
}
FLAGS = [0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100]
NAMED = [0, 0x7, 0x6F, 0xA7, 0x17F, 0x1FF]
SYMBOLS = ["$", "\u00a3", "\u20ac", "R$", "\uffe5", "\u00a4", "Fr", "kr", "\u00a0", "\u202f"]


def styles(r: random.Random) -> int:
    k = r.random()
    if k < 0.35:
        return r.choice(NAMED)
    if k < 0.97:
        return sum(f for f in FLAGS if r.random() < 0.5)
    return r.choice([0x200, 0x201, 0x1FF | 0x200, 0x400, 0x8000, 0x7FFFFFFF])


def localise(r: random.Random, body: str, dec: str, grp: str) -> str:
    """The digits of ``number`` written with the separators of a culture (mostly; sometimes left invariant or swapped)."""
    k = r.random()
    if k < 0.1:
        return body  # the invariant separators in a culture that does not use them
    if k < 0.15:
        dec, grp = grp, dec
    return body.replace(".", "\x01").replace(",", grp).replace("\x01", dec)


def text(r: random.Random, culture: str, flags: int) -> str:
    """A number for ``flags``: each element is mostly written when the flags allow it and mostly left out when they do not."""
    symbol, dec, grp = CULTURES[culture]

    def use(flag: int) -> bool:
        return r.random() < (0.85 if flags & flag else 0.15)

    body = number(r)
    if not use(0x20):  # decimal point
        body = body.replace(".", "")
    if not use(0x40):  # group separators
        body = body.replace(",", "")
    body = localise(r, body, dec, grp)
    if use(0x80) and r.random() < 0.5:
        body += r.choice(["e", "E"]) + r.choice(["", "+", "-"]) + str(r.choice([0, 1, 5, 12, 27, 28, 29, 30, 40, 400, 1001, 99999]))
    space = lambda: "".join(r.choices(WHITE, k=r.choice([0, 0, 1, 2])))  # noqa: E731
    lead = space() if use(0x1) else ""
    trail = space() if use(0x2) else ""
    cur = (symbol if r.random() < 0.8 else r.choice(SYMBOLS)) if use(0x100) and r.random() < 0.6 else ""
    sign = r.choice(["-", "+"]) if r.random() < 0.5 else ""
    paren = use(0x10) and r.random() < 0.3
    k = r.random()
    if paren:
        return lead + "(" + cur + body + cur[:0] + ")" + trail if k < 0.5 else lead + "(" + body + cur + ")" + trail
    if k < 0.4:  # sign and currency before the number
        return lead + (sign if use(0x4) else "") + space() + cur + space() + body + trail
    if k < 0.6:  # currency first, then the sign ("-Kr 1231.47" is legal in .NET, "- 1231.47" is not)
        return lead + cur + space() + (sign if use(0x4) else "") + body + trail
    if k < 0.85:  # sign and currency after
        return lead + body + space() + (sign if use(0x8) else "") + space() + cur + trail
    return lead + body + space() + cur + space() + (sign if use(0x8) else "") + trail


def main() -> None:
    drop_negative_zero = "--no-negative-zero" in sys.argv
    invariant_only = "--invariant-only" in sys.argv
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    n = int(args[0])
    r = random.Random(int(args[1]) if len(args) > 1 else 1)  # nosec B311 - seeded test data, not security
    names = [""] if invariant_only else list(CULTURES)
    out = []
    while len(out) < n:
        culture = r.choice(names)
        s = styles(r)
        t = text(r, culture, s)
        k = r.random()
        if k < 0.2:
            t = mutate(r, t)
        elif k < 0.25:
            t += r.choice(ODD_WHITE + JUNK)
        if drop_negative_zero and rounds_to_zero(t):
            continue
        out.append(f"parsex|{t.encode('utf-8').hex()}|{s}|{culture}")
    print("\n".join(out))


if __name__ == "__main__":
    main()
