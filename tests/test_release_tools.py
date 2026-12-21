"""The version rules of tools/release/set_version.py: stable and preview versions, and the two spellings of a preview."""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

_spec = importlib.util.spec_from_file_location(
    "set_version", Path(__file__).resolve().parents[1] / "tools" / "release" / "set_version.py"
)
set_version = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(set_version)


@pytest.mark.parametrize(
    ("current", "kind", "expected"),
    [
        ("1.3.4", "patch", "1.3.5"),
        ("1.3.4", "minor", "1.4.0"),
        ("1.3.4", "major", "2.0.0"),
        ("1.3.4", "preview", "1.4.0-preview.1"),
        ("1.4.0-preview.1", "preview", "1.4.0-preview.2"),
        ("1.4.0-preview.2", "minor", "1.4.0"),
    ],
)
def test_bump(current, kind, expected):
    assert set_version.bump(current, kind) == expected


@pytest.mark.parametrize(("current", "kind"), [("1.4.0-preview.1", "patch"), ("1.4.0-preview.1", "major")])
def test_a_preview_cannot_be_patched_or_majored(current, kind):
    with pytest.raises(SystemExit):
        set_version.bump(current, kind)


@pytest.mark.parametrize(
    ("version", "python"), [("1.4.0", "1.4.0"), ("1.4.0-preview.1", "1.4.0rc1"), ("2.0.0-preview.12", "2.0.0rc12")]
)
def test_python_spelling(version, python):
    assert set_version.pep440(version) == python


@pytest.mark.parametrize(
    "bad", ["1.4", "1.4.0-rc.1", "1.4.0-preview.0", "1.4.0-preview", "v1.4.0", "1.4.0rc1", "1.4.0-preview.01", ""]
)
def test_refuses_other_spellings(bad):
    with pytest.raises(SystemExit):
        set_version.parse(bad)


def test_the_python_spelling_is_what_pip_and_uv_normalise_to():
    packaging = pytest.importorskip("packaging.version")
    assert str(packaging.Version("1.4.0-preview.3")) == set_version.pep440("1.4.0-preview.3")
