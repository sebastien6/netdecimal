#!/usr/bin/env bash
# Prints the members of System.Decimal on each runtime installed in ~/.dotnet-oracle (and the SDK's own), then writes the matrix.
# Usage: tools/members/run.sh WORKDIR     (needs the runtimes of tools/live_oracle, see testdata/README.md)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="${1:?folder for the build and the lists}"
dotnet build -c Release "$here" -o "$work/out" >/dev/null
export DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1
versions=()
for host in "$HOME/.dotnet-oracle/dotnet" /usr/bin/dotnet; do
  root="$(dirname "$(readlink -f "$host")")/shared/Microsoft.NETCore.App"
  [[ -d "$root" ]] || continue
  for v in $(ls "$root"); do
    [[ -f "$work/m$v.txt" ]] && continue
    "$host" exec --runtimeconfig "$work/out/Members.runtimeconfig.json" --fx-version "$v" "$work/out/Members.dll" > "$work/m$v.txt"
    versions+=("$v")
  done
done
python3 "$here/matrix.py" "$work" $(printf '%s\n' "${versions[@]}" | sort -V)
