"""Feeds the same random inputs to real .NET, the Python package and the TypeScript package, and counts identical answers.

    python run.py --arithmetic-oracle Oracle.dll --json-oracle WireOracle.dll [--baseline PYTHON] [--millions N]
                  [--dotnet-exe PATH --dotnet-root DIR --fx-version X.Y.Z --dotnet-major N --out FILE]

Writes benchmarks/results/parity.json; plot.py draws it. ``--baseline`` is the interpreter of an older netdecimal install.
The options of the second line compare against one chosen .NET runtime instead of the ``dotnet`` on the PATH (see per_runtime.py):
``--fx-version`` runs the oracles on that runtime and ``--dotnet-major`` is the ``dotnet=`` the packages imitate for the cast.
"""

import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from decimal import Decimal
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CHUNK = 500_000


SAFE_ARGUMENT = re.compile(r"[A-Za-z0-9._\-/@:+=]+")
PROGRAMS = re.compile(r"(dotnet|node|python[0-9.]*)(\.exe)?")  # the only programs this tool starts


def run(command: list, stdin: Path, stdout: Path, env: dict | None = None) -> None:
    """Run a command from one file into another; arguments must be plain path or option text."""
    if not command or not PROGRAMS.fullmatch(Path(str(command[0])).name):
        raise ValueError(f"not a program this tool starts (dotnet, node or python): {command[:1]!r}")
    for argument in command:
        if not SAFE_ARGUMENT.fullmatch(str(argument)):
            raise ValueError(f"unsafe command-line argument: {argument!r}")
    with stdin.open("rb") as i, stdout.open("wb") as o:
        subprocess.run(command, stdin=i, stdout=o, check=True, env=env, shell=False)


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


def assembly(text: str) -> str:
    """An existing .NET assembly (the oracles), as an absolute path."""
    path = Path(text).resolve()
    if path.suffix != ".dll" or not path.is_file():
        raise argparse.ArgumentTypeError(f"not an existing .dll: {text}")
    return str(path)


def program(text: str) -> str:
    """A program that exists (found on the PATH or given as a path), as an absolute path."""
    found = shutil.which(text)
    if not found:
        raise argparse.ArgumentTypeError(f"not an executable program: {text}")
    return str(Path(found).resolve())


def directory(text: str) -> str:
    """An existing directory, as an absolute path."""
    path = Path(text).resolve()
    if not path.is_dir():
        raise argparse.ArgumentTypeError(f"not a directory: {text}")
    return str(path)


def runtime_version(text: str) -> str:
    """A runtime version such as 8.0.34 or 10.0.0-rc.1."""
    if not re.fullmatch(r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?", text):
        raise argparse.ArgumentTypeError(f"not a runtime version (like 8.0.34): {text}")
    return text


def main() -> int:
    """Run every suite and write parity.json."""
    p = argparse.ArgumentParser()
    p.add_argument("--arithmetic-oracle", required=True, type=assembly)
    p.add_argument("--json-oracle", required=True, type=assembly)
    p.add_argument("--baseline", type=program)
    p.add_argument("--millions", type=float, default=5.0, help="arithmetic and cast cases; JSON documents are a fifth")
    p.add_argument("--dotnet-exe", default="dotnet", type=program, help="the dotnet host to run the oracles with")
    p.add_argument("--dotnet-root", type=directory, help="DOTNET_ROOT of that host")
    p.add_argument("--fx-version", type=runtime_version, help="run the oracles on exactly this runtime version")
    p.add_argument("--dotnet-major", type=int, default=9, help="the dotnet= the packages imitate for the (decimal)double cast")
    p.add_argument("--out", type=Path, default=ROOT / "benchmarks" / "results" / "parity.json")
    args = p.parse_args()
    dotnet_env = {**os.environ, "DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1", "DOTNET_NOLOGO": "1"}
    if args.dotnet_root:
        dotnet_env["DOTNET_ROOT"] = args.dotnet_root
    host = [args.dotnet_exe, *(["--fx-version", args.fx_version] if args.fx_version else [])]
    contender_env = {**os.environ, "PARITY_DOTNET": str(args.dotnet_major)}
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
                run([*host, oracle], inputs, expected, dotnet_env)
                for name, command in contenders.items():
                    run([*command, suite], inputs, answers, contender_env)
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
    out = args.out
    out.write_text(json.dumps(report, indent=1) + "\n")
    print(out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
