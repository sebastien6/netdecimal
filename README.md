# netdecimal

[![ci](https://github.com/sebastien6/netdecimal/actions/workflows/ci.yml/badge.svg)](https://github.com/sebastien6/netdecimal/actions/workflows/ci.yml)
[![CodeQL](https://github.com/sebastien6/netdecimal/actions/workflows/codeql.yml/badge.svg)](https://github.com/sebastien6/netdecimal/actions/workflows/codeql.yml)
[![Quality gate](https://sonarcloud.io/api/project_badges/measure?project=sebastien6_netdecimal&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=sebastien6_netdecimal)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/sebastien6/netdecimal/badge)](https://scorecard.dev/viewer/?uri=github.com/sebastien6/netdecimal)
[![release](https://github.com/sebastien6/netdecimal/actions/workflows/release.yml/badge.svg)](https://github.com/sebastien6/netdecimal/actions/workflows/release.yml)
[![PyPI](https://img.shields.io/pypi/v/netdecimal)](https://pypi.org/project/netdecimal/)
[![npm](https://img.shields.io/npm/v/netdecimal)](https://www.npmjs.com/package/netdecimal)
[![crates.io](https://img.shields.io/crates/v/netdecimal-core)](https://crates.io/crates/netdecimal-core)
[![docs.rs](https://img.shields.io/docsrs/netdecimal-core)](https://docs.rs/netdecimal-core)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](https://github.com/sebastien6/netdecimal/blob/main/LICENSE)

The arithmetic of .NET `System.Decimal` for Python and for TypeScript / Node, with no .NET needed. In Python, a compiled (Rust) backend is used when a wheel exists for your platform; everywhere else the pure-Python reference runs, with the same results.

```bash
pip install netdecimal          # Python 3.11 or later
npm install netdecimal          # Node 22.12 or later (TypeScript or JavaScript)
cargo add netdecimal-core       # the same arithmetic as a Rust crate, no Python
```

Wheels: Linux x86_64 and aarch64 (glibc, so Amazon Linux, Debian, Ubuntu, RHEL; and musl, so Alpine), Windows x86_64 and arm64. `netdecimal.BACKEND` tells which backend is active (`"rust"` or `"python"`).

**API documentation:** [Python](https://sebastien6.github.io/netdecimal/python/netdecimal.html) · [TypeScript / Node](https://sebastien6.github.io/netdecimal/typescript/index.html) · [Rust](https://docs.rs/netdecimal-core) · [Benchmarks against real .NET](https://sebastien6.github.io/netdecimal-bench/)

[Github page]( https://sebastien6.github.io/netdecimal/)

This repository holds: `crates/`, the Rust workspace (the crate [`netdecimal-core`](https://crates.io/crates/netdecimal-core) and the PyO3 and napi-rs bindings); `python/`, the Python package; `node/`, the TypeScript package; `testdata/`, the answers recorded from real .NET that all of them replay; `tools/`, the release, documentation and maintenance scripts. Everything that runs real .NET (the oracles that recorded `testdata/`, the parity runs, the speed against .NET and other libraries) lives in [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench), so this repository holds no .NET code.

A .NET decimal is a 96-bit integer with a scale from 0 to 28. Python's `decimal.Decimal` has neither limit and rounds to significant digits, so migrated code gets different last digits, scales and overflow behaviour. `NetDecimal` computes exactly with `decimal` and fits every result to the .NET rules: scale capped at 28, 96-bit range (`OverflowError`), half-to-even rounding of a result that does not fit, scale of the operands kept (`1.50 * 2 == 3.00`), trailing zeros of a quotient stripped.

```python
from netdecimal import NetDecimal, MidpointRounding
NetDecimal("1.50") * 2                    # 3.00
NetDecimal(1) / 3                         # 0.3333333333333333333333333333
NetDecimal("2.5").round(0)                # 2   (Math.Round, ToEven)
NetDecimal("2.5").round(0, MidpointRounding.AWAY_FROM_ZERO)   # 3 (also TO_ZERO, TO_NEGATIVE_INFINITY, TO_POSITIVE_INFINITY)
```
Floats are refused on purpose: build values from text or integers. The one sanctioned way in is the explicit `NetDecimal.from_double(x, dotnet=9)`, the `(decimal)double` cast of .NET. Its result depends on the .NET version, so you say which one to imitate (`dotnet` is the major version of the runtime; default 9):

| `dotnet` | Runtimes | Cast |
|---|---|---|
| below 11 (default 9) | .NET Framework, .NET Core 3.1, .NET 5 to 10 (checked on 3.1, 5, 6, 7, 8, 9 and 10) | rounded to **15 significant digits**, half to even |
| 11 or more | .NET 11 and later (checked on 11) | **exact** value of the double, rounded to fit 28 decimals and 96 bits |

```python
NetDecimal.from_double(0.1)                 # 0.1                              (.NET 10 and earlier)
NetDecimal.from_double(1 / 3, dotnet=8)     # 0.333333333333333
NetDecimal.from_double(0.1, dotnet=10)      # 0.1                              (.NET 10 still rounds to 15 digits)
NetDecimal.from_double(0.1, dotnet=11)      # 0.1000000000000000055511151231   (.NET 11 and later)
NetDecimal.from_double(float("nan"))        # OverflowError (also inf and |x| >= 2**96)
NetDecimal(0.1)                             # TypeError, as before
```

`NetDecimal.from_single(x, dotnet=9)` is the `(decimal)float` cast, with the same `dotnet` choice: below 11 the float32 is rounded to **7 significant digits**, from 11 it is exact. A Python float is narrowed to 32 bits first, as `(float)x` does. Checked on .NET 3.1, 5, 6, 7, 9, 10 and 11 with 500,000 floats each: 0 differences.

```python
NetDecimal.from_single(0.1)                 # 0.1
NetDecimal.from_single(16777216)            # 16777220                         (7 digits)
NetDecimal.from_single(0.1, dotnet=11)      # 0.100000001490116119384765625    (.NET 11 and later)
```
In the exact mode the scale is the number of decimals the double really has, capped at 28 and lowered until the value fits (`0.5` is `0.5`, `1e22` is `10000000000000000000000`). The exact behaviour was checked on .NET 11 only; before release 1.4 it started at `dotnet=10`, which real .NET 10 does not do (see the changelog).

## Conversions out of a decimal
`d.to_int32()` (and `to_byte`, `to_sbyte`, `to_int16`, `to_uint16`, `to_uint32`, `to_int64`, `to_uint64`) truncate towards zero and raise `OverflowError` outside the range, as `decimal.ToInt32` throws `OverflowException`. `Convert.ToInt32(d)` rounds to even first: `d.round().to_int32()`. `int(d)` and `float(d)` work. TypeScript has the same methods in camel case (`toInt32()`; the 64-bit ones return a `bigint`).

`d.to_double()` and `d.to_single()` are `decimal.ToDouble` and `ToSingle`, and take `dotnet=` like `from_double`: up to .NET 10 the runtime computes `(low 64 bits + high 32 bits * 2**64) / 10**scale` in double (not always the nearest double, and so do we), and from .NET 11 `ToDouble` returns the nearest double (`dotnet=11`). Two known differences: a negative zero comes out as `0.0` (this library has no negative zero), and on .NET Core 3.1 to 8 on an x64 machine without AVX-512 the runtime rounds twice in a `ToDouble` of a mantissa of 2**63 or more (at most one unit in the last place; .NET 9 and later, ARM64 and AVX-512 machines, like this library, round once).

## Sign, predicates, min and max
`d.sign()`, `d.is_integer()`, `is_negative()`, `is_positive()`, `is_even_integer()`, `is_odd_integer()`, `is_canonical()`, `d.clamp(low, high)`, `d.copy_sign(x)` and the static `NetDecimal.min(a, b)`, `max`, `min_magnitude`, `max_magnitude` are `Math.Sign`, `decimal.IsInteger` and the others of `System.Decimal`, with `ZERO`, `ONE` and `MINUS_ONE` next to `MAX_VALUE` (TypeScript: `d.sign()`, `d.isInteger()`, `NetDecimal.min(a, b)`...). On a tie they return the operand .NET returns, so the scale shows it: `min(1.0, 1.00)` is `1.00`, `max(1.0, 1.00)` is `1.0`. `clamp` raises `ValueError` (`RangeError` in TypeScript) when `low` is above `high`. `Math.Min`, `Max`, `Clamp` and `Sign` exist on every .NET from Core 3.1; the other members came with .NET 7 (the list of every member and the version that has it is `testdata/dotnet/decimal_members_by_version.tsv`). One known difference: .NET keeps the sign of a zero, so `IsNegative(-0m)` is `true` there; this library has no negative zero.

## The bits of a decimal

`decimal.GetBits` and the constructors from bits, as .NET has them (the same on every runtime from .NET Core 3.1 to 11):

```python
from netdecimal import NetDecimal

d = NetDecimal("-1.50")
d.get_bits()                              # (150, 0, 0, -2147352576): lo, mid, hi, flags (scale in bits 16-23, sign in bit 31)
NetDecimal.from_bits((150, 0, 0, 2 << 16))        # 1.50, the scale is kept
NetDecimal.from_parts(150, 0, 0, True, 2)         # -1.50: new decimal(lo, mid, hi, isNegative, scale)
NetDecimal.from_bits((1, 0, 0, 1))                # ValueError: Value was invalid.
```

TypeScript has `getBits()`, `NetDecimal.fromInts([...])` and `NetDecimal.fromParts(...)`; Rust has `to_bits()` and `Decimal::from_bits`.
The words are signed 32-bit integers, as in .NET (`-1` is `0xFFFFFFFF`). Known difference: .NET keeps the sign of a negative zero and this
library has no negative zero, so `from_parts(0, 0, 0, True, 2)` is `0.00` and its bits have no sign.

## Reading text the .NET way

`decimal.TryParse` (invariant culture, `NumberStyles.Number`) returns the value, or `None` where .NET returns false. It is stricter than the
constructor, which also reads an exponent:

```python
from netdecimal import NetDecimal

NetDecimal.try_parse(" 1,234.50- ")   # -1234.50: spaces, commas between the digits, a sign before or after
NetDecimal.try_parse("1e3")           # None: no exponent in NumberStyles.Number
NetDecimal("1e3")                     # 1000: the constructor reads it
NetDecimal.try_parse("abc")           # None, and a value above the 96-bit range too
```

`NetDecimal.parse(text)` is `decimal.Parse`: `ValueError` for a text that is not a number, `OverflowError` for a value that does not fit.

Other `NumberStyles` and nine cultures work too (`styles` and `culture`, `dotnet` as elsewhere):

```python
from netdecimal import NetDecimal, NumberStyles

NetDecimal.parse("(1.5)", NumberStyles.ALLOW_PARENTHESES | NumberStyles.ALLOW_DECIMAL_POINT)   # -1.5
NetDecimal.parse("1e3", NumberStyles.FLOAT)                                                    # 1000
NetDecimal.parse("1.234,5 €", NumberStyles.CURRENCY, "de-DE")                                  # 1234.5
```

- Cultures: the invariant one (`""`, the default), `en-US`, `en-GB`, `fr-FR`, `de-DE`, `es-ES`, `it-IT`, `pt-BR` and `ja-JP`, from a fixed table. The machine's culture is
  never read. The table is what .NET 5 to 11 writes with ICU 74 (CLDR 44); .NET reads the operating system's culture data, so another ICU or Windows can differ.
- `NumberStyles.ALLOW_HEX_SPECIFIER` and any bit above `ANY` raise `ValueError`, as .NET throws `ArgumentException` for a decimal.
- `dotnet=11`: from .NET 11 a space, U+00A0 and U+202F match each other as separators (`"1\u00a0234,5"` in `fr-FR`); before, only a plain space matches them.

TypeScript has `NetDecimal.tryParse(text, { styles, culture, dotnet })` (returns `null`), `NetDecimal.parse` (throws `FormatError` or `OverflowError`; `RangeError` for styles
or a culture it refuses) and the `NumberStyles` object. Rust has `Decimal::try_parse(text)` (returns `Option`), `Decimal::parse_styles(text, styles, &format, dotnet)`
and `Decimal::try_parse_styles`. Same answers as real .NET on 150,000 texts per runtime (all nine cultures on .NET 5 to 11; .NET Core 3.1 cannot load this machine's ICU, so
only the invariant culture is checked there); known difference: .NET keeps the sign of `"-0"`.

## Writing text the .NET way

`to_string(format, culture)` is `decimal.ToString(format, provider)`: every standard format (`C`, `E`, `F`, `G`, `N`, `P`, `R`, each with or
without a precision) and custom formats (`#,##0.00`, `0.0%`, `0.###E+00`, sections with `;`, quotes and escapes), with the symbols of one of the
nine cultures above:

```python
from netdecimal import NetDecimal

d = NetDecimal("1234.5678")
d.to_string("N2", "en-US")        # '1,234.57'
d.to_string("N2", "de-DE")        # '1.234,57'
d.to_string("C", "ja-JP")         # '¥1,235'
NetDecimal("0.256").to_string("P1")   # '25.6 %' (the invariant culture puts a space before the sign)
d.to_string("#,##0.00;(#,##0.00)")    # '1,234.57'
```

- The text is the runtime's: 200,000 formats per runtime gave 0 differences on .NET 5 to 11 (every culture) and on .NET Core 3.1 (invariant culture),
  in Rust, both Python backends and TypeScript; 30,000 are recorded in `testdata/dotnet/format_vectors.txt.gz`.
- `dotnet=`: 7 and later (9 by default) agree. Before 7 `"R"` is refused for a decimal (`ValueError`), and before 6 a precision has at most two digits
  (`"F100"` is then a custom format).
- Known difference: a precision above 1,000,000 digits is refused (`ValueError`); .NET builds a string up to 999,999,999 digits.
- `D`, `X` and other letters are refused, as .NET refuses them for a decimal. The `ICU 74` note above applies: the culture symbols come from the table.

TypeScript: `new NetDecimal("1234.5678").toString("N2", { culture: "de-DE" })`; Rust: `Decimal::format("N2", &format, dotnet)`.

## TypeScript / Node
The same arithmetic and `wire` JSON for Node 22.12 or later: see [`node/`](https://github.com/sebastien6/netdecimal/blob/main/node/README.md).

## Why not keep .NET?

If the goal is to leave .NET, a bridge to it defeats the purpose: the runtime, its updates and the C# code stay. netdecimal replaces .NET instead of calling it.

| | netdecimal | A bridge to .NET (`pythonnet`) |
|---|---|---|
| Install | one wheel of about 0.34 MB, no dependencies | `pythonnet`, `clr-loader`, `cffi`, `pycparser`, **plus a .NET runtime** (67 MB on disk for the .NET 8 shared runtime alone) |
| .NET or C# to keep patched | none | the runtime, and the C# if you call your own assemblies |
| Speed, `add` of two decimals | 63 ns | 1,415 ns (each call crosses into the CLR) |
| Same answers as .NET 8 | 100% on money-like inputs, 99.998% on stress inputs (the 4 misses are `%` of extreme operands, where .NET 8 itself is not exact) | 100% by construction: it is .NET |

`pythonnet` is the right tool when you must keep calling existing C# libraries; that is not a migration. Other decimal libraries, on the same inputs and judged against .NET 8
(identical text, scale included): `decimalfp` 91%, Python `decimal` 83%, `big.js` and `bignumber.js` 81.5%, `decimal.js` 73% on money-like inputs; 39 to 60% on stress inputs.
Python's `decimal` divides slightly faster than netdecimal (105 ns against 114 ns); netdecimal adds and multiplies faster (63 and 55 ns against 77 and 72).

![Share of answers identical to .NET 8, by library](https://raw.githubusercontent.com/sebastien6/netdecimal-bench/main/results/compare_libraries.png)

The adapters, the settings of every library and the charts are in [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench); if you think a setting is unfair, open an issue there.

A small invoicing service written three times (C# on `System.Decimal` as the reference, Python and TypeScript with this library) and a runner that compares the answers byte for byte is in [reference-app](https://github.com/sebastien6/netdecimal-bench/tree/main/reference-app).

## How close to .NET
![Share of answers identical to .NET 8](https://raw.githubusercontent.com/sebastien6/netdecimal/main/benchmarks/results/parity.png)

Real .NET 8, the Python package and the Node package on the same random inputs ([netdecimal-bench](https://github.com/sebastien6/netdecimal-bench)): 5,000,000 arithmetic operations
(56 differ, all `%` of extreme operands where .NET 8 itself is not exact), 5,000,000 `(decimal)double` casts and 1,000,000 JSON
documents (no difference).

## How it was checked
`from_double`: 10,000,000 doubles (ties at the 15th digit, exponent limits, powers of ten and two, subnormals, NaN, infinities) compared with .NET 6, 8 and 9 (legacy mode, identical answers, text and scale) and with .NET 11 (exact mode): 0 differences in Rust and in pure Python. A further 300,000 doubles were compared with .NET Core 3.1, 5, 6, 7, 8, 9, 10 (legacy mode) and 11 (exact mode): 0 differences. 200,000 recorded answers per mode are replayed by `python/tests/test_from_double.py` (no .NET needed).

114,543 operations (parse, add, sub, mul, div, rem, round, truncate, floor, ceiling; limits, 1E-28, rounding ties, random values up to 28 digits) were recorded from the real .NET System.Decimal; `python/tests/test_vectors.py` replays them (data files only, no .NET needed). Result: identical text (value and scale, zeros and quotients included) except 3 remainders of extreme operands where .NET itself is inexact.

Scale rules checked on 2,000,000 more operations against .NET 8 (and 400,000 on each of .NET Core 3.1, 5, 6, 7, 9, 10, 11), in Python and TypeScript: the only differences are the `%` of extreme operands above, so the scale of a zero result and of a quotient is .NET's.

Apache License 2.0 (see `LICENSE` and `NOTICE`). Contributions: see `CONTRIBUTING.md`; releases: see `CHANGELOG.md`.


## JSON, as .NET writes it (`netdecimal.wire`)

`netdecimal.wire` needs the compiled backend (wheels for Linux x86_64/aarch64 and Windows); on a platform without a wheel `import netdecimal.wire` raises `ImportError`, while the rest of the package still works in pure Python.

```python
from netdecimal import NetDecimal
from netdecimal.wire import dumps, loads, Raw

dumps({"price": NetDecimal("1.50"), "ratio": 1e-5, "n": 2**70})  # b'{"price":1.50,"ratio":1E-05,"n":1180591620717411303424}'
loads(b'{"price":1.50}')                                         # {'price': NetDecimal('1.50')}  (scale kept, never a float)
```

- **Encoding** follows Newtonsoft.Json defaults: compact, UTF-8, keys in insertion order; `NetDecimal` as its exact text, with `.0` added to a whole number as .NET writes a `decimal` (`1.50`, `100.0`); `float` with the shortest round-trip digits and the `E` exponent form (`1E-05`, `1E+22`, fixed notation below 1E+17, `-0.0`, `"NaN"`); `datetime` as ISO 8601 (fraction without trailing zeros, `Z` or `+HH:MM`; a `date` is written as midnight, or `YYYY-MM-DD` with `dates="date"`); strings escaped as `StringEscapeHandling.Default` (also U+0085, U+2028, U+2029; `<`, `>`, `&`, `'` untouched); integers of any size; `Raw(text)` inserted as is. A lone surrogate is written as U+FFFD, as .NET does in UTF-8.
- **Fail closed**: any other type (`decimal.Decimal`, `set`, `bytes`, a non-str key) raises `TypeError` and increments `unknown_type_count()`.
- **Decoding**: integers to `int` (any size), every number with a fraction or an exponent to `NetDecimal` from the exact text (`numbers="float"` for `float`), `NaN`/`Infinity` refused, a repeated key keeps the last value, a number beyond 96 bits raises `OverflowError`.
- **`dumps(tree, dotnet=3)`** writes doubles as .NET Core 3.0 and 3.1 do: a double whose shortest text is exactly halfway to the next double (between 1e16 and 1e25, about 1 in 300) gets 16 or 17 digits. Every other value of `dotnet` (default 9) writes what .NET 5 and later write.
- **`shadow(old_bytes, tree)`** encodes with `dumps`, compares with the bytes of the encoder you are replacing, counts and logs a difference (`shadow_mismatch_count()`).
- Speed: about 5x the time of plain `orjson.dumps` on a 2 MB answer (4.5 ms against 0.9 ms; orjson cannot write exact decimals), `loads` about 2.8x that of `orjson.loads` (9 ms against 3 ms) while keeping decimals exact ([`bench/python/bench_wire.py`](https://github.com/sebastien6/netdecimal-bench/blob/main/bench/python/bench_wire.py) in netdecimal-bench).
