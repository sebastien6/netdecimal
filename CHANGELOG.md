# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project follows [semantic versioning](https://semver.org/).

## [1.0.0] - 2026-12-11

First public release.

- `netdecimal-core` (Rust crate): the .NET `System.Decimal` arithmetic: parse, add, sub, mul, div, rem, round, truncate, floor, ceiling, conversion from `f64` (.NET 9 and earlier mode, and the exact .NET 10 mode).
- `netdecimal` (Python package): `NetDecimal` with a compiled Rust backend and a pure-Python reference with identical results.
- Wheels for Linux (x86_64, aarch64; glibc and musl), macOS (arm64, x86_64) and Windows (x86_64, arm64). One `abi3` wheel per platform covers Python 3.11 and later.
