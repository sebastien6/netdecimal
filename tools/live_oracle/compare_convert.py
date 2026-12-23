"""Compares the conversions out of a decimal (Rust and pure Python) with the output of the oracle, for the inputs of ``gen_convert.py``.

    compare_convert.py inputs.txt expected.txt [--show N] [--dotnet MAJOR] [--record vectors.txt.gz]
Each input line is ``conv|kind|text``; each expected line is an integer, the hex bits of a double (f64, 16 digits) or a float (f32, 8),
or ``ERR:overflow``.

Two known differences are counted apart and do not fail the run (see docs, "Known differences"):

* a negative zero (``-0.0m``): .NET keeps the sign of a zero and ``ToDouble`` gives ``-0.0``; this library has no negative zero;
* the low 64 bits of the mantissa at or above 2**63 on an x64 machine without AVX-512: the runtime converts that ``ulong`` to
  ``double`` with two roundings there and with one on ARM64 and on AVX-512 machines. We round once, as those machines do.
  The run recognises it by reproducing the two-rounding result, so a real difference is never hidden by it.

``--dotnet 11`` compares ``to_double(dotnet=11)`` (the nearest double) with the answers of a .NET 11 run, and ``--record`` then writes
only the f64 and f32 cases, as the kinds ``f64_11`` and ``f32_11``. ``--record`` writes the cases as ``kind|text|expected`` lines, without those two known differences, so that the recorded answers hold on
any machine (testdata/dotnet/convert_vectors.txt.gz is made so).
"""
import gzip
import struct
import sys
from collections import Counter

from netdecimal import BACKEND, NetDecimal, NetDecimalPy

INTEGERS = {
    "byte": "to_byte", "sbyte": "to_sbyte", "i16": "to_int16", "u16": "to_uint16",
    "i32": "to_int32", "u32": "to_uint32", "i64": "to_int64", "u64": "to_uint64",
}  # fmt: skip


def answer(cls: type, kind: str, text: str, dotnet: int = 9) -> str:
    """The answer of a class in the format of the oracle."""
    d = cls(text)
    try:
        if kind in INTEGERS:
            return str(getattr(d, INTEGERS[kind])())
        if kind == "cvt32":
            return str(d.round(0).to_int32())  # Convert.ToInt32 rounds to even, then converts
        if kind == "f64":
            return f"{struct.unpack('<Q', struct.pack('<d', d.to_double(dotnet=dotnet)))[0]:016x}"
        if kind == "f32":
            return f"{struct.unpack('<I', struct.pack('<f', d.to_single(dotnet=dotnet)))[0]:08x}"
    except OverflowError:
        return "ERR:overflow"
    raise ValueError(kind)


POWERS = [float(f"1e{n}") for n in range(29)]
TWO_64 = 1.8446744073709552e19


def two_roundings(d) -> float:
    """``ToDouble`` as an x64 machine without AVX-512 computes it: the low 64 bits go through ``(double)(long) + 2**64``."""
    negative, mantissa, scale = d._parts()
    low = mantissa & (2**64 - 1)
    low_as_double = float(low - 2**64) + TWO_64 if low >= 2**63 else float(low)
    value = (low_as_double + float(mantissa >> 64) * TWO_64) / POWERS[scale]
    return -value if negative else value


def known(kind: str, text: str, want: str, dotnet: int = 9) -> str | None:
    """The name of the known difference that explains a mismatch, or None."""
    d = NetDecimalPy(text)
    if kind in ("f64", "f32") and text.lstrip().startswith("-") and not d:
        return "negative zero"
    if dotnet >= 11:
        return None
    if kind == "f64":
        legacy = f"{struct.unpack('<Q', struct.pack('<d', two_roundings(d)))[0]:016x}"
    elif kind == "f32":
        legacy = f"{struct.unpack('<I', struct.pack('<f', two_roundings(d)))[0]:08x}"
    else:
        return None
    return "x64 without AVX-512" if legacy == want else None


def main() -> None:
    """Compares and prints the figures."""
    inp, exp = sys.argv[1], sys.argv[2]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 10
    ok, bad, explained = Counter(), [], Counter()
    record = sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
    dotnet = int(sys.argv[sys.argv.index("--dotnet") + 1]) if "--dotnet" in sys.argv else 9
    kept = []
    with open(inp) as i, open(exp) as e:
        for n, (line, want) in enumerate(zip(i, e, strict=True)):
            _, kind, text = line.rstrip("\n").split("|")
            want = want.rstrip("\n")
            if kind not in ("f64", "f32") and dotnet >= 11:
                continue  # a .NET 11 run is only compared for the floating point kinds
            if record and answer(NetDecimalPy, kind, text, dotnet) == want:  # the known differences are not recorded
                kept.append(f"{kind}{'_11' if dotnet >= 11 else ''}|{text}|{want}")
            for name, cls in (("rust", NetDecimal), ("python", NetDecimalPy)):
                got = answer(cls, kind, text, dotnet)
                if got == want:
                    ok[name] += 1
                elif (why := known(kind, text, want, dotnet)) is not None:
                    explained[name, why] += 1
                else:
                    bad.append((name, kind, text, want, got))
    if record:
        header = "# kind|decimal|expected, recorded from System.Decimal (.NET 8); see tools/live_oracle/compare_convert.py\n"
        with open(record, "wb") as out:
            out.write(gzip.compress((header + "\n".join(kept) + "\n").encode(), mtime=0))
        print(f"recorded {len(kept)} cases in {record}")
    print(f"backend {BACKEND}; {n + 1} cases")
    for name in ("rust", "python"):
        print(f"  {name:7} identical {ok[name]:>9}  known differences {sum(v for (n, _), v in explained.items() if n == name):>5}  different {sum(1 for b in bad if b[0] == name)}")
    for (name, why), count in sorted(explained.items()):
        print(f"    {name:7} {why}: {count}")
    for b in bad[:show]:
        print("  DIFF", *b)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
