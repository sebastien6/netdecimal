# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project follows [semantic versioning](https://semver.org/).

## [1.1.0] - 2026-12-14

- `netdecimal-core` is unchanged apart from its version (all packages are released with the same number).
- `netdecimal.wire`: JSON as .NET writes it, in safe Rust only (`forbid(unsafe_code)` on the module; no direct CPython C calls). `dumps(tree) -> bytes` is byte-identical to Newtonsoft.Json default output (decimals keep their scale, doubles as `1E-05`, ISO 8601 dates, Newtonsoft string escaping, integers of any size, `Raw` text); an unknown type raises `TypeError` and is counted. `loads(data)` reads numbers with a fraction or an exponent as exact `NetDecimal`. `shadow(old_bytes, tree)` compares against another encoder.

## [1.0.0] - 2026-12-11

First public release.

- `netdecimal-core` (Rust crate): the .NET `System.Decimal` arithmetic: parse, add, sub, mul, div, rem, round, truncate, floor, ceiling, conversion from `f64` (.NET 9 and earlier mode, and the exact .NET 10 mode).
- `netdecimal` (Python package): `NetDecimal` with a compiled Rust backend and a pure-Python reference with identical results.
- Wheels for Linux (x86_64, aarch64; glibc and musl) and Windows (x86_64, arm64). One `abi3` wheel per platform covers Python 3.11 and later.
