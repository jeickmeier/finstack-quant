"""Theta holds market-held fixings at their as-of projections.

The SOFR swap in ``sofr_swap_inputs.json`` is valued on its effective date, so a
one-day theta crosses the SOFR fixing dated the valuation date. Rust owns the
convention; the same case runs in
``finstack-quant-wasm/tests/facade/theta_market_fixings.test.mjs``.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.market_data import MarketContext, ScalarTimeSeries
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
from finstack_quant.valuations.instruments import price_instrument

INPUTS = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/sofr_swap_inputs.json"
AS_OF = "2026-05-04"
ROLLED = "2026-05-05"


def _inputs() -> tuple[dict, MarketContext]:
    inputs = json.loads(INPUTS.read_text())
    market = calibrate(inputs["envelope"]).market.with_published_fixings(AS_OF, ["USD-SOFR"])
    market.insert_series(ScalarTimeSeries("FIXING:USD-SOFR", [], "step", "error", "USD"))
    return inputs["instrument"], market


def test_ois_theta_observes_the_same_day_sofr_fixing_at_the_as_of_forward() -> None:
    """Verify USD carry, both marks and the May 4 overnight projection independently."""
    instrument, market = _inputs()
    opening = price_instrument(instrument, market, AS_OF, metrics=["theta"])
    scenario = ScenarioSpec(
        "theta",
        [
            OperationSpec.time_roll_forward(
                "1D",
                False,
                "calendar_days",
                {"fixings": "project", "volatility": "preserve", "carry": True, "hazard_rolls": []},
            )
        ],
    )
    rolled = apply_scenario(scenario, market, AS_OF, instruments=[instrument])
    fixing = rolled.market.get_series("FIXING:USD-SOFR")
    # Offline NumPy simultaneous solve of the 26 Curve 490 quotes. Natural
    # cubic log DFs, QuantLib 1.43 US settlement and SOFR calendars, annual
    # ACT/360, one-day cutoff and two-day pay lag. Allow 1e-6 USD of solver
    # and summation error, 1e-12 in the annualized overnight rate.
    assert opening["theta"] == pytest.approx(-9.203105660475558, abs=1e-6, rel=0)
    assert opening.price == pytest.approx(-91334.64664727062, abs=1e-6, rel=0)
    state = json.loads(fixing.to_json())
    assert state["observations"] == []
    assert state["model_fixings"][0]["as_of"] == AS_OF
    assert state["model_fixings"][0]["index_id"] == "USD-SOFR"
    assert fixing.get_value_exact(AS_OF) == pytest.approx(0.0362744934084791, abs=1e-12, rel=0)
    closing = price_instrument(instrument, rolled.market, ROLLED)
    assert closing.price == pytest.approx(-91343.8497529311, abs=1e-6, rel=0)


def test_rolled_pricing_still_requires_the_fixing() -> None:
    """Only theta observes the crossed fixing; ordinary pricing still raises ValueError."""
    instrument, market = _inputs()
    with pytest.raises(ValueError, match="FIXING:USD-SOFR"):
        price_instrument(instrument, market.condition(ROLLED).with_published_fixings(ROLLED, ["USD-SOFR"]), ROLLED)
