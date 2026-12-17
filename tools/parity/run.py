"""Feeds the same random inputs to real .NET, the Python package and the TypeScript package, and counts identical answers.

    python run.py --arithmetic-oracle Oracle.dll --json-oracle WireOracle.dll [--baseline PYTHON] [--millions N]

Writes benchmarks/results/parity.json; plot.py draws it. ``--baseline`` is the interpreter of an older netdecimal install.
"""

import argparse
import collections
import json
import subprocess
import sys
import tempfile
from decimal import Decimal
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CHUNK = 500_000


def run(command: list, stdin: Path, stdout: Path) -> None:
    """Run a command from one file into another."""
    with stdin.open("rb") as i, stdout.open("wb") as o:
        subprocess.run(command, stdin=i, stdout=o, check=True)


def classify(suite: str, line: str, want: str, got: str) -> str:
    """Say how an answer compares with the one of .NET."""
    if got == want:
        return "identical"
    if suite == "json":
        return "different"
    if want.startswith("ERR") or got.startswith("ERR"):
        return "different error"
    difference = Decimal(want.split("|")[0]).compare(Decimal(got.split("|")[0]))
    return "same value, other scale" if difference.is_zero() else "different value"


def main() -> int:
    """Run every suite and write parity.json."""
    p = argparse.ArgumentParser()
    p.add_argument("--arithmetic-oracle", required=True)
    p.add_argument("--json-oracle", required=True)
    p.add_argument("--baseline")
    p.add_argument("--millions", type=float, default=5.0, help="arithmetic and cast cases; JSON documents are a fifth")
    args = p.parse_args()
    total = int(args.millions * 1_000_000)
    suites = {
        "arithmetic": (args.arithmetic_oracle, total, lambda n, seed: [str(ROOT / "tools/live_oracle/gen.py"), n, seed]),
        "double": (args.arithmetic_oracle, total, lambda n, seed: [str(ROOT / "tools/live_oracle/gen_double.py"), n, seed]),
        "json": (args.json_oracle, total // 5, lambda n, seed: [str(ROOT / "tools/wire_oracle/gen.py"), n, seed]),
    }
    contenders = {"Python": [sys.executable, str(HERE / "eval.py")], "TypeScript": ["node", str(HERE / "eval.mjs")]}
    if args.baseline:
        contenders["Python (main)"] = [args.baseline, str(HERE / "eval.py")]
    report: dict = {"suites": {}}
    with tempfile.TemporaryDirectory() as tmp:
        inputs, expected, answers = (Path(tmp) / n for n in ("inputs", "expected", "answers"))
        for suite, (oracle, size, generate) in suites.items():
            counts = {name: collections.Counter() for name in contenders}
            examples: dict = {}
            done = seed = 0
            while done < size:
                seed += 1
                n = min(CHUNK, size - done)
                with inputs.open("wb") as out:
                    subprocess.run([sys.executable, *map(str, generate(n, seed))], stdout=out, check=True)
                run(["dotnet", oracle], inputs, expected)
                for name, command in contenders.items():
                    run([*command, suite], inputs, answers)
                    with inputs.open() as i, expected.open() as e, answers.open() as a:
                        for line, want, got in zip(i, e, a, strict=True):
                            kind = classify(suite, line, want.rstrip("\n"), got.rstrip("\n"))
                            counts[name][kind] += 1
                            if kind != "identical" and suite != "json":
                                op = line.split("|")[0]
                                examples.setdefault(f"{name}: {kind}: {op}", [line.strip(), want.strip(), got.strip()])
                done += n
                print(suite, done, {k: dict(v) for k, v in counts.items()}, flush=True)
            report["suites"][suite] = {"cases": size, "results": {k: dict(v) for k, v in counts.items()}, "examples": examples}
    out = ROOT / "benchmarks" / "results" / "parity.json"
    out.write_text(json.dumps(report, indent=1) + "\n")
    print(out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
