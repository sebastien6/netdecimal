# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project follows [semantic versioning](https://semver.org/).

## [Unreleased]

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
