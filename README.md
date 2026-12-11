# netdecimal

[![ci](https://github.com/sebastien6/netdecimal/actions/workflows/ci.yml/badge.svg)](https://github.com/sebastien6/netdecimal/actions/workflows/ci.yml)
[![CodeQL](https://github.com/sebastien6/netdecimal/actions/workflows/codeql.yml/badge.svg)](https://github.com/sebastien6/netdecimal/actions/workflows/codeql.yml)
[![PyPI](https://img.shields.io/pypi/v/netdecimal)](https://pypi.org/project/netdecimal/)
[![crates.io](https://img.shields.io/crates/v/netdecimal-core)](https://crates.io/crates/netdecimal-core)
[![docs.rs](https://img.shields.io/docsrs/netdecimal-core)](https://docs.rs/netdecimal-core)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

The arithmetic of .NET `System.Decimal` for Python, with no .NET needed. A compiled (Rust) backend is used when a wheel exists for your platform; everywhere else the pure-Python reference runs, with the same results.

```bash
pip install netdecimal          # Python 3.11 or later
cargo add netdecimal-core       # the same arithmetic as a Rust crate, no Python
```

Wheels: Linux x86_64 and aarch64 (glibc, so Amazon Linux, Debian, Ubuntu, RHEL; and musl, so Alpine), Windows x86_64 and arm64. `netdecimal.BACKEND` tells which backend is active (`"rust"` or `"python"`).

This repository holds both: `core/` is the Rust crate [`netdecimal-core`](https://crates.io/crates/netdecimal-core), `rust/` is the PyO3 binding, `src/` is the Python package.

A .NET decimal is a 96-bit integer with a scale from 0 to 28. Python's `decimal.Decimal` has neither limit and rounds to significant digits, so migrated code gets different last digits, scales and overflow behaviour. `NetDecimal` computes exactly with `decimal` and fits every result to the .NET rules: scale capped at 28, 96-bit range (`OverflowError`), half-to-even rounding of a result that does not fit, scale of the operands kept (`1.50 * 2 == 3.00`), trailing zeros of a quotient stripped.

```python
from netdecimal import NetDecimal, MidpointRounding
NetDecimal("1.50") * 2                    # 3.00
NetDecimal(1) / 3                         # 0.3333333333333333333333333333
NetDecimal("2.5").round(0)                # 2   (Math.Round, ToEven)
NetDecimal("2.5").round(0, MidpointRounding.AWAY_FROM_ZERO)   # 3
```
Floats are refused on purpose: build values from text or integers. The one sanctioned way in is the explicit `NetDecimal.from_double(x, dotnet=9)`, the `(decimal)double` cast of .NET. Its result depends on the .NET version, so you say which one to imitate (`dotnet` is the major version of the runtime; default 9):

| `dotnet` | Runtimes | Cast |
|---|---|---|
| below 10 (default 9) | .NET Framework, .NET Core, .NET 5 to 9 (checked on 6, 8 and 9) | rounded to **15 significant digits**, half to even |
| 10 or more | .NET 10 and later (checked on 11) | **exact** value of the double, rounded to fit 28 decimals and 96 bits |

```python
NetDecimal.from_double(0.1)                 # 0.1                              (.NET 9 and earlier)
NetDecimal.from_double(1 / 3, dotnet=8)     # 0.333333333333333
NetDecimal.from_double(0.1, dotnet=10)      # 0.1000000000000000055511151231   (.NET 10 and later)
NetDecimal.from_double(float("nan"))        # OverflowError (also inf and |x| >= 2**96)
NetDecimal(0.1)                             # TypeError, as before
```
In the exact mode the scale is the number of decimals the double really has, capped at 28 and lowered until the value fits (`0.5` is `0.5`, `1e22` is `10000000000000000000000`). `(decimal)float` (7 digits) is not covered. The .NET 10 behaviour was checked on .NET 11 only.

## How it was checked
`from_double`: 10,000,000 doubles (ties at the 15th digit, exponent limits, powers of ten and two, subnormals, NaN, infinities) compared with .NET 6, 8 and 9 (legacy mode, identical answers, text and scale) and with .NET 11 (exact mode): 0 differences in Rust and in pure Python. 200,000 recorded answers per mode are replayed by `tests/test_from_double.py` (no .NET needed).

114,543 operations (parse, add, sub, mul, div, rem, round, truncate, floor, ceiling; limits, 1E-28, rounding ties, random values up to 28 digits) were recorded from the real .NET System.Decimal; `tests/test_vectors.py` replays them (data files only, no .NET needed). Result: 99.1 % identical text, no different value except 3 remainders of extreme operands where .NET itself is inexact.

Known differences (same value, other scale): the scale .NET gives to a zero result (`0` or `0.0` depending on the size of the operands) and the scale of a few quotients.

Apache License 2.0 (see `LICENSE` and `NOTICE`). Contributions: see `CONTRIBUTING.md`; releases: see `CHANGELOG.md`.
