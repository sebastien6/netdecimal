"""Random tagged trees, one JSON line each, for the Newtonsoft.Json oracle. ``python gen.py COUNT SEED > trees.jsonl``."""

from __future__ import annotations

import json
import random
import struct
import sys

MAXV = 2**96 - 1
CHARS = [*range(0, 0x80), 0x85, 0xA0, 0xE9, 0x2028, 0x2029, 0x20AC, 0xFFFD, 0xD800, 0xDBFF, 0xDC00, 0xDFFF, 0xD83D, 0xDE00]
DOUBLES = [
    0.0,
    -0.0,
    1.0,
    1e14,
    1e15,
    1e16,
    1e17,
    1e18,
    1e22,
    1e-4,
    1e-5,
    5e-324,
    1.7976931348623157e308,
    float("nan"),
    float("inf"),
    float("-inf"),
]


def units(r: random.Random) -> list[int]:
    return [r.choice(CHARS) for _ in range(r.choice([0, 1, 3, 8, 20]))]


def double(r: random.Random) -> float:
    pick = r.random()
    if pick < 0.2:
        return r.choice(DOUBLES)
    if pick < 0.3:  # exact ties of the 17th digit: integers of 16 digits plus a quarter
        return r.choice([1, -1]) * (r.randrange(10**15, 2**51) + r.choice([0.25, 0.75]))
    if pick < 0.6:
        return struct.unpack("<d", struct.pack("<Q", r.getrandbits(64)))[0]
    return float(f"{r.choice(['', '-'])}{r.randint(1, 10 ** r.randint(1, 17))}e{r.randint(-25, 25)}")


def decimal(r: random.Random) -> str:
    m = min(r.choice([0, 1, 10, 100, r.getrandbits(r.randint(1, 96))]), MAXV)
    s = r.choice([0, 0, 1, 2, r.randint(0, 28)])
    d = str(m).rjust(s + 1, "0")
    sign = "-" if m and r.random() < 0.5 else ""
    return sign + (d[: len(d) - s] + "." + d[-s:] if s else d)


def leaf(r: random.Random) -> list:
    k = r.randrange(8)
    if k == 0:
        return ["n"] if r.random() < 0.5 else ["b", r.random() < 0.5]
    if k == 1:
        return ["i", str(r.choice([1, -1]) * r.getrandbits(r.choice([1, 8, 31, 53, 63, 64, 96, 200])))]
    if k == 2:
        return ["f", f"{struct.unpack('<Q', struct.pack('<d', double(r)))[0]:016x}"]
    if k in (3, 4):
        return ["d", decimal(r)]
    if k == 5:
        return ["s", units(r)]
    y, mo, d = r.randint(2, 9998), r.randint(1, 12), r.randint(1, 28)
    if k == 6:
        return ["day", y, mo, d]
    ticks = r.choice([0, r.randrange(1_000_000) * 10, 1_200_000])  # microsecond steps: Python has no finer unit
    off = r.choice([None, 0, 60, -330, 345, 840, -720])
    return ["t", y, mo, d, r.randrange(24), r.randrange(60), r.randrange(60), ticks, off]


def tree(r: random.Random, depth: int) -> list:
    if depth < 3 and r.random() < (0.9 if depth == 0 else 0.25):
        if r.random() < 0.5:
            return ["a", [tree(r, depth + 1) for _ in range(r.randrange(5))]]
        pairs: dict[str, list] = {}
        for _ in range(r.randrange(5)):
            k = units(r) if r.random() < 0.5 else [ord(c) for c in r.choice(["Id", "2", "10", "__proto__", "name", "0"])]
            key = bytes(b for u in k for b in u.to_bytes(2, "little")).decode("utf-16-le", "replace")
            pairs[key] = [[ord(c) for c in key] if all(ord(c) < 0x10000 for c in key) else k, tree(r, depth + 1)]
        return ["o", list(pairs.values())]
    return leaf(r)


def doubles(r: random.Random) -> list:
    """An array of 100 doubles and nothing else (``python gen.py COUNT SEED doubles``)."""
    return ["a", [["f", f"{struct.unpack('<Q', struct.pack('<d', double(r)))[0]:016x}"] for _ in range(100)]]


if __name__ == "__main__":
    rng = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    only_doubles = len(sys.argv) > 3 and sys.argv[3] == "doubles"
    for _ in range(int(sys.argv[1]) if len(sys.argv) > 1 else 100_000):
        print(json.dumps(doubles(rng) if only_doubles else tree(rng, 0), separators=(",", ":")))
