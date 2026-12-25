"""Doubles for the .NET Core 3.1 comparison, one tagged tree per line for the Newtonsoft.Json oracle.

``python gen_core3.py COUNT SEED > doubles.jsonl``. Half are random doubles, half are the kind that .NET Core 3.0 and 3.1 write with more digits
than later versions: whole numbers from 1e16 to 1e40 with few digits, the powers of two from 2^53 up and their neighbours, and the
doubles whose shortest text is exactly halfway to the next double.
"""

from __future__ import annotations

import json
import math
import random
import struct
import sys


def emit(x: float) -> None:
    if math.isfinite(x):
        print(json.dumps(["f", format(struct.unpack("<Q", struct.pack("<d", x))[0], "016x")]))


def neighbour(x: float, step: int) -> float:
    bits = struct.unpack("<Q", struct.pack("<d", x))[0] + step
    return struct.unpack("<d", struct.pack("<Q", bits))[0]


def main(count: int, seed: int) -> None:
    r = random.Random(seed)  # nosec B311 - seeded test data, not security
    for _ in range(count // 2):
        pick = r.random()
        if pick < 0.4:
            emit(struct.unpack("<d", struct.pack("<Q", r.getrandbits(64)))[0])
        elif pick < 0.8:
            emit(float(f"{r.choice(['', '-'])}{r.randint(1, 10 ** r.randint(1, 17))}e{r.randint(-25, 25)}"))
        else:
            emit(r.uniform(-1e6, 1e6))
    for _ in range(count // 4):
        emit(float(f"{r.choice(['', '-'])}{r.randint(1, 10 ** r.randint(1, 17))}e{r.randint(0, 40)}"))
    for k in range(53, 1000):
        p = 2.0**k
        for x in (p, -p, neighbour(p, -1), neighbour(p, 1)):
            emit(x)
    for _ in range(count // 4):  # the midpoint above a double: its shortest text is a tie
        m, e = math.frexp(r.uniform(1e16, 1e26))
        mantissa = int(m * 2**53)
        emit(float((2 * mantissa + 1) * 2 ** (e - 53 - 1)))


if __name__ == "__main__":
    main(int(sys.argv[1]), int(sys.argv[2]))
