#!/usr/bin/env bash
# Update every dependency in one go: new branch, update, test, commit, push, open a pull request.
#   make deps-update               versions inside the ranges already declared (safe)
#   make deps-update LATEST=1      also let the npm packages jump to their latest major versions
#   make deps-update PUSH=0        stop after the commit (nothing leaves your machine)
# Covers: Rust (the workspace in crates/, the fuzz crate), Python (python/uv.lock), npm (node/, tools/docs).
# Not covered: GitHub Actions (Dependabot does those), pinned "==" versions in pyproject.toml, the NuGet oracle.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

LATEST="${LATEST:-0}"
PUSH="${PUSH:-1}"

[[ -z "$(git status --porcelain)" ]] || { echo "Working tree is not clean: commit or stash first." >&2; exit 1; }

start=$(git branch --show-current)
git fetch --quiet origin main
branch="chore/deps-$(date +%Y%m%d)"
git show-ref --quiet "refs/heads/$branch" && branch="$branch-$(date +%H%M)"

echo "==> New branch $branch from origin/main"
git switch --quiet -c "$branch" origin/main

echo "==> Update Rust (workspace, fuzz crate)"
cargo update
cargo update --manifest-path crates/netdecimal-core/fuzz/Cargo.toml

echo "==> Update Python (python/uv.lock)"
uv lock --project python --upgrade

echo "==> Update npm (node, tools/docs)"
if [[ "$LATEST" == 1 ]]; then flag="--latest"; else flag=""; fi
(cd node && pnpm update $flag)
(cd tools/docs && pnpm update $flag)

if git diff --quiet; then
  echo "Everything is already up to date. Nothing to do."
  git switch --quiet "${start:-main}"
  git branch --quiet -D "$branch"
  exit 0
fi
git diff --stat | tail -12

echo "==> Install the updated tools, then lint and test (Rust, Python, TypeScript)"
uv sync --project python --group dev --no-install-project --no-build
make lint
make test
make node
if command -v cargo-deny >/dev/null 2>&1; then make deny; else echo "(cargo-deny not installed: skipped)"; fi

echo "==> Commit"
git add -u
git commit --quiet -m "chore: update dependencies" -m "$(git diff --cached --stat | tail -15)"

if [[ "$PUSH" != 1 ]]; then
  echo "Committed on $branch. Not pushed (PUSH=0). Push with: git push -u origin $branch"
  exit 0
fi

echo "==> Push and open the pull request"
git push --quiet -u origin "$branch"
title="chore: update dependencies"
body="Rust, Python and npm dependencies updated within their declared ranges$([[ "$LATEST" == 1 ]] && echo ", npm to the latest majors"). Lint, Rust, Python and TypeScript tests passed locally before the push."
if command -v gh >/dev/null 2>&1; then
  gh pr create --base main --head "$branch" --title "$title" --body "$body"
else
  repo=$(git remote get-url origin | sed -E 's#^(git@github.com:|https://github.com/)##; s#\.git$##')
  echo "gh is not installed. Open the pull request: https://github.com/$repo/compare/main...$branch?expand=1"
fi
