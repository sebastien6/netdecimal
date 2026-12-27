# netdecimal monorepo: crates/ (Rust core and the PyO3 and napi-rs bindings), python/ (Python package), node/ (TypeScript package), tools/ (oracles, parity, release).
PY ?= uv run --no-project --python $(CURDIR)/python/.venv/bin/python
MATURIN ?= uv run --no-project $(CURDIR)/python/.venv/bin/maturin
FUZZ_DURATION ?= 30
.PHONY: node-build lint-node coverage coverage-rust coverage-python coverage-node bench-wire bench-node bench-all test-compat deps-update docs-site version plot all build test test-rust test-python test-miri lint fmt doc bench-rust bench-rust-save bench-rust-compare bench-python node parity fuzz deny wheels check-wheels clean help

all: lint test test-miri ## lint + tests + miri
build: ## develop build of the extension (release)
	cd python && $(MATURIN) develop --release
test: test-rust test-python ## all tests
test-rust: ## Rust unit/property/thread tests, debug build (overflow checks on)
	cargo test -p netdecimal-core --all-features
test-python: build ## Python tests (vectors recorded from .NET, both backends)
	cd python && $(PY) -m pytest -q
coverage: coverage-rust coverage-python coverage-node ## print the test coverage of the Rust core, the Python package and the TypeScript package
coverage-rust: ## line coverage of netdecimal-core (needs cargo-llvm-cov: cargo install cargo-llvm-cov)
	@echo "== Rust: netdecimal-core"
	cargo llvm-cov -p netdecimal-core --all-features --summary-only
coverage-python: build ## line coverage of the Python package (pure Python backend and the wrapper; the Rust code is in coverage-rust)
	@echo "== Python: netdecimal"
	cd python && $(PY) -m pytest -q --cov=netdecimal --cov-report=term-missing:skip-covered
coverage-node: ## coverage of the TypeScript package (needs pnpm install and a built node/)
	@echo "== TypeScript: netdecimal (node/)"
	cd node && pnpm coverage
LAST_TAG ?= $(shell git tag --list 'v*' --sort=-v:refname | head -1)
test-compat: ## tests of a released tag (TAG=v1.3.2, default: the latest) against the current build: a release may only add
	@t=$(or $(TAG),$(LAST_TAG)); mkdir -p target/compat/$$t; \
	  if git cat-file -e $$t:python/tests 2>/dev/null; then dirs="python testdata tools"; where=python; else dirs="tests tools"; where=.; git cat-file -e $$t:conftest.py 2>/dev/null && dirs="$$dirs conftest.py"; git cat-file -e $$t:pyproject.toml 2>/dev/null && dirs="$$dirs pyproject.toml"; fi; \
	  git archive $$t $$dirs | tar -x -C target/compat/$$t \
	  && cd target/compat/$$t/$$where && $(PY) -m pytest -q -p no:cacheprovider --rootdir . tests
test-miri: ## undefined behaviour and data races (nightly)
	MIRIFLAGS="-Zmiri-disable-isolation" PROPTEST_CASES=30 cargo +nightly miri test -p netdecimal-core
lint: ## clippy -D warnings, rustfmt, ruff, mypy --strict
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy -p netdecimal-core --all-targets --all-features -- -D warnings
	cargo fmt --all -- --check
	cd python && $(PY) -m ruff check src && $(PY) -m mypy
	$(MAKE) lint-node
lint-node: ## TypeScript: Biome (lint + format check) and the type check of sources and tests
	cd node && pnpm lint && pnpm typecheck
fmt:
	cargo fmt --all
	cd python && $(PY) -m ruff format src tests
	cd node && pnpm format
doc: ## rustdoc, warnings are errors
	RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
bench-rust: ## criterion benchmarks of the core
	cargo bench -p netdecimal-core --bench ops
bench-rust-save: ## save a baseline
	cargo bench -p netdecimal-core --bench ops -- --save-baseline current
bench-rust-compare: ## compare with the saved baseline
	cargo bench -p netdecimal-core --bench ops -- --baseline current
