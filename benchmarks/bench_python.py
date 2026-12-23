"""Python-level benchmark: python Decimal vs the pure-Python NetDecimal vs the Rust NetDecimal (same operands, ns per operation).

Run with ``make bench-python``. Reference .NET 11 on the same laptop: add 9 ns, mul 14 ns, div 81 ns, round 14 ns.
"""

import random
import time
from decimal import Decimal, getcontext

import netdecimal
from netdecimal import NetDecimal, NetDecimalPy

N, REPS = 1000, 100
DOTNET_NS = {"add": 9, "mul": 14, "div": 81, "round2": 14}


def operand() -> str:
    """Return a business-like number: up to 8 integer digits, scale 0 to 6."""
    ip, sc = random.randint(1, 8), random.randint(0, 6)
    s = str(random.randint(1, 9)) + "".join(random.choice("0123456789") for _ in range(ip - 1))
    return s + ("." + "".join(random.choice("0123456789") for _ in range(sc)) if sc else "")


def bench(label: str, xs: list, ys: list, rnd, more=None) -> None:  # type: ignore[no-untyped-def,type-arg]
    """Time add, mul, div and round(2) over the operand lists and print ns per operation.

    ``more`` adds operations that exist in every class under another spelling: name -> function of two operands.
    """
    ops = {
        "add": lambda: [x + y for x, y in zip(xs, ys, strict=True)],
        "mul": lambda: [x * y for x, y in zip(xs, ys, strict=True)],
        "div": lambda: [x / y for x, y in zip(xs, ys, strict=True)],
        "round2": lambda: [rnd(x * y) for x, y in zip(xs, ys, strict=True)],
    }
    for name, g in (more or {}).items():
        ops[name] = lambda g=g: [g(x, y) for x, y in zip(xs, ys, strict=True)]  # type: ignore[misc]
    cells = []
    for name, f in ops.items():
        f()
        t = time.perf_counter()
        for _ in range(REPS):
            f()
        ns = (time.perf_counter() - t) / (N * REPS) * 1e9
        cells.append(f"{name} {ns:6.0f} ns ({ns / DOTNET_NS[name]:4.0f}x .NET)" if name in DOTNET_NS else f"{name} {ns:6.0f} ns")
    print(f"{label:24}" + "  ".join(cells))


if __name__ == "__main__":
    random.seed(7)
    a, b = [operand() for _ in range(N)], [operand() for _ in range(N)]
    print("backend:", netdecimal.BACKEND)
    getcontext().prec = 28
    # the same extra operations in each class: min of two, "is it an integer", the truncating cast to a 32-bit integer, the bits (the digits for Decimal), and a text read in the syntax of decimal.TryParse (Decimal reads a plain text, the closest it has)
    bench(
        "python Decimal (C)", [Decimal(x) for x in a], [Decimal(x) for x in b], lambda d: round(d, 2),
        {"min": lambda x, y: min(x, y), "is_integer": lambda x, _: x == x.to_integral_value(), "to_int": lambda x, _: int(x), "get_bits": lambda x, _: x.as_tuple(), "try_parse": lambda x, _: Decimal(" 1234567.89 ")},
    )  # fmt: skip
    for label, cls in (("NetDecimal pure python", NetDecimalPy), ("NetDecimal compiled", NetDecimal)):
        bench(
            label, [cls(x) for x in a], [cls(x) for x in b], lambda d: d.round(2),
            {"min": lambda x, y: cls.min(x, y), "is_integer": lambda x, _: x.is_integer(), "to_int": lambda x, _: x.to_int64(), "get_bits": lambda x, _: x.get_bits(), "try_parse": lambda x, _: cls.try_parse(" 1,234,567.89- ")},
        )  # fmt: skip
