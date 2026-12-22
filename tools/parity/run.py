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
# The only programs this tool starts (by file name, so a full path to one of them is fine).
PROGRAMS = re.compile(r"(dotnet|node|python[0-9.]*)(\.exe)?")


def run(
    command: list[str],
    stdin: Path,
    stdout: Path,
    env: dict | None = None,
) -> None:
    """Run an approved executable without shell interpretation."""
    if not command:
        raise ValueError("empty command")

    executable = str(command[0])

    # Only allow explicitly approved executable names.
    if not PROGRAMS.fullmatch(Path(executable).name):
        raise ValueError(f"unsupported executable: {executable!r}")

    # Resolve executable through PATH.
    resolved = shutil.which(executable)

    if resolved is None:
        raise FileNotFoundError(f"executable not found: {executable}")

    # Validate arguments.
    arguments = [str(arg) for arg in command[1:]]

    for argument in arguments:
        if not SAFE_ARGUMENT.fullmatch(argument):
            raise ValueError(f"invalid command-line argument: {argument!r}")

    with stdin.open("rb") as i, stdout.open("wb") as o:
        subprocess.run(
            [resolved, *arguments],
            stdin=i,
            stdout=o,
            check=True,
            env=env,
            shell=False,
        )


def known_difference(suite: str, line: str, want: str, dotnet: int) -> bool:
    """Whether a difference is one of the documented ones (README, "Known differences"): a zero has no sign here, and the two-rounding
    ``ToDouble`` of .NET 3.1 to 8 on an x64 machine without AVX-512. Both are recognised, not assumed, by the lab comparison scripts."""
    if str(ROOT / "tools" / "live_oracle") not in sys.path:
        sys.path.insert(0, str(ROOT / "tools" / "live_oracle"))
    if suite == "convert":
        import compare_convert

        _, kind, text = line.split("|")
        return compare_convert.known(kind, text, want, dotnet) is not None
    return False


def classify(suite: str, line: str, want: str, got: str, dotnet: int = 9) -> str:
    """Say how an answer compares with the one of .NET."""
    if want == "ERR:missing":
        return "not in this runtime"  # a member added in a later .NET (IsInteger ... CopySign are .NET 7): nothing to compare
    if got == want:
        return "identical"
    if suite in ("convert", "members", "bits", "parse"):
        return "known difference" if known_difference(suite, line.rstrip("\n"), want, dotnet) else "different"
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


def program(value: str) -> str:
    """A program this tool may start (dotnet, node or python), given by name or by path, that exists."""
    if not PROGRAMS.fullmatch(Path(value).name):
        raise argparse.ArgumentTypeError(f"unsupported program: {value!r}")

    if shutil.which(value) is None:
        raise argparse.ArgumentTypeError(f"program not found: {value!r}")

    return value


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
    p.add_argument(
        "--millions",
        type=float,
        default=5.0,
        help="arithmetic and cast cases; JSON documents are a fifth",
    )
    p.add_argument(
        "--dotnet-exe",
        default="dotnet",
        type=program,
        help="the dotnet host to run the oracles with",
    )
    p.add_argument("--dotnet-root", type=directory, help="DOTNET_ROOT of that host")
    p.add_argument(
        "--fx-version",
        type=runtime_version,
        help="run the oracles on exactly this runtime version",
    )
    p.add_argument(
        "--dotnet-major",
        type=int,
        default=9,
        help="the dotnet= the packages imitate for the (decimal)double cast",
    )
    p.add_argument(
        "--out", type=Path, default=ROOT / "benchmarks" / "results" / "parity.json"
    )
    args = p.parse_args()

    dotnet_env = {
        **os.environ,
        "DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1",
        "DOTNET_NOLOGO": "1",
    }
    if args.dotnet_root:
        dotnet_env["DOTNET_ROOT"] = args.dotnet_root
    host = [
        args.dotnet_exe,
        *(["--fx-version", args.fx_version] if args.fx_version else []),
    ]
    contender_env = {**os.environ, "PARITY_DOTNET": str(args.dotnet_major)}
    total = int(args.millions * 1_000_000)
    suites = {
        "arithmetic": (
            args.arithmetic_oracle,
            total,
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen.py"), n, seed],
        ),
        "double": (
            args.arithmetic_oracle,
            total,
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen_double.py"), n, seed],
        ),
        "convert": (
            args.arithmetic_oracle,
            total // 5,  # eleven answers per generated value
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen_convert.py"), n // 11 + 1, seed],
        ),
        "members": (
            args.arithmetic_oracle,
            total // 5,  # thirteen answers per generated value
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen_members.py"), n // 13 + 1, seed, "--no-negative-zero"],
        ),
        "bits": (
            args.arithmetic_oracle,
            total // 5,  # three answers per generated value
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen_bits.py"), n // 3 + 1, seed, "--no-negative-zero"],
        ),
        "parse": (
            args.arithmetic_oracle,
            total // 5,  # one answer per generated text
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen_parse.py"), n, seed, "--no-negative-zero"],
        ),
        "json": (
            args.json_oracle,
            total // 5,
            lambda n, seed: [str(ROOT / "tools/wire_oracle/gen.py"), n, seed],
        ),
    }
    contenders = {
        "Python": [sys.executable, str(HERE / "eval.py")],
        "TypeScript": ["node", str(HERE / "eval.mjs")],
    }
    if args.baseline:
        contenders["Python (main)"] = [args.baseline, str(HERE / "eval.py")]
    report: dict = {"suites": {}}
    with tempfile.TemporaryDirectory() as tmp:
        inputs, expected, answers = (
            Path(tmp) / n for n in ("inputs", "expected", "answers")
        )
        for suite, (oracle, size, generate) in suites.items():
            counts = {name: collections.Counter() for name in contenders}
            examples: dict = {}
            done = seed = 0
            while done < size:
                seed += 1
                n = min(CHUNK, size - done)
                with inputs.open("wb") as out:
                    subprocess.run(
                        [sys.executable, *map(str, generate(n, seed))],
                        stdout=out,
                        check=True,
                    )
                run([*host, oracle], inputs, expected, dotnet_env)
                for name, command in contenders.items():
                    run([*command, suite], inputs, answers, contender_env)
                    with inputs.open() as i, expected.open() as e, answers.open() as a:
                        for line, want, got in zip(i, e, a, strict=True):
                            kind = classify(
                                suite, line, want.rstrip("\n"), got.rstrip("\n"), args.dotnet_major
                            )
                            counts[name][kind] += 1
                            if kind != "identical" and suite != "json" and kind != "not in this runtime":
                                op = line.split("|")[0]
                                examples.setdefault(
                                    f"{name}: {kind}: {op}",
                                    [line.strip(), want.strip(), got.strip()],
                                )
                done += n
                print(suite, done, {k: dict(v) for k, v in counts.items()}, flush=True)
            compared = sum(next(iter(counts.values())).values())  # lines really compared (a generator may write a few more than asked)
            skipped = max(c.pop("not in this runtime", 0) for c in counts.values())
            for c in counts.values():
                c.pop("not in this runtime", None)
            report["suites"][suite] = {
                "cases": compared - skipped,
                "results": {k: dict(v) for k, v in counts.items()},
                "examples": examples,
                **({"skipped": skipped} if skipped else {}),
            }
    out = args.out
    out.write_text(json.dumps(report, indent=1) + "\n")
    print(out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
