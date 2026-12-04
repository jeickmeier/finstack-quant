"""Coverage for the instrument factories the at-scale notebook loads."""

from __future__ import annotations

from datetime import date
import importlib.util
import json
from pathlib import Path
from types import ModuleType

import pytest

from finstack_quant.portfolio import Portfolio, Position


def _load_fixture_module() -> ModuleType:
    path = Path(__file__).parents[1] / "examples" / "notebooks" / "_shared" / "instrument_fixtures.py"
    spec = importlib.util.spec_from_file_location("notebook_instrument_fixtures", path)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


FIXTURES = _load_fixture_module()
FACTORY_NAMES = (
    "fixed_bond",
    "floating_bond",
    "term_loan",
    "revolver",
    "cds",
    "cds_index",
    "cds_tranche",
    "cds_option",
    "clo_deal",
    "abs_deal",
    "irs",
    "swaption",
    "ir_future",
    "spot_equity",
    "variance_swap",
    "fx_swap",
    "convertible_bond",
)


@pytest.mark.parametrize("factory_name", FACTORY_NAMES)
def test_notebook_instrument_factory_builds_a_position(factory_name: str) -> None:
    """Each factory returns a typed instrument and a label, and its book survives a round trip."""
    factory = getattr(FIXTURES, factory_name)
    instrument, label = factory(0, suffix="-P7")

    assert instrument.id.endswith("-0-P7")
    assert label

    portfolio = (
        Portfolio
        .builder(f"fixture-{factory_name}", "USD", date(2025, 1, 15))
        .entity("examples")
        .position(Position("position-0", instrument, 1.0, entity_id="examples"))
        .build()
    )
    reloaded = Portfolio.from_json(portfolio.to_json())

    assert len(reloaded) == 1
    assert reloaded.to_json() == portfolio.to_json()


def test_acme_bond_fixture_deserializes() -> None:
    instrument = FIXTURES.acme_bond()
    portfolio = {
        "id": "fixture-acme-bond",
        "as_of": "2026-03-01",
        "base_currency": "USD",
        "entities": {"examples": {"id": "examples"}},
        "positions": [
            {
                "position_id": "position-0",
                "entity_id": "examples",
                "instrument_id": instrument["spec"]["id"],
                "instrument_spec": instrument,
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    }

    loaded = Portfolio.from_json(json.dumps(portfolio))
    assert len(loaded) == 1
