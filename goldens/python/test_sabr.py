"""SABR smile goldens (closed-form vol generation, not instrument pricing)."""

from __future__ import annotations

from copy import deepcopy

import pytest

from .runner import DATA_ROOTS, discover_fixtures, run_golden, validate_fixture
from .schema import GoldenFixture


@pytest.mark.parametrize("golden_path", discover_fixtures("models/sabr"), ids=str)
def test_volatility_sabr_smile(golden_path: str) -> None:
    """Run every SABR smile fixture through the Python bindings."""
    run_golden(golden_path)


def test_sabr_strike_keys_must_match_expected() -> None:
    """Reject a fixture whose strikes and expected smile keys diverge."""
    path = DATA_ROOTS["models/sabr"] / "models/sabr/beta_half_smile.json"
    fixture = GoldenFixture.from_path(path)
    fixture.body = deepcopy(fixture.body)
    fixture.body["strikes"].pop()

    with pytest.raises(AssertionError, match="strike keys"):
        validate_fixture(path, fixture)
