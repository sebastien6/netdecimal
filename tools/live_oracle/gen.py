"""Generates differential-fuzz inputs ("op|a|b|dp|mode" per line) aimed at the places where decimal implementations disagree."""
import random
import sys

LIM = 2**96
EDGE_INTS = [0, 1, 2, 5, 9, 10, 99, 100, 10**9, 10**18, 10**19, 10**28, LIM - 1, LIM - 2, LIM // 2, LIM // 10, LIM // 10 + 1, 2**64, 2**64 - 1, 2**63]


def fmt(u: int, s: int, neg: bool) -> str:
    """Text for the magnitude ``u`` with ``s`` decimals."""
    d = str(u)
    if s:
        d = d.rjust(s + 1, "0")
        d = d[:-s] + "." + d[-s:]
    return ("-" if neg and u else "") + d


def operand(r: random.Random) -> str:
    """One operand of a random shape."""
    k = r.random()
    s = r.choice([0, 0, 1, 2, 3, 6, 10, 14, 20, 27, 28, r.randint(0, 28)])
    neg = r.random() < 0.3
    if k < 0.20:
        u = r.choice(EDGE_INTS) + r.choice([0, 0, 1, -1]) * (1 if r.random() < 0.3 else 0)
        u = max(0, min(u, LIM - 1))
    elif k < 0.35:
        u = 0  # zeros with every scale: where the scale rules are least obvious
    elif k < 0.50:
        u = r.randint(1, 10**r.randint(1, 5))
    elif k < 0.65:
        u = r.randint(1, LIM - 1)
    elif k < 0.75:
        u = (r.randint(1, 10**r.randint(1, 20)) * 10 + 5) * 10 ** r.randint(0, 3)  # ties: ...5 at a random place
        u = min(u, LIM - 1)
    elif k < 0.85:
        u = 10 ** r.randint(0, 28) * r.choice([1, 1, 2, 5])
        u = min(u, LIM - 1)
    else:
        u = r.randint(1, 10**r.randint(6, 28))
        u = min(u, LIM - 1)
    return fmt(u, s, neg)


def main(n: int, seed: int) -> None:
    """Write ``n`` lines of inputs to stdout."""
    r = random.Random(seed)
    out = []
    for _ in range(n):
        k = r.random()
        a, b = operand(r), operand(r)
        if k < 0.17:
            out.append(f"add|{a}|{b}||")
        elif k < 0.33:
            out.append(f"sub|{a}|{b}||")
        elif k < 0.55:
            out.append(f"mul|{a}|{b}||")
        elif k < 0.75:
            out.append(f"div|{a}|{b}||")
        elif k < 0.85:
            out.append(f"rem|{a}|{b}||")
        elif k < 0.93:
            out.append(f"round|{a}||{r.randint(0, 28)}|{r.choice(['even', 'away'])}")
        elif k < 0.96:
            out.append(f"{r.choice(['trunc', 'floor', 'ceil'])}|{a}|||")
        else:
            t = a + r.choice(["", "", "e3", "E-2", "0000000000000000000000000000001"])  # parse: long decimals, exponents
            out.append(f"parse|{t}|||")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main(int(sys.argv[1]), int(sys.argv[2]))
