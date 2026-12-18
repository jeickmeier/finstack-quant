"""Theta holds market-held fixings at their as-of projections.

The Bloomberg SWPM SOFR OIS golden is valued on its effective date, so a
one-day theta crosses the SOFR fixing dated the valuation date. Rust owns the
convention; the same case runs in
``finstack-quant-wasm/tests/facade/theta_market_fixings.test.mjs``.
"""

from __future__ import annotations

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
from finstack_quant.valuations.instruments import price_instrument
from tests.golden.conftest import fixture_path
from tests.golden.runners.pricing_common import _resolve_market
from tests.golden.schema import GoldenFixture

AS_OF = "2026-05-04"
ROLLED = "2026-05-05"


def _golden() -> tuple[dict, MarketContext]:
    fixture = GoldenFixture.from_path(fixture_path("pricing/bloomberg/irs/usd_sofr_5y_receive_fixed_swpm.json"))
    return fixture.body["instrument"], _resolve_market(fixture.body["market"]).with_published_fixings(
        AS_OF, ["USD-SOFR"]
    )


def test_ois_theta_observes_the_same_day_sofr_fixing_at_the_as_of_forward() -> None:
    """Verify USD carry, both marks and the May 4 overnight projection independently."""
    instrument, market = _golden()
    opening = price_instrument(instrument, market, AS_OF, metrics=["theta"])
    scenario = ScenarioSpec("theta", [OperationSpec.time_roll_forward("1D", False, "calendar_days")])
    rolled = apply_scenario(scenario, market, AS_OF, instruments=[instrument])
    fixing = rolled.market.get_series("FIXING:USD-SOFR")
    # Offline NumPy simultaneous solve of the 26 Curve 490 quotes. Natural
    # cubic log DFs, QuantLib 1.43 US settlement and SOFR calendars, annual
    # ACT/360, one-day cutoff and two-day pay lag. Allow 1e-6 USD of solver
    # and summation error, 1e-12 in the annualized overnight rate.
    assert opening["theta"] == pytest.approx(-9.203105660475558, abs=1e-6, rel=0)
    assert opening.price == pytest.approx(-91334.64664727062, abs=1e-6, rel=0)
    assert fixing.get_value_exact(AS_OF) == pytest.approx(0.0362744934084791, abs=1e-12, rel=0)
    closing = price_instrument(instrument, rolled.market, ROLLED)
    assert closing.price == pytest.approx(-91343.8497529311, abs=1e-6, rel=0)


def test_rolled_pricing_still_requires_the_fixing() -> None:
    """Only theta observes the crossed fixing; ordinary pricing still raises ValueError."""
    instrument, market = _golden()
    with pytest.raises(ValueError, match="FIXING:USD-SOFR"):
        price_instrument(instrument, market.condition(ROLLED).with_published_fixings(ROLLED, ["USD-SOFR"]), ROLLED)
