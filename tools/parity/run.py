
"""Differential fuzzing against .NET, Python and TypeScript implementations.

Usage:
    python run.py \
        --arithmetic-oracle Oracle.dll \
        --json-oracle WireOracle.dll \
        [--baseline PYTHON] \
        [--millions N] \
        [--dotnet-exe PATH] \
        [--node-exe PATH] \
        [--dotnet-root DIR] \
        [--fx-version X.Y.Z] \
        [--dotnet-major N] \
        [--out FILE]

Writes benchmarks/results/parity.json; plot.py draws it.

--baseline compares against an older netdecimal installation.

--fx-version runs the .NET oracles using a specific installed runtime.
--dotnet-major specifies the runtime version the packages imitate
for decimal-to-double conversions.
"""

from __future__ import annotations

import argparse
import collections
import json
import math
import os
import re
import shutil
import subprocess  # nosec B404 - required for controlled process execution
import sys
import tempfile

from contextlib import ExitStack
from collections.abc import Callable, Mapping, Sequence
from decimal import Decimal
from pathlib import Path
from typing import Any, TypeAlias


# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent

CHUNK = 500_000

PROGRAM_PATTERN = re.compile(
    r"(?:dotnet|node|python(?:[0-9]+(?:\.[0-9]+)*)?)(?:\.exe)?",
    re.IGNORECASE,
)

RUNTIME_VERSION_PATTERN = re.compile(
    r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?"
)

Program: TypeAlias = Path
Environment: TypeAlias = Mapping[str, str]

Generator: TypeAlias = Callable[
    [int, int],
    Sequence[str | Path | int],
]

SuiteSpec: TypeAlias = tuple[
    Path,
    int,
    Generator,
]


# ---------------------------------------------------------------------------
# Process execution
# ---------------------------------------------------------------------------

def resolve_program(value: str) -> Program:
    """Resolve an approved executable to an absolute path.

    Supported executables:
        dotnet
        node
        python
        python3
        python3.12
        and their Windows .exe equivalents.

    Explicit paths are accepted when their executable filename is approved.
    """

    name = Path(value).name

    if not PROGRAM_PATTERN.fullmatch(name):
        raise ValueError(f"unsupported executable: {value!r}")

    resolved = shutil.which(value)

    if resolved is None:
        raise FileNotFoundError(
            f"executable not found: {value!r}"
        )

    path = Path(resolved).resolve(strict=True)

    if not path.is_file():
        raise ValueError(
            f"executable is not a regular file: {path}"
        )

    if os.name != "nt" and not os.access(path, os.X_OK):
        raise PermissionError(
            f"executable does not have execute permission: {path}"
        )

    return path


def program(value: str) -> Program:
    """Argparse validator for approved executable paths."""

    try:
        return resolve_program(value)
    except (ValueError, FileNotFoundError, PermissionError, OSError) as exc:
        raise argparse.ArgumentTypeError(str(exc)) from exc


def run_process(
    executable: Program,
    arguments: Sequence[str | Path | int],
    *,
    stdin: Path | None = None,
    stdout: Path | None = None,
    env: Environment | None = None,
    cwd: Path | None = None,
    timeout: float | None = None,
) -> None:
    """Execute a resolved executable without shell interpretation.

    Executable resolution and validation must happen before this function.

    Arguments are passed individually, never through a shell.
    """

    if not executable.is_absolute():
        raise ValueError(
            f"executable must be an absolute path: {executable}"
        )

    if not executable.is_file():
        raise FileNotFoundError(executable)

    command = [
        str(executable),
        *(str(argument) for argument in arguments),
    ]

    with ExitStack() as stack:
        input_file = (
            stack.enter_context(stdin.open("rb"))
            if stdin is not None
            else None
        )

        output_file = (
            stack.enter_context(stdout.open("wb"))
            if stdout is not None
            else None
        )

        subprocess.run(  # nosec B603 - validated executable, no shell
            command,
            stdin=input_file,
            stdout=output_file,
            stderr=None,
            check=True,
            shell=False,
            close_fds=True,
            env=dict(env) if env is not None else None,
            cwd=cwd,
            timeout=timeout,
        )


