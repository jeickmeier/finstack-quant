"""Tiers and execution coverage of the goldens."""

from __future__ import annotations

from pathlib import Path

import pytest

from .runner import check_golden_inventory

ROOT = Path(__file__).resolve().parent
SLOW_TEST_FILES = {"test_pricing.py"}


@pytest.hookimpl(tryfirst=True)
def pytest_collection_modifyitems(config: pytest.Config, items: list[pytest.Item]) -> None:
    """Check execution coverage and assign tiers before pytest deselects cases."""
    goldens = [item for item in items if item.path.is_relative_to(ROOT)]
    for item in goldens:
        if item.path.name in SLOW_TEST_FILES:
            item.add_marker(pytest.mark.slow)

    # A partial file, node or subdirectory selection intentionally omits drivers.
    if any(ROOT.is_relative_to((config.invocation_params.dir / arg).resolve()) for arg in config.args):
        executions = []
        for item in goldens:
            callspec = getattr(item, "callspec", None)
            if callspec is not None and "golden_path" in callspec.params:
                executions.append((callspec.params["golden_path"], callspec.id))
        check_golden_inventory([path for path, _ in executions])
        for relative_path, case_id in executions:
            if case_id != relative_path:
                raise pytest.UsageError(f"golden ID {case_id!r} must be the fixture path {relative_path!r}")
