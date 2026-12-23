# Documentation

netdecimal is the arithmetic of .NET `System.Decimal` for Python, TypeScript / Node and Rust.

| | Install | Guide | API reference |
|---|---|---|---|
| Python | `pip install netdecimal` | [README](../README.md) | <https://sebastien6.github.io/netdecimal/python/netdecimal.html> |
| TypeScript / Node | `npm install netdecimal` | [node/README.md](../node/README.md) | <https://sebastien6.github.io/netdecimal/typescript/index.html> |
| Rust | `cargo add netdecimal-core` | [crates/netdecimal-core/README.md](../crates/netdecimal-core/README.md) | <https://docs.rs/netdecimal-core> |

The site is at <https://sebastien6.github.io/netdecimal/>.

## Where the reference comes from

The API reference is generated from the docstrings (Python, with [pdoc](https://pdoc.dev)), the doc comments (TypeScript, with
[TypeDoc](https://typedoc.org)) and the rustdoc comments (Rust, on docs.rs), so it is not stored in the repository. To build the
Python and TypeScript pages into `site/`:

```bash
make docs-site        # needs Rust, uv and pnpm; the build script is tools/docs/build.sh
```

The `docs` workflow publishes them on every push to `main`.

## More

- [CHANGELOG.md](../CHANGELOG.md): what changed in each release.
- [CONTRIBUTING.md](../CONTRIBUTING.md): how to build, test and release.
- [SECURITY.md](../SECURITY.md): how to report a vulnerability.
