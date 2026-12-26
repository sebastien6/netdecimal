
"""Compare .NET, Python and TypeScript implementations using identical inputs.

    python run.py --arithmetic-oracle Oracle.dll --json-oracle WireOracle.dll
                  [--baseline PYTHON] [--millions N]
                  [--dotnet-exe PATH --dotnet-root DIR --fx-version X.Y.Z
                   --dotnet-major N --out FILE]

Writes benchmarks/results/parity.json; plot.py draws it.

--baseline is the interpreter of an older netdecimal installation.
--fx-version selects the .NET runtime used by the oracles.
--dotnet-major selects the .NET version imitated by the packages.
"""

from __future__ import annotations

import argparse
import collections
import json
import math
import os
import re
import sys
import tempfile
from contextlib import ExitStack
from decimal import Decimal
from pathlib import Path
from typing import Callable, Sequence

from process import run, resolve_program


HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CHUNK = 500_000

PROGRAMS = re.compile(r"(dotnet|node|python[0-9.]*)(\.exe)?", re.IGNORECASE)


# ---------------------------------------------------------------------------
# Process execution
# ---------------------------------------------------------------------------

def execute(
    command: Sequence[str | Path],
    *,
    stdout_path: Path,
    stdin_path: Path | None = None,
    env: dict[str, str] | None = None,
) -> None:
    """Execute a command through process.py, redirecting files."""

    if not command:
        raise ValueError("empty command")

    with ExitStack() as stack:
        stdin = (
            stack.enter_context(stdin_path.open("rb"))
            if stdin_path is not None
            else None
        )
        stdout = stack.enter_context(stdout_path.open("wb"))

        run(
            command[0],
            command[1:],
            stdin=stdin,
            stdout=stdout,
            env=env,
        )


# ---------------------------------------------------------------------------
# Comparison
# ---------------------------------------------------------------------------

def known_difference(
    suite: str,
    line: str,
    want: str,
    dotnet: int,
) -> bool:
    """Recognise documented differences from the live-oracle helpers."""

    oracle_dir = str(ROOT / "tools" / "live_oracle")
    if oracle_dir not in sys.path:
        sys.path.insert(0, oracle_dir)

    if suite == "convert":
        import compare_convert

        _, kind, value = line.split("|")
        return compare_convert.known(kind, value, want, dotnet) is not None

    return False


def classify(
    suite: str,
    line: str,
    want: str,
    got: str,
    dotnet: int = 9,
) -> str:
    """Classify a contender's answer against the .NET oracle."""

    if want == "ERR:missing":
        return "not in this runtime"

    if got == want:
        return "identical"

    if suite == "styles":
        # .NET keeps the sign of a zero ("-0", "(0)"); this library has no negative zero (the one known difference)
        w = want.split("|")
        if len(w) == 4 and w[:3] == ["0", "0", "0"] and int(w[3]) < 0 and got == f"0|0|0|{int(w[3]) & 0x7FFFFFFF}":
            return "known difference"

    if suite in ("convert", "members", "bits"):
        return (
            "known difference"
            if known_difference(suite, line.rstrip("\n"), want, dotnet)
            else "different"
        )

    if suite in ("json", "format"):
        return "different"

    if want.startswith("ERR") or got.startswith("ERR"):
        return "different error"

    difference = Decimal(want.split("|")[0]).compare(
        Decimal(got.split("|")[0])
    )

    return (
        "same value, other scale"
        if difference.is_zero()
        else "different value"
    )


# ---------------------------------------------------------------------------
# Argument validation
# ---------------------------------------------------------------------------

def assembly(value: str) -> str:
    """Validate an existing .NET oracle assembly."""

    path = Path(value).expanduser().resolve()

    if path.suffix.lower() != ".dll" or not path.is_file():
        raise argparse.ArgumentTypeError(
            f"not an existing .dll: {value}"
        )

    return str(path)


def program(value: str) -> str:
    """Validate a dotnet, node or Python executable."""

    if not PROGRAMS.fullmatch(Path(value).name):
        raise argparse.ArgumentTypeError(
            f"unsupported program: {value!r}"
        )

    try:
        resolve_program(value)
    except (OSError, ValueError) as exc:
        raise argparse.ArgumentTypeError(str(exc)) from exc

    return value


def directory(value: str) -> str:
    """Validate an existing directory."""

    path = Path(value).expanduser().resolve()

    if not path.is_dir():
        raise argparse.ArgumentTypeError(
            f"not a directory: {value}"
        )

    return str(path)


