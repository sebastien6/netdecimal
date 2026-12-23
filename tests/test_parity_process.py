"""tools/parity/process.py: only dotnet, node and python start, and an argument with a special character is refused."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

_spec = importlib.util.spec_from_file_location("process", Path(__file__).resolve().parents[1] / "tools" / "parity" / "process.py")
process = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(process)


def test_runs_python_and_keeps_the_venv_symlink(tmp_path: Path) -> None:
    script = tmp_path / "one.py"
    script.write_text("print(1)\n")
    result = process.run(sys.executable, [script], stdout=process.subprocess.PIPE)
    assert result.stdout.strip() == b"1"
    assert process.resolve_program(sys.executable) == Path(sys.executable).absolute()


@pytest.mark.parametrize("program", ["find", "/bin/sh", "/usr/bin/env", "rm", "pythonic", "node-gyp"])
def test_refuses_a_program_that_is_not_allowed(program: str) -> None:
    with pytest.raises(ValueError, match="not allowed"):
        process.resolve_program(program)


@pytest.mark.parametrize("argument", ["-c;rm -rf /", "a b", "$(id)", "`id`", "a|b", "x\ny", "a'b", '"a"', "a&b", ""])
def test_refuses_an_argument_with_a_special_character(argument: str) -> None:
    with pytest.raises(ValueError, match="invalid command-line argument"):
        process.run(sys.executable, [argument])


@pytest.mark.parametrize("argument", ["--fx-version", "8.0.34", "/tmp/a_b-c.d/x.dll", "--out=x:y+z@1", "C:/dir/x"])
def test_accepts_a_plain_argument(argument: str) -> None:
    assert process.SAFE_ARGUMENT.fullmatch(argument)


def test_a_failing_process_is_a_process_error(tmp_path: Path) -> None:
    script = tmp_path / "fail.py"
    script.write_text("raise SystemExit(3)\n")
    with pytest.raises(process.ProcessError):
        process.run(sys.executable, [script])
