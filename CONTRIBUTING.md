# Contributing

Thank you for helping. By submitting a contribution you agree that it is licensed under the Apache License 2.0 (section 5 of the licence).

## Set up

```bash
uv sync --project python --locked --group dev --no-install-project   # creates python/.venv from python/uv.lock
make build        # develop build of the Rust extension
make test         # Rust and Python tests
make lint         # clippy -D warnings, rustfmt, ruff, mypy --strict
```

## TypeScript

Node 22.12 or later, pnpm and a Rust toolchain.

```bash
make node         # install, build, type check, tests with coverage
make lint-node    # Biome (lint + format check) and the type check
make fmt          # formats Rust, Python and TypeScript
```

## Layout

```
crates/   Rust workspace: netdecimal-core (published), netdecimal-py (PyO3), netdecimal-node (napi-rs)
python/   the Python package: src/, tests/, pyproject.toml
node/     the TypeScript package: ts/, test/, package.json
testdata/ answers recorded from real .NET, replayed by the Python, TypeScript and Rust tests (see testdata/README.md)
tools/    release, documentation and maintenance scripts (no .NET code: the oracles and the parity runs are in netdecimal-bench)
```

## Releasing

All packages (PyPI, crates.io, npm) carry the same version number.

Automatic (the usual way):

1. Describe the changes under `[Unreleased]` in `CHANGELOG.md` in your pull request and wait for its checks.
2. Add the label `release:patch`, `release:minor`, `release:major` or `release:preview` to the pull request (create the labels once in the repository). The `Bump version` workflow runs `tools/release/set_version.py`, commits `release: X.Y.Z` to the branch and starts ci and CodeQL on it.
3. Merge when they are green. The `Tag release` workflow tags the merge commit `vX.Y.Z` and starts the `release` workflow.
4. Approve the deployments of the `release` workflow. Publishing needs no stored token, and nothing is published by hand.

A **preview** (`release:preview`, tag `v1.4.0-preview.1`, written `1.4.0rc1` in the Python files) is built, signed and attached to a GitHub prerelease, and goes to no registry: there is nothing to approve. `release:preview` again gives the next number; `release:minor` ends the preview as `1.4.0`. Install a preview from the files of the prerelease (`pip install <wheel>`, a git dependency on the tag for Rust).

Only the repository owner can use the label, and only on a branch of this repository. A branch that already changes the version is refused.

By hand (if the automation is unavailable): `make version V=X.Y.Z`, merge through a pull request, then `git tag -s vX.Y.Z -m "vX.Y.Z" && git push origin vX.Y.Z`.

## Rules

- The behaviour of .NET `System.Decimal` is the specification. A change of arithmetic needs a recorded vector from a real .NET runtime (recorded with the oracle of [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench), `tools/live_oracle`), not a guess.
- The Rust core and the pure-Python reference (`NetDecimalPy`) must give the same answers; the Python tests compare them.
- Add a test with every fix. Keep `ruff`, `mypy --strict`, `clippy`, `cargo fmt` and `biome` clean (`make lint`).
- Do not add dependencies without a reason in the pull request. Allowed licences are in `deny.toml`.

## Reporting a security problem

Do not open a public issue. Use the private vulnerability reporting of the repository.