def runtime_version(value: str) -> str:
    """Validate a runtime version such as 8.0.34 or 10.0.0-rc.1."""

    if not re.fullmatch(r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?", value):
        raise argparse.ArgumentTypeError(
            f"not a runtime version (like 8.0.34): {value}"
        )

    return value


def positive_millions(value: str) -> float:
    """Validate the requested number of millions of test cases."""

    try:
        number = float(value)
    except ValueError as exc:
        raise argparse.ArgumentTypeError(
            "millions must be a number"
        ) from exc

    if not math.isfinite(number) or number <= 0:
        raise argparse.ArgumentTypeError(
            "millions must be a finite number greater than zero"
        )

    return number


def positive_major(value: str) -> int:
    """Validate a positive .NET major version."""

    try:
        number = int(value)
    except ValueError as exc:
        raise argparse.ArgumentTypeError(
            "dotnet-major must be an integer"
        ) from exc

    if number <= 0:
        raise argparse.ArgumentTypeError(
            "dotnet-major must be positive"
        )

    return number


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()

    parser.add_argument(
        "--arithmetic-oracle",
        required=True,
        type=assembly,
    )
    parser.add_argument(
        "--json-oracle",
        required=True,
        type=assembly,
    )
    parser.add_argument(
        "--baseline",
        type=program,
        help="Python interpreter of an older netdecimal installation",
    )
    parser.add_argument(
        "--millions",
        type=positive_millions,
        default=5.0,
        help="arithmetic and cast cases; JSON documents are a fifth",
    )
    parser.add_argument(
        "--dotnet-exe",
        type=program,
        default="dotnet",
        help="dotnet host used to run the oracles",
    )
    parser.add_argument(
        "--node-exe",
        type=program,
        default="node",
        help="Node.js executable used for the TypeScript contender",
    )
    parser.add_argument(
        "--dotnet-root",
        type=directory,
        help="DOTNET_ROOT of the selected host",
    )
    parser.add_argument(
        "--fx-version",
        type=runtime_version,
        help="run the oracles on exactly this runtime version",
    )
    parser.add_argument(
        "--dotnet-major",
        type=positive_major,
        default=9,
        help="the .NET version the packages imitate for decimal/double casts",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=ROOT / "benchmarks" / "results" / "parity.json",
    )

    return parser.parse_args()


# ---------------------------------------------------------------------------
# Suites and contenders
# ---------------------------------------------------------------------------

def build_suites(
    args: argparse.Namespace,
    total: int,
) -> dict:
    """Describe each generator, oracle and requested number of cases."""

    live = ROOT / "tools" / "live_oracle"
    wire = ROOT / "tools" / "wire_oracle"

    return {
        "arithmetic": (
            args.arithmetic_oracle,
            total,
            lambda n, seed: [live / "gen.py", n, seed],
        ),
        "double": (
            args.arithmetic_oracle,
            total,
            lambda n, seed: [live / "gen_double.py", n, seed],
        ),
        "single": (
            args.arithmetic_oracle,
            total,
            lambda n, seed: [live / "gen_single.py", n, seed],
        ),
        "convert": (
            args.arithmetic_oracle,
            total // 5,
            lambda n, seed: [
                live / "gen_convert.py",
                n // 11 + 1,
                seed,
            ],
        ),
        "members": (
            args.arithmetic_oracle,
            total // 5,
            lambda n, seed: [
                live / "gen_members.py",
                n // 13 + 1,
                seed,
                "--no-negative-zero",
            ],
        ),
        "bits": (
            args.arithmetic_oracle,
            total // 5,
            lambda n, seed: [
                live / "gen_bits.py",
                n // 3 + 1,
                seed,
                "--no-negative-zero",
            ],
        ),
        "parse": (
            args.arithmetic_oracle,
            total // 5,  # one answer per generated text
            lambda n, seed: [str(ROOT / "tools/live_oracle/gen_parse.py"), n, seed, "--no-negative-zero"],
        ),
        "styles": (
            args.arithmetic_oracle,
            total // 5,  # one answer per generated text
            lambda n, seed: [
                live / "gen_styles.py",
                n,
                seed,
                "--no-negative-zero",
                # .NET Core 3.1 cannot load the ICU of the machine: the invariant culture only
                *(["--invariant-only"] if args.dotnet_major < 5 else []),
            ],
        ),
        "format": (
            args.arithmetic_oracle,
            total // 5,
            lambda n, seed: [
                live / "gen_format.py",
                n,
                seed,
                # .NET Core 3.1 cannot load the ICU of the machine: the invariant culture only
                *(["--invariant-only"] if args.dotnet_major < 5 else []),
            ],
        ),
        "json": (
            args.json_oracle,
            total // 5,
            lambda n, seed: [
                wire / "gen.py",
                n,
                seed,
            ],
        ),
    }


def build_contenders(
    args: argparse.Namespace,
    python_exe: Path,
    node_exe: Path,
) -> dict[str, list[str | Path]]:
    """Build the Python, TypeScript and optional baseline commands."""

    contenders: dict[str, list[str | Path]] = {
        "Python": [
            python_exe,
            HERE / "eval.py",
        ],
        "TypeScript": [
            node_exe,
            HERE / "eval.mjs",
        ],
    }

    if args.baseline:
        baseline_exe = resolve_program(args.baseline)
        contenders["Python (main)"] = [
            baseline_exe,
            HERE / "eval.py",
        ]

    return contenders


# ---------------------------------------------------------------------------
# Suite execution
# ---------------------------------------------------------------------------

def run_suite(
    suite: str,
    oracle: str,
    size: int,
    generate: Callable,
    contenders: dict[str, list[str | Path]],
    host: list[str | Path],
    python_exe: Path,
    dotnet_env: dict[str, str],
    contender_env: dict[str, str],
    dotnet_major: int,
    inputs: Path,
    expected: Path,
    answers: Path,
) -> dict:
    """Generate inputs, execute the oracle and compare every contender."""

    counts = {
        name: collections.Counter()
        for name in contenders
    }
    examples: dict = {}

    done = 0
    seed = 0

    while done < size:
        seed += 1
        n = min(CHUNK, size - done)

        # Generate the input vectors.
        generator_command = [
            python_exe,
            *generate(n, seed),
        ]

        execute(
            generator_command,
            stdout_path=inputs,
        )

        # Run the .NET oracle.
        execute(
            [*host, oracle],
            stdin_path=inputs,
            stdout_path=expected,
            env=dotnet_env,
        )

        # Run each contender and compare its output.
        for name, command in contenders.items():
            execute(
                [*command, suite],
                stdin_path=inputs,
                stdout_path=answers,
                env=contender_env,
            )

            with (
                inputs.open("r", encoding="utf-8") as input_file,
                expected.open("r", encoding="utf-8") as expected_file,
                answers.open("r", encoding="utf-8") as answers_file,
            ):
                for line, want, got in zip(
                    input_file,
                    expected_file,
                    answers_file,
                    strict=True,
                ):
                    kind = classify(
                        suite,
                        line,
                        want.rstrip("\n"),
                        got.rstrip("\n"),
                        dotnet_major,
                    )

                    counts[name][kind] += 1

                    if (
                        kind != "identical"
                        and suite != "json"
                        and kind != "not in this runtime"
                    ):
                        operation = line.split("|")[0]

                        examples.setdefault(
                            f"{name}: {kind}: {operation}",
                            [
                                line.strip(),
                                want.strip(),
                                got.strip(),
                            ],
                        )

        done += n

        print(
            suite,
            done,
            {name: dict(counter) for name, counter in counts.items()},
            flush=True,
        )

    # Count the actual lines compared. Some generators produce a few
    # more lines than the requested number of cases.
    first_counter = next(iter(counts.values()))
    compared = sum(first_counter.values())

    skipped = max(
        counter.get("not in this runtime", 0)
        for counter in counts.values()
    )

    results = {}

    for name, counter in counts.items():
        counter.pop("not in this runtime", None)
        results[name] = dict(counter)

    return {
        "cases": compared - skipped,
        "results": results,
        "examples": examples,
        **({"skipped": skipped} if skipped else {}),
    }


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

def main() -> int:
    """Run every suite and write the parity report."""

    args = parse_args()

    python_exe = resolve_program(sys.executable)
    dotnet_exe = resolve_program(args.dotnet_exe)
    node_exe = resolve_program(args.node_exe)

    # The culture tables (format, styles) need ICU: the invariant mode makes .NET refuse every culture. .NET Core 3.1 cannot load the ICU of a recent system.
    needs_invariant = args.fx_version is not None and args.fx_version.startswith(("3.", "2."))
    dotnet_env = {
        **os.environ,
        "DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1" if needs_invariant else "0",
        "DOTNET_NOLOGO": "1",
    }

    if args.dotnet_root:
        dotnet_env["DOTNET_ROOT"] = args.dotnet_root

    host: list[str | Path] = [
        dotnet_exe,
        *(
            ["--fx-version", args.fx_version]
            if args.fx_version
            else []
        ),
    ]

    contender_env = {
        **os.environ,
        "PARITY_DOTNET": str(args.dotnet_major),
    }

    total = int(args.millions * 1_000_000)

    suites = build_suites(args, total)
    contenders = build_contenders(
        args,
        python_exe,
        node_exe,
    )

    report: dict = {"suites": {}}

    with tempfile.TemporaryDirectory() as tmp:
        inputs, expected, answers = (
            Path(tmp) / name
            for name in ("inputs", "expected", "answers")
        )

        for suite, (oracle, size, generate) in suites.items():
            if size <= 0:
                continue

            print(f"\nRunning {suite}...", flush=True)

            report["suites"][suite] = run_suite(
                suite=suite,
                oracle=oracle,
                size=size,
                generate=generate,
                contenders=contenders,
                host=host,
                python_exe=python_exe,
                dotnet_env=dotnet_env,
                contender_env=contender_env,
                dotnet_major=args.dotnet_major,
                inputs=inputs,
                expected=expected,
                answers=answers,
            )

    output = args.out.expanduser()
    output.parent.mkdir(parents=True, exist_ok=True)

    output.write_text(
        json.dumps(report, indent=1) + "\n",
        encoding="utf-8",
    )

    print(f"\nReport written to: {output}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
