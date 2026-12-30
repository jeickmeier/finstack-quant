"""Shared pytest configuration for the Python binding tests."""

from __future__ import annotations

import pytest

SLOW_TEST_FILES = {
    "test_monte_carlo.py",
}


@pytest.hookimpl(tryfirst=True)
def pytest_collection_modifyitems(items: list[pytest.Item]) -> None:
    """Assign tiers before pytest deselects cases."""
    for item in items:
        if item.path.name in SLOW_TEST_FILES:
            item.add_marker(pytest.mark.slow)
