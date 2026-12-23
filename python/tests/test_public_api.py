"""A release may add to the public API; it may not take anything away. The record is ``tests/data/api_surface.json``."""

import json

import pytest

import api_surface


def test_nothing_was_removed_or_changed() -> None:
    recorded = json.loads(api_surface.RECORD.read_text())
    lost = api_surface.problems(recorded, api_surface.collect())
    assert not lost, "the public API lost something a user may rely on:\n  " + "\n  ".join(lost)


def test_checker_notices_a_removed_name() -> None:
    recorded = api_surface.collect()
    current = json.loads(json.dumps(recorded))
    current["netdecimal"]["__all__"].remove("mean")
    assert any("'mean'" in p for p in api_surface.problems(recorded, current))


def _fn(*params: tuple[str, str, bool]) -> dict[str, object]:
    return {"netdecimal": {"__all__": [], "functions": {"f": [list(p) for p in params]}}}


A = ("a", "POSITIONAL_OR_KEYWORD", False)
B = ("b", "POSITIONAL_OR_KEYWORD", True)


def test_checker_allows_an_optional_keyword_parameter() -> None:
    assert api_surface.problems(_fn(A, B), _fn(A, B, ("c", "KEYWORD_ONLY", True))) == []


def test_checker_notices_a_new_required_parameter() -> None:
    assert any("no default" in p for p in api_surface.problems(_fn(A, B), _fn(A, B, ("c", "POSITIONAL_OR_KEYWORD", False))))


def test_checker_notices_a_moved_parameter() -> None:
    assert any("moved" in p for p in api_surface.problems(_fn(A, B), _fn(B, A)))


def test_checker_notices_a_lost_default() -> None:
    assert any("lost its default" in p for p in api_surface.problems(_fn(A, B), _fn(A, ("b", "POSITIONAL_OR_KEYWORD", False))))


def test_checker_notices_an_enum_change() -> None:
    recorded = api_surface.collect()
    current = json.loads(json.dumps(recorded))
    current["netdecimal"]["enums"]["MidpointRounding"]["TO_EVEN"] = "banker"
    assert any("TO_EVEN" in p for p in api_surface.problems(recorded, current))


@pytest.mark.parametrize("name", ["NetDecimal", "NetDecimalPy"])
def test_both_backends_are_recorded(name: str) -> None:
    recorded = json.loads(api_surface.RECORD.read_text())
    assert name in recorded["netdecimal"]["classes"]