bench-python: build ## Python-level benchmark (pure Python vs Rust vs decimal)
	$(PY) python/benchmarks/bench_python.py
bench-wire: build ## netdecimal.wire against plain orjson and json (orjson is information only: uv fetches it for this run, nothing is installed)
	$(PY) --with orjson python/benchmarks/bench_wire.py
bench-node: ## the TypeScript package: build, then the benchmark of the built package
	cd node && pnpm install --frozen-lockfile && pnpm build && pnpm bench --reporter=verbose
bench-all: bench-rust bench-python bench-wire bench-node ## every benchmark; the "bench" workflow runs this on GitHub runners
plot: build ## charts of the benchmarks into benchmarks/results/perf.png (run bench-rust first for the criterion data)
	$(PY) --with plotly --with kaleido benchmarks/plot.py
fuzz: ## libFuzzer targets, FUZZ_DURATION seconds each (nightly + cargo-fuzz)
	cd crates/netdecimal-core && for t in fuzz_parse fuzz_ops fuzz_fit fuzz_from_f64 fuzz_from_f64_exact fuzz_from_f32 fuzz_members fuzz_convert fuzz_bits fuzz_try_parse fuzz_parse_styles fuzz_format fuzz_json_read fuzz_json_write; do cargo +nightly fuzz run $$t -- -max_total_time=$(FUZZ_DURATION); done
deny: ## licenses and advisories
	cargo deny check
wheels: ## release wheels without Rust sources and without local paths (macOS arm64, Linux aarch64, Linux x86_64)
	rm -rf dist
	cd python && RUSTFLAGS="--remap-path-prefix=$(HOME)=/build --remap-path-prefix=$(CURDIR)=/src" VIRTUAL_ENV=$(CURDIR)/python/.venv $(MATURIN) build --release -o ../dist
	for t in aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu; do (cd python && PATH="$(CURDIR)/python/.venv/bin:$$PATH" RUSTFLAGS="--remap-path-prefix=$(HOME)=/build --remap-path-prefix=$(CURDIR)=/src" VIRTUAL_ENV=$(CURDIR)/python/.venv $(MATURIN) build --release --target $$t --zig --manylinux 2_17 -o ../dist); done
check-wheels: ## a delivered wheel must hold no Rust source and no local path
	@for w in dist/*.whl; do echo $$w; unzip -l $$w | grep -E '\.(rs|toml)$$' && echo "  SOURCE FOUND" || echo "  no Rust source"; unzip -p $$w 'netdecimal/_rs*' | strings | grep -E "$(HOME)|/Users/" && echo "  LOCAL PATH FOUND" || echo "  no local path"; done

node-build: ## build the TypeScript package (native addon and bundle)
	cd node && pnpm install --frozen-lockfile && pnpm build
node: ## build, type check and test the TypeScript package
	cd node && pnpm install --frozen-lockfile && pnpm build && pnpm typecheck && pnpm coverage
parity: build node-build ## compare Python and TypeScript with real .NET 8 and chart it (needs the .NET SDK, Chrome for the PNG, a built node/)
	dotnet build -c Release tools/live_oracle -p:OracleFramework=net8.0 -o target/oracle
	dotnet build -c Release tools/wire_oracle -o target/wire-oracle
	$(PY) --with plotly --with kaleido tools/parity/run.py --arithmetic-oracle target/oracle/Oracle.dll --json-oracle target/wire-oracle/WireOracle.dll
	$(PY) --with plotly --with kaleido tools/parity/plot.py

version: ## set the version everywhere before a release: make version V=1.2.3
	$(PY) tools/release/set_version.py $(V)

deps-update: ## new branch, update Rust/Python/npm dependencies, lint+test, commit, push, open a PR (LATEST=1 for npm majors, PUSH=0 to stop after the commit)
	tools/deps/update.sh
docs-site: ## API documentation of the Python and TypeScript packages into site/ (needs uv, pnpm)
	tools/docs/build.sh

# ─── Help ─────────────────────────────────────────────────────────────────────

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-15s\033[0m %s\n", $$1, $$2}'
