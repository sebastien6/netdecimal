"""Compare Rust and pure Python try_parse implementations against the .NET oracle.

Usage:
    compare_parse.py inputs.txt expected.txt [--show N] [--record vectors.txt.gz]

Each expected line is either ``false`` or the four integers returned by
GetBits, separated by ``|``.

One known difference is counted separately and does not fail the run:
.NET preserves the sign of negative zero (e.g. "-0"), while this library
does not. A zero whose expected answer carries the sign bit therefore
comes back without it.
"""

import gzip
import sys
from collections import Counter

from netdecimal import BACKEND, NetDecimal, NetDecimalPy

BACKENDS = (
    ("rust", NetDecimal),
    ("python", NetDecimalPy),
)


def answer(cls: type, text: str) -> str:
    """Return a parsed value in the same format as the .NET oracle."""
    value = cls.try_parse(text)

    if value is None:
        return "false"

    return "|".join(map(str, value.get_bits()))


def known_difference(want: str, got: str) -> bool:
    """Check for the known .NET negative-zero sign difference."""
    parts = want.split("|")

    if len(parts) != 4 or parts[:3] != ["0", "0", "0"]:
        return False

    flags = int(parts[3])

    return flags < 0 and got == f"0|0|0|{flags & 0x7FFFFFFF}"


def compare(want: str, got: str) -> str:
    """Classify a comparison result."""
    if got == want:
        return "identical"

    if known_difference(want, got):
        return "known"

    return "different"


def main() -> None:
    inp, exp = sys.argv[1], sys.argv[2]

    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 10

    record = (
        sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
    )

    counts = {label: Counter() for label, _ in BACKENDS}

    differences = []
    kept = []
    total = 0

    with open(inp) as input_file, open(exp) as expected_file:
        for total, (line, expected) in enumerate(
            zip(input_file, expected_file, strict=True),
            start=1,
        ):
            _, hexed = line.rstrip("\n").split("|")

            want = expected.rstrip("\n")
            text = bytes.fromhex(hexed).decode("utf-8")

            kept.append(f"{hexed}|{want}")

            for label, cls in BACKENDS:
                got = answer(cls, text)
                result = compare(want, got)

                counts[label][result] += 1

                if result == "different":
                    differences.append((label, repr(text), want, got))

    if record:
        header = (
            "# hex of the UTF-8 text|expected (false, or the 4 ints "
            "of GetBits), recorded from System.Decimal (.NET 8); "
            "see tools/live_oracle/compare_parse.py\n"
        )

        content = header + "\n".join(kept) + "\n"

        with open(record, "wb") as out:
            out.write(gzip.compress(content.encode("utf-8"), mtime=0))

        print(f"recorded {len(kept)} cases in {record}")

    print(f"backend {BACKEND}; {total} cases")

    for label, _ in BACKENDS:
        stats = counts[label]

        print(
            f"  {label:7} "
            f"identical {stats['identical']:>9}  "
            f"known differences (negative zero) {stats['known']:>5}  "
            f"different {stats['different']}"
        )

    for difference in differences[:show]:
        print("  DIFF", *difference)

    sys.exit(1 if differences else 0)


if __name__ == "__main__":
    main()