# ---------------------------------------------------------------------------
# Runtime and input validation
# ---------------------------------------------------------------------------

def assembly(text: str) -> Path:
    """Validate an existing .NET oracle assembly."""

    path = Path(text).resolve()

    if path.suffix.lower() != ".dll" or not path.is_file():
        raise argparse.ArgumentTypeError(
            f"not an existing .dll: {text}"
        )

    return path


def directory(text: str) -> Path:
    """Validate an existing directory."""

    path = Path(text).resolve()

    if not path.is_dir():
        raise argparse.ArgumentTypeError(
            f"not a directory: {text}"
        )

    return path


def runtime_version(text: str) -> str:
    """Validate a .NET runtime version."""

    if not RUNTIME_VERSION_PATTERN.fullmatch(text):
        raise argparse.ArgumentTypeError(
            f"not a runtime version (like 8.0.34): {text}"
        )

    return text


def positive_millions(text: str) -> float:
    """Validate the requested number of millions of cases."""

    try:
        value = float(text)
    except ValueError as exc:
        raise argparse.ArgumentTypeError(
            f"invalid number: {text}"
        ) from exc

    if not math.isfinite(value) or value < 0:
        raise argparse.ArgumentTypeError(
            "millions must be a finite non-negative number"
        )

    return value


def positive_major(text: str) -> int:
    """Validate a .NET major version."""

    try:
        value = int(text)
    except ValueError as exc:
        raise argparse.ArgumentTypeError(
            f"invalid .NET major version: {text}"
        ) from exc

    if value < 1:
        raise argparse.ArgumentTypeError(
            "dotnet-major must be positive"
        )

    return value


# ---------------------------------------------------------------------------
# Known runtime differences
# ---------------------------------------------------------------------------

def known_difference(
    suite: str,
    line: str,
    want: str,
    dotnet: int,
) -> bool:
    """Check whether a difference is documented and expected.

    See README, 'Known differences'.

    Includes signed-zero representation and the two-rounding ToDouble
    behavior of older .NET versions on certain x64 processors.
    """

    module_path = str(ROOT / "tools" / "live_oracle")

    if module_path not in sys.path:
        sys.path.insert(0, module_path)

    if suite == "convert":
        import compare_convert

        _, kind, text = line.split("|")

        return (
            compare_convert.known(
                kind,
                text,
                want,
                dotnet,
            )
            is not None
        )

    return False


def classify(
    suite: str,
    line: str,
    want: str,
    got: str,
    dotnet: int = 9,
) -> str:
    """Classify a result against the .NET reference."""

    if want == "ERR:missing":
        return "not in this runtime"

    if got == want:
        return "identical"

    if suite in ("convert", "members", "bits"):
        return (
            "known difference"
            if known_difference(
                suite,
                line.rstrip("\n"),
                want,
                dotnet,
            )
            else "different"
        )

    if suite == "json":
        return "different"

    if want.startswith("ERR") or got.startswith("ERR"):
        return "different error"

    difference = Decimal(
        want.split("|")[0]
    ).compare(
        Decimal(got.split("|")[0])
    )

    return (
        "same value, other scale"
        if difference.is_zero()
        else "different value"
    )


# ---------------------------------------------------------------------------
# Generator command definitions
# ---------------------------------------------------------------------------

LIVE_ORACLE = ROOT / "tools" / "live_oracle"
WIRE_ORACLE = ROOT / "tools" / "wire_oracle"


def arithmetic_generator(
    n: int,
    seed: int,
) -> Sequence[str | Path | int]:
    return [LIVE_ORACLE / "gen.py", n, seed]


def double_generator(
    n: int,
    seed: int,
) -> Sequence[str | Path | int]:
    return [LIVE_ORACLE / "gen_double.py", n, seed]


def convert_generator(
    n: int,
    seed: int,
) -> Sequence[str | Path | int]:
    return [
        LIVE_ORACLE / "gen_convert.py",
        n // 11 + 1,
        seed,
    ]


def members_generator(
    n: int,
    seed: int,
) -> Sequence[str | Path | int]:
    return [
        LIVE_ORACLE / "gen_members.py",
        n // 13 + 1,
        seed,
        "--no-negative-zero",
    ]


