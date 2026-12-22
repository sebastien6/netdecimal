# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project follows [semantic versioning](https://semver.org/).

## [Unreleased]

### Changed

- CI builds and tests the Python package on 3.11, 3.12, 3.13, 3.14 and 3.15, and reports on the 3.16 prerelease (it cannot fail the build). 3.15 is now a trove classifier.

### Added

- Conversions out of a decimal, as `System.Decimal` does them, in Rust, Python and TypeScript. Nothing existing changes.
  - Integers (truncate towards zero, `OverflowError` outside the range, as `OverflowException`): Python `to_byte`, `to_sbyte`,
    `to_int16`, `to_uint16`, `to_int32`, `to_uint32`, `to_int64`, `to_uint64`; TypeScript `toByte` ... `toUInt64` (`number`, and
    `bigint` for the 64-bit ones); Rust `to_u8` ... `to_u64`. `Convert.ToInt32` rounds to even first: use `d.round().to_int32()`.
  - `to_double` / `toDouble` / `to_f64` (`decimal.ToDouble`, bit for bit) and `to_single` / `toSingle` / `to_f32` (`ToSingle`).
    They take the same `dotnet` argument as `from_double` (default 9): measured on real runtimes (110,000 conversions each),
    .NET Core 3.1 to 10 compute `(low 64 bits + high 32 bits * 2**64) / 10**scale` in double, which is not always the nearest
    double; **.NET 11 returns the nearest double**, so `dotnet=11` or more gives that (Rust `to_f64_exact`).
  - Python: `int(d)` (truncated, no limit but the 96 bits) and `float(d)`.
  - Checked against 1,100,000 conversions on real .NET 8 and 110,000 on each of .NET Core 3.1, 5 to 11: 0 differences, apart from the
    two known ones below. Recorded vectors (`tests/data/convert_vectors.txt.gz`, from .NET 9 and 11) replay in Python (both
    backends) and Node.
  - Known differences: a negative zero (.NET keeps the sign of `-0.0m`, `ToDouble` gives `-0.0`; this library has no negative zero,
    it gives `0.0`); and on .NET Core 3.1 to 8 on an x64 machine without AVX-512 the runtime converts the low 64 bits of a mantissa of
    2**63 or more to `double` with two roundings (about 1 in 1,000 random 96-bit values, at most one unit in the last place; .NET 9
    and later, ARM64 and AVX-512 machines round once, as this library does).

## [1.3.4] - 2026-12-21

## [1.3.3] - 2026-12-20

### Fixed (result changed)

- `from_double` / `fromDouble`: the exact `(decimal)double` cast now starts at `dotnet=11`, not `dotnet=10`. Measured on real runtimes
  (300,000 doubles each): .NET Core 3.1, 5, 6, 7, 8, 9 and **10** give the 15-digit cast; the exact value first appears in .NET 11.
  **Before:** `from_double(0.1, dotnet=10)` returned `0.1000000000000000055511151231`. **Now:** it returns `0.1`, as .NET 10 does.
  `dotnet=11` and above are exact. The default (`dotnet=9`) and every value below 10 are unchanged, and the signature is unchanged.

## [1.3.2] - 2026-12-20

## [1.3.1] - 2026-12-19

## [1.3.0] - 2026-12-19

## [1.2.5] - 2026-12-18

## [1.2.4] - 2026-12-18

## [1.2.3] - 2026-12-17

- No code change. All npm packages are published from GitHub with trusted publishing.

## [1.2.2] - 2026-12-17

- No code change. The first release published to npm from GitHub (the two arm64 Linux packages of this version were published by hand).

## [1.2.1] - 2026-12-17

- No code change. PyPI and crates.io only; not published to npm. Adds `make version` to set the version number in every file.

## [1.2.0] - 2026-12-17

### Security

- `netdecimal-core`: the hidden `fit_big` no longer allocates `10^s` for a huge `s`; the result (zero) is decided without it.

### Added

- TypeScript / Node package (`node/`): the arithmetic and the `wire` JSON of the Python package through napi-rs, for Node 22.12 or later.
- `tools/wire_oracle` and `tools/parity`: comparison with the real Newtonsoft.Json and .NET; recorded answers in `tests/data/wire-dotnet.tsv.gz`.

### Changed

- `netdecimal-core` uses `num-bigint` 0.5 (its types appear in the hidden `fit_big`); `criterion` 0.8. GitHub Actions are pinned to commits.

### Fixed

- `netdecimal.wire.dumps` writes a `NetDecimal` of scale 0 as Newtonsoft.Json writes a `decimal`: `100.0`, not `100`. The API, `str()` and the arithmetic are unchanged; the JSON bytes of whole-number decimals change.
- `netdecimal.wire.dumps` writes a `float` from 1E+15 up to 1E+17 in fixed notation, as .NET Core 3.0 and later do (`1000000000000000.0`, not `1E+15`).
- `netdecimal.wire.dumps` breaks a tie of the last digit of a `float` to the even digit, as .NET does (`1216769381337202.2`, not `...202.3`).

## [1.1.0] - 2026-12-14

- `netdecimal-core` is unchanged apart from its version (all packages are released with the same number).
- `netdecimal.wire`: JSON as .NET writes it, in safe Rust only (`forbid(unsafe_code)` on the module; no direct CPython C calls). `dumps(tree) -> bytes` is byte-identical to Newtonsoft.Json default output (decimals keep their scale, doubles as `1E-05`, ISO 8601 dates, Newtonsoft string escaping, integers of any size, `Raw` text); an unknown type raises `TypeError` and is counted. `loads(data)` reads numbers with a fraction or an exponent as exact `NetDecimal`. `shadow(old_bytes, tree)` compares against another encoder.

## [1.0.0] - 2026-12-11

First public release.

- `netdecimal-core` (Rust crate): the .NET `System.Decimal` arithmetic: parse, add, sub, mul, div, rem, round, truncate, floor, ceiling, conversion from `f64` (.NET 9 and earlier mode, and the exact .NET 10 mode).
- `netdecimal` (Python package): `NetDecimal` with a compiled Rust backend and a pure-Python reference with identical results.
- Wheels for Linux (x86_64, aarch64; glibc and musl) and Windows (x86_64, arm64). One `abi3` wheel per platform covers Python 3.11 and later.
