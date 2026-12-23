"""Shared pytest fixtures: one seeded random generator for every test that needs random data.

A test asks for ``rng`` and says which seed it wants with a marker, so the seed is visible at the test and no test builds its own
generator::

    @pytest.mark.seed(42)
    def test_something(rng: random.Random) -> None: ...

Without the marker the seed is 0. ``make_rng`` builds a generator for a given seed, for the test that compares two seeds. The data is
seeded test data, never a secret: this is not a source of security-relevant randomness.
"""

from __future__ import annotations

import random
from collections.abc import Callable

import pytest

DEFAULT_SEED = 0


@pytest.fixture
def make_rng() -> Callable[[int], random.Random]:
    """Build a generator for a given seed."""
    return random.Random


@pytest.fixture
def rng(request: pytest.FixtureRequest, make_rng: Callable[[int], random.Random]) -> random.Random:
    """A generator seeded by the ``seed`` marker of the test (0 when the test has none)."""
    marker = request.node.get_closest_marker("seed")
    return make_rng(marker.args[0] if marker else DEFAULT_SEED)