def bits_generator(
    n: int,
    seed: int,
) -> Sequence[str | Path | int]:
    return [
        LIVE_ORACLE / "gen_bits.py",
        n // 3 + 1,
        seed,
        "--no-negative-zero",
    ]


def json_generator(
    n: int,
    seed: int,
) -> Sequence[str | Path | int]:
    return [WIRE_ORACLE / "gen.py", n, seed]


def build_suites(
    arithmetic_oracle: Path,
    json_oracle: Path,
    total: int,
) -> dict[str, SuiteSpec]:
    """Build the suite definitions."""

    return {
        "arithmetic": (
            arithmetic_oracle,
            total,
            arithmetic_generator,
        ),
        "double": (
            arithmetic_oracle,
            total,
            double_generator,
        ),
        "convert": (
            arithmetic_oracle,
            total // 5,
            convert_generator,
        ),
        "members": (
            arithmetic_oracle,
            total // 5,
            members_generator,
        ),
        "bits": (
            arithmetic_oracle,
            total // 5,
            bits_generator,
        ),
        "json": (
            json_oracle,
            total // 5,
            json_generator,
        ),
    }


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def parse_args(
    argv: Sequence[str] | None = None,
) -> argparse.Namespace:
    """Parse command-line arguments."""

    parser = argparse.ArgumentParser(
        description=(
            "Differential fuzzing against .NET, Python and TypeScript."
        )
    )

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
        help="Python interpreter of an older netdecimal installation.",
    )

    parser.add_argument(
        "--millions",
        type=positive_millions,
        default=5.0,
        help="Arithmetic and cast cases; JSON documents are a fifth.",
    )

    parser.add_argument(
        "--dotnet-exe",
        default="dotnet",
        type=program,
        help="The dotnet host used to execute the oracles.",
    )

    parser.add_argument(
        "--node-exe",
        default="node",
        type=program,
        help="The Node.js executable used for TypeScript evaluation.",
    )

    parser.add_argument(
        "--dotnet-root",
        type=directory,
        help="DOTNET_ROOT of the selected .NET host.",
    )

    parser.add_argument(
        "--fx-version",
        type=runtime_version,
        help="Run the oracles using exactly this runtime version.",
    )

    parser.add_argument(
        "--dotnet-major",
        type=positive_major,
        default=9,
        help="The dotnet= version the packages imitate for decimal-to-double.",
    )

    parser.add_argument(
        "--out",
        type=Path,
        default=ROOT / "benchmarks" / "results" / "parity.json",
        help="Output JSON report path.",
    )

    return parser.parse_args(argv)


# ---------------------------------------------------------------------------
# Environment configuration
# ---------------------------------------------------------------------------

def build_environments(
    dotnet_root: Path | None,
    dotnet_major: int,
) -> tuple[dict[str, str], dict[str, str]]:
    """Build controlled child-process environments."""

    dotnet_env = {
        **os.environ,
        "DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1",
        "DOTNET_NOLOGO": "1",
    }

    if dotnet_root is not None:
        dotnet_env["DOTNET_ROOT"] = str(dotnet_root)

    contender_env = {
        **os.environ,
        "PARITY_DOTNET": str(dotnet_major),
    }

    return dotnet_env, contender_env


# ---------------------------------------------------------------------------
# Differential execution
# ---------------------------------------------------------------------------

