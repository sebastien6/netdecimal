# Contributing

Thank you for helping. By submitting a contribution you agree that it is licensed under the Apache License 2.0 (section 5 of the licence).

## Set up

```bash
python -m venv .venv && .venv/bin/pip install maturin pytest hypothesis ruff mypy
make build        # develop build of the Rust extension
make test         # Rust and Python tests
make lint         # clippy -D warnings, rustfmt, ruff, mypy --strict
```

## TypeScript

Node 22.12 or later, pnpm and a Rust toolchain.

```bash
make node         # install, build, type check, tests with coverage
```

## Releasing

All packages (PyPI, crates.io, npm) carry the same version number.

1. `make version V=X.Y.Z`, then describe the changes in `CHANGELOG.md`.
2. Merge it into `main` through a pull request.
3. Tag the merged commit and push the tag: `git tag -s vX.Y.Z -m "vX.Y.Z" && git push origin vX.Y.Z`.
4. Approve the deployments of the `release` workflow. Publishing needs no stored token, and nothing is published by hand.

## Rules

- The behaviour of .NET `System.Decimal` is the specification. A change of arithmetic needs a recorded vector from a real .NET runtime (`tools/live_oracle`), not a guess.
- The Rust core and the pure-Python reference (`NetDecimalPy`) must give the same answers; the Python tests compare them.
- Add a test with every fix. Keep `ruff`, `mypy --strict`, `clippy` and `cargo fmt` clean.
- Do not add dependencies without a reason in the pull request. Allowed licences are in `deny.toml`.

## Reporting a security problem

Do not open a public issue. Use the private vulnerability reporting of the repository.
