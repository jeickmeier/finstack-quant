"""Signed theta decompositions use native cashflows, horizons and valuation units."""

from datetime import date
from typing import Literal

from matplotlib.figure import Figure
from matplotlib.patches import Rectangle
import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, HazardCurve, MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import CapFloor, CdsOption, price_instrument

_DAY = date(2023, 12, 28)
_KEYS = ["theta", "theta_carry", "theta_roll_down", "theta_period_days"]


@pytest.fixture
def market() -> MarketContext:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", _DAY, 0.04, "act_365f"))
    market.insert(ForwardCurve.flat("USD-SOFR-3M", _DAY, 0.035, "act_365f"))
    market.insert(HazardCurve.flat("CORP-HAZARD", _DAY, 0.02, 0.4, "act_365f"))
    for key, vol in (("CDSOPT-VOL", 0.40), ("USD-CAPFLOOR-VOL", 0.20)):
        market.insert(VolSurface.flat(key, vol, secondary_axis="strike", quote_type="black_lognormal"))
    return market


@pytest.mark.parametrize("kind", ["cap", "floor"])
def test_theta_bridge_includes_settled_premium_and_native_horizon(
    market: MarketContext, kind: Literal["cap", "floor"]
) -> None:
    contract = (
        CapFloor.example().to_builder().rate_option_type(kind).premium(date(2023, 12, 29), Money(500.0, "USD")).build()
    )
    mark = price_instrument(contract, market, _DAY, metrics=_KEYS)
    assert mark["theta_carry"] == -500.0
    assert mark["theta"] == pytest.approx(mark["theta_carry"] + mark["theta_roll_down"])
    ax = Figure().subplots()
    ax.set_title("Premium settlement")
    assert plots.theta_bridge(mark, ax=ax) is ax
    assert ax.get_title() == "Premium settlement"
    assert ax.get_ylabel() == "USD over 1 day"
    bars = [bar for bar in ax.patches if isinstance(bar, Rectangle)]
    np.testing.assert_allclose(
        [bar.get_height() for bar in bars], [mark["theta_carry"], mark["theta_roll_down"], mark["theta"]]
    )
    np.testing.assert_allclose([bar.get_y() for bar in bars], [0, mark["theta_carry"], 0])


def test_theta_bridge_shows_cds_option_fractional_horizon_and_no_cash(market: MarketContext) -> None:
    option = CdsOption.example()
    mark = price_instrument(option, market, _DAY, metrics=_KEYS)
    assert mark["theta_carry"] == 0.0
    assert mark["theta_roll_down"] == mark["theta"]
    assert 0.0 < mark["theta_period_days"] < 1.0
    ax = plots.theta_bridge(mark, ax=Figure().subplots())
    assert ax.get_ylabel() == f"USD over {mark['theta_period_days']:g} days"
    bars = [bar for bar in ax.patches if isinstance(bar, Rectangle)]
    np.testing.assert_allclose([bar.get_height() for bar in bars], [0.0, mark["theta"], mark["theta"]])


def test_theta_bridge_rejects_missing_native_metrics_before_drawing(market: MarketContext) -> None:
    ax = Figure().subplots()
    pv = price_instrument(CdsOption.example(), market, _DAY, metrics=[])
    with pytest.raises(KeyError, match="theta_period_days"):
        plots.theta_bridge(pv, ax=ax)
    assert not ax.has_data()
