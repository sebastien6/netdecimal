#!/usr/bin/env bash
# The API documentation site of the Python and TypeScript packages, into site/.
# Needs Rust, uv and pnpm. The same script runs locally (make docs-site) and in .github/workflows/docs.yml.
set -euo pipefail
cd "$(dirname "$0")/../.."
rm -rf site
mkdir -p site
cp tools/docs/index.html site/

# Python: pdoc imports the package, so build it first (into its own environment, not .venv).
export UV_PROJECT_ENVIRONMENT="$PWD/target/docs-venv"
uv sync --project python --locked --no-default-groups --group docs --no-build
uv run --project python --no-sync pdoc --docformat google --output-directory site/python netdecimal netdecimal.wire

# TypeScript: the sources import the declarations of the native module, so build that first.
(cd node && pnpm install --frozen-lockfile && pnpm build)
(cd tools/docs && pnpm install --frozen-lockfile)
tools/docs/node_modules/.bin/typedoc --tsconfig node/tsconfig.json --readme node/README.md \
  --name netdecimal --out site/typescript --treatWarningsAsErrors false \
  node/ts/index.ts node/ts/wire.ts
