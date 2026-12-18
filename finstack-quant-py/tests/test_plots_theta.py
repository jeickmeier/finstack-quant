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


@pytest.mark.parametrize(
    ("kind", "roll_down", "theta"),
    [
        ("cap", 441.76153951644665, -58.238460483553354),
        ("floor", 418.34372501430335, -81.65627498569665),
    ],
)
def test_theta_bridge_includes_settled_premium_and_native_horizon(
    market: MarketContext, kind: Literal["cap", "floor"], roll_down: float, theta: float
) -> None:
    contract = (
        CapFloor.example().to_builder().rate_option_type(kind).premium(date(2023, 12, 29), Money(500.0, "USD")).build()
    )
    mark = price_instrument(contract, market, _DAY, metrics=_KEYS)
    # Offline QuantLib 1.43 Black strip, twenty ACT/360 quarters, SOFR
    # resets and US Federal Reserve payments. USD tolerances allow for
    # summation and subtraction of the two marks across premium settlement.
    assert mark["theta_period_days"] == 1.0
    assert mark["theta_carry"] == -500.0
    assert mark["theta_roll_down"] == pytest.approx(roll_down, abs=1e-8)
    assert mark["theta"] == pytest.approx(theta, abs=1e-8)
    ax = Figure().subplots()
    ax.set_title("Premium settlement")
    assert plots.theta_bridge(mark, ax=ax) is ax
    assert ax.get_title() == "Premium settlement"
    assert ax.get_ylabel() == "USD over 1 day"
    bars = [bar for bar in ax.patches if isinstance(bar, Rectangle)]
    np.testing.assert_allclose([bar.get_height() for bar in bars], [-500.0, roll_down, theta], atol=1e-8, rtol=0)
    np.testing.assert_allclose([bar.get_y() for bar in bars], [0, -500.0, 0])


def test_theta_bridge_shows_cds_option_daily_diffusion_and_no_cash(market: MarketContext) -> None:
    option = CdsOption.example()
    mark = price_instrument(option, market, _DAY, metrics=_KEYS)
    # Independent NumPy 58-node Gauss-Legendre integration, Federal Reserve
    # settlement dates from QuantLib 1.43, 2% hazard, 40% recovery. Only
    # spread variance loses a day. Allow 1e-6 USD for quadrature and fitting.
    theta = -69.9329908148502
    assert mark["theta_carry"] == 0.0
    assert mark["theta"] == pytest.approx(theta, abs=1e-6)
    assert mark["theta_roll_down"] == pytest.approx(theta, abs=1e-6)
    assert mark["theta_period_days"] == 1.0
    ax = plots.theta_bridge(mark, ax=Figure().subplots())
    assert ax.get_ylabel() == "USD over 1 day"
    bars = [bar for bar in ax.patches if isinstance(bar, Rectangle)]
    np.testing.assert_allclose([bar.get_height() for bar in bars], [0.0, theta, theta], rtol=0, atol=1e-6)


def test_theta_bridge_rejects_missing_native_metrics_before_drawing(market: MarketContext) -> None:
    ax = Figure().subplots()
    pv = price_instrument(CdsOption.example(), market, _DAY, metrics=[])
    with pytest.raises(KeyError, match="theta_period_days"):
        plots.theta_bridge(pv, ax=ax)
    assert not ax.has_data()