def compare_outputs(
    *,
    suite: str,
    inputs: Path,
    expected: Path,
    answers: Path,
    dotnet_major: int,
    counts: collections.Counter[str],
    examples: dict[str, list[str]],
    contender: str,
) -> None:
    """Compare one contender's output with the oracle output."""

    with (
        inputs.open(encoding="utf-8") as input_file,
        expected.open(encoding="utf-8") as expected_file,
        answers.open(encoding="utf-8") as answers_file,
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

            counts[kind] += 1

            if (
                kind != "identical"
                and suite != "json"
                and kind != "not in this runtime"
            ):
                operation = line.split("|")[0]

                examples.setdefault(
                    f"{contender}: {kind}: {operation}",
                    [
                        line.strip(),
                        want.strip(),
                        got.strip(),
                    ],
                )


def run_suite(
    *,
    suite: str,
    oracle: Path,
    size: int,
    generate: Generator,
    python: Program,
    dotnet: Program,
    dotnet_arguments: Sequence[str],
    contenders: dict[str, tuple[Program, Sequence[str | Path]]],
    inputs: Path,
    expected: Path,
    answers: Path,
    dotnet_env: Environment,
    contender_env: Environment,
    dotnet_major: int,
) -> dict[str, Any]:
    """Execute a complete differential fuzzing suite."""

    counts: dict[str, collections.Counter[str]] = {
        name: collections.Counter()
        for name in contenders
    }

    examples: dict[str, list[str]] = {}

    done = 0
    seed = 0

    while done < size:
        seed += 1
        n = min(CHUNK, size - done)

        # Generate the input dataset.
        run_process(
            python,
            generate(n, seed),
            stdout=inputs,
        )

        # Obtain the real .NET reference results.
        run_process(
            dotnet,
            [*dotnet_arguments, oracle],
            stdin=inputs,
            stdout=expected,
            env=dotnet_env,
        )

        # Compare each implementation against the oracle.
        for name, (executable, arguments) in contenders.items():
            run_process(
                executable,
                [*arguments, suite],
                stdin=inputs,
                stdout=answers,
                env=contender_env,
            )

            compare_outputs(
                suite=suite,
                inputs=inputs,
                expected=expected,
                answers=answers,
                dotnet_major=dotnet_major,
                counts=counts[name],
                examples=examples,
                contender=name,
            )

        done += n

        print(
            suite,
            done,
            {
                name: dict(counter)
                for name, counter in counts.items()
            },
            flush=True,
        )

    # The first contender determines how many lines were actually compared.
    compared = sum(
        next(iter(counts.values())).values()
    )

    skipped = max(
        counter.get("not in this runtime", 0)
        for counter in counts.values()
    )

    results: dict[str, dict[str, int]] = {}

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

def main(
    argv: Sequence[str] | None = None,
) -> int:
    """Run all suites and write the parity report."""

    args = parse_args(argv)

    python = Path(sys.executable).resolve(strict=True)

    dotnet = args.dotnet_exe
    node = args.node_exe

    dotnet_env, contender_env = build_environments(
        args.dotnet_root,
        args.dotnet_major,
    )

    dotnet_arguments = (
        ["--fx-version", args.fx_version]
        if args.fx_version
        else []
    )

    total = int(args.millions * 1_000_000)

    suites = build_suites(
        args.arithmetic_oracle,
        args.json_oracle,
        total,
    )

    contenders: dict[
        str,
        tuple[Program, Sequence[str | Path]],
    ] = {
        "Python": (
            python,
            [HERE / "eval.py"],
        ),
        "TypeScript": (
            node,
            [HERE / "eval.mjs"],
        ),
    }

    if args.baseline is not None:
        contenders["Python (main)"] = (
            args.baseline,
            [HERE / "eval.py"],
        )

    report: dict[str, Any] = {
        "suites": {},
    }

    with tempfile.TemporaryDirectory(
        prefix="netdecimal-parity-"
    ) as tmp:
        directory_path = Path(tmp)

        inputs = directory_path / "inputs"
        expected = directory_path / "expected"
        answers = directory_path / "answers"

        for suite, (oracle, size, generate) in suites.items():
            report["suites"][suite] = run_suite(
                suite=suite,
                oracle=oracle,
                size=size,
                generate=generate,
                python=python,
                dotnet=dotnet,
                dotnet_arguments=dotnet_arguments,
                contenders=contenders,
                inputs=inputs,
                expected=expected,
                answers=answers,
                dotnet_env=dotnet_env,
                contender_env=contender_env,
                dotnet_major=args.dotnet_major,
            )

    out = args.out.resolve()

    out.parent.mkdir(
        parents=True,
        exist_ok=True,
    )

    out.write_text(
        json.dumps(report, indent=1) + "\n",
        encoding="utf-8",
    )

    print(out)

    return 0


if __name__ == "__main__":
    sys.exit(main())
