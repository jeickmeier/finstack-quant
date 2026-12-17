"""Shared pytest configuration for the Python binding tests."""

from __future__ import annotations

from pathlib import Path

import pytest

SLOW_TEST_PATHS = {
    "golden",
}
SLOW_TEST_FILES = {
    "test_monte_carlo.py",
}


@pytest.hookimpl(tryfirst=True)
def pytest_collection_modifyitems(config: pytest.Config, items: list[pytest.Item]) -> None:
    """Check execution coverage and assign tiers before pytest deselects cases."""
    slow = pytest.mark.slow
    for item in items:
        path = item.path
        if path.name in SLOW_TEST_FILES or SLOW_TEST_PATHS.intersection(path.parts):
            item.add_marker(slow)

    # A partial file, node or subdirectory selection intentionally omits drivers.
    root = Path(__file__).resolve().parent
    if any(root.is_relative_to((config.invocation_params.dir / arg).resolve()) for arg in config.args):
        from .golden.conftest import check_golden_inventory

        paths = []
        for item in items:
            callspec = getattr(item, "callspec", None)
            if callspec is not None and "golden_path" in callspec.params:
                paths.append(callspec.params["golden_path"])
        check_golden_inventory(paths)
