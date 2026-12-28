"""Runs the System.Text.Json writer oracle on every installed .NET runtime and tabulates how the runtimes differ.

    python run_all.py [COUNT] [SEED]      trees of tools/wire_oracle/gen.py, each under the four option sets

The oracle (StjOracle.csproj) is built once for .NET Core 3.1 and run with ``--fx-version`` on each runtime found in ~/.dotnet-oracle and in the system dotnet.
Prints, per runtime, how many cases are OK / ERR and how many differ from .NET 8, by option set. Output files go to --out (default: target/stj-oracle-runs).
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SETS = ["default", "relaxed", "string", "relaxed+string"]


def runtimes() -> dict[str, tuple[str, str]]:
    found: dict[str, tuple[str, str]] = {}
    for root in (Path.home() / ".dotnet-oracle", Path("/usr/lib/dotnet")):
        shared = root / "shared" / "Microsoft.NETCore.App"
        if shared.is_dir():
            for v in shared.iterdir():
                exe = root / "dotnet" if (root / "dotnet").exists() else Path("dotnet")
                found[v.name] = (str(exe), str(root))
    return dict(sorted(found.items(), key=lambda kv: [int(p) for p in kv[0].split(".")]))


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("count", nargs="?", type=int, default=20000)
    ap.add_argument("seed", nargs="?", type=int, default=1)
    ap.add_argument("--out", default=str(ROOT / "target" / "stj-oracle-runs"))
    ap.add_argument("--reference", default="8")
    args = ap.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    subprocess.run(["dotnet", "build", str(HERE / "StjOracle.csproj"), "-c", "Release", "-o", str(ROOT / "target" / "stj-oracle"), "-v", "q"], check=True)
    dll = ROOT / "target" / "stj-oracle" / "StjOracle.dll"
    trees = subprocess.run([sys.executable, str(ROOT / "tools/wire_oracle/gen.py"), str(args.count), str(args.seed)], check=True, capture_output=True, text=True).stdout.splitlines()
    cases = [(s, line) for line in trees for s in SETS]
    inp = out / "in.jsonl"
    inp.write_text("".join(json.dumps([s, json.loads(line)], separators=(",", ":")) + "\n" for s, line in cases))
    results: dict[str, list[str]] = {}
    for version, (exe, root) in runtimes().items():
        env = {**os.environ, "DOTNET_ROOT": root, "DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1"}
        with open(inp) as i, open(out / f"out_{version}.txt", "w") as o:
            subprocess.run([exe, "exec", "--fx-version", version, str(dll)], stdin=i, stdout=o, check=True, env=env)
        results[version] = (out / f"out_{version}.txt").read_text().splitlines()
        assert len(results[version]) == len(cases), version
    ref = next(v for v in results if v.startswith(args.reference + "."))
    print(f"{len(cases)} cases ({args.count} trees x {len(SETS)} option sets), reference .NET {ref}\n")
    print(f"{'runtime':10} " + " ".join(f"{s:>22}" for s in SETS))
    for version, lines in results.items():
        cells = []
        for s in SETS:
            idx = [n for n, (cs, _) in enumerate(cases) if cs == s]
            err = sum(lines[n].startswith("ERR") for n in idx)
            diff = sum(lines[n] != results[ref][n] for n in idx)
            cells.append(f"{err:6d} err {diff:6d} diff")
        print(f"{version:10} " + " ".join(f"{c:>22}" for c in cells))
    kinds = Counter(l.split(":")[1] for ls in results.values() for l in ls if l.startswith("ERR"))
    print("\nerror types:", dict(kinds))


if __name__ == "__main__":
    main()
