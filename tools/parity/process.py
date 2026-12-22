
from __future__ import annotations

import os
import re
import shutil
import subprocess
from pathlib import Path
from typing import Mapping, Sequence


class ProcessError(RuntimeError):
    """Raised when a subprocess cannot be started or fails."""


_ALLOWED_EXECUTABLES = {
    "dotnet",
    "node",
    "python",
    "python3",
    "python3.11",
    "python3.12",
    "python3.13",
}


def resolve_program(value: str | Path) -> Path:
    """Resolve an executable to an absolute path."""

    candidate = Path(value)

    if candidate.is_absolute() or candidate.parent != Path("."):
        resolved = candidate.expanduser().resolve()
    else:
        if candidate.name not in _ALLOWED_EXECUTABLES:
            raise ValueError(f"Executable not allowed: {value}")

        found = shutil.which(str(value))
        if found is None:
            raise FileNotFoundError(f"Executable not found: {value}")

        resolved = Path(found).resolve()

    if not resolved.is_file():
        raise FileNotFoundError(f"Executable does not exist: {resolved}")

    if os.name != "nt" and not os.access(resolved, os.X_OK):
        raise PermissionError(f"Not executable: {resolved}")

    return resolved


def run(
    executable: str | Path,
    arguments: Sequence[str | Path] = (),
    *,
    stdin=None,
    stdout=None,
    stderr=None,
    env: Mapping[str, str] | None = None,
    cwd: str | Path | None = None,
    timeout: float = 300,
) -> subprocess.CompletedProcess:
    """Run an executable without invoking a shell."""

    program = resolve_program(executable)

    command = [
        str(program),
        *(str(argument) for argument in arguments),
    ]

    try:
        return subprocess.run([
            command,
            stdin=stdin,
            stdout=stdout,
            stderr=stderr,
            env=dict(env) if env is not None else None,
            cwd=cwd,
            timeout=timeout,
            check=True,
            shell=False,
            close_fds=True,
            ])  # nosec B603

    except subprocess.CalledProcessError as exc:
        raise ProcessError(
            f"Process failed with exit code {exc.returncode}: "
            f"{program.name}"
        ) from exc

    except subprocess.TimeoutExpired as exc:
        raise ProcessError(
            f"Process timed out after {timeout}s: {program.name}"
        ) from exc


def run_to_file(
    executable: str | Path,
    arguments: Sequence[str | Path],
    output: Path,
    **kwargs,
) -> subprocess.CompletedProcess:
    """Run a process and redirect stdout to a file."""

    with output.open("wb") as stream:
        return run(
            executable,
            arguments,
            stdout=stream,
            **kwargs,
        )
