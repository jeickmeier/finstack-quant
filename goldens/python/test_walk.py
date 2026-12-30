"""Coverage checks for the collected pricing and smile executions."""

from pathlib import Path

import pytest

from .runner import DATA_ROOTS, check_golden_inventory, discover_fixtures, pricing_fixtures


def test_driver_selectors_cover_both_data_trees() -> None:
    """Focused runs also check the complete inventory before loading any fixtures."""
    check_golden_inventory([*pricing_fixtures(), *discover_fixtures("models/sabr")])


def test_inventory_reports_missing_extra_and_repeated_paths(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    for domain in DATA_ROOTS:
        monkeypatch.setitem(DATA_ROOTS, domain, tmp_path)
        (tmp_path / domain).mkdir(parents=True)
    for path in ("pricing/fra.json", "pricing/swap.json", "models/sabr/smile.json"):
        (tmp_path / path).touch()

    with pytest.raises(pytest.UsageError) as exc:
        check_golden_inventory(["pricing/swap.json", "pricing/swap.json", "pricing/unknown.json"])
    message = str(exc.value)
    assert "missing=['models/sabr/smile.json', 'pricing/fra.json']" in message
    assert "extra=['pricing/unknown.json']" in message
    assert "duplicates={'pricing/swap.json': 2}" in message


def test_inventory_requires_each_data_root(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setitem(DATA_ROOTS, "pricing", tmp_path)
    with pytest.raises(pytest.UsageError, match="missing golden data root"):
        check_golden_inventory([])
