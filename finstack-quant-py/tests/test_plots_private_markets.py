"""Compare private market charts with native events, marks and case valuations."""

from __future__ import annotations

from datetime import date

from matplotlib.container import BarContainer
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.reporting import plots
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    Basket,
    Bond,
    LeveredRealEstateEquity,
    PrivateMarketsFund,
    RealEstateAsset,
    price_instrument,
)


def test_fund_schedule_keeps_gross_event_types_and_direction() -> None:
    fund = PrivateMarketsFund.example()
    ax = Figure().subplots()
    ax.set_title("Gross before carry")
    assert plots.fund_cashflows(fund, ax=ax) is ax
    assert ax.get_title() == "Gross before carry"
    calls, proceeds, distributions = ax.lines[:3]
    assert np.asarray(calls.get_xdata()).tolist() == [date(2024, 1, 15), date(2024, 6, 15)]
    assert np.asarray(calls.get_ydata()).tolist() == [-5_000_000, -2_000_000]
    assert np.asarray(proceeds.get_xdata()).tolist() == [date(2026, 3, 1)]
    assert np.asarray(distributions.get_xdata()).tolist() == [date(2027, 1, 1)]
    assert np.asarray(distributions.get_ydata()).tolist() == [4_000_000]
    with pytest.raises(ValueError, match="no events"):
        plots.fund_cashflows(fund.to_builder().events([]).build(), ax=ax)


def test_lp_multiples_keep_dated_marks_and_coincide_at_zero_nav() -> None:
    fund = PrivateMarketsFund.example()
    final = fund.to_builder().discount_curve_id(None).unrealized_nav(Money(0, "USD")).build()
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.05, "act_365f"))
    metrics = ["dpi_lp", "tvpi_lp"]
    interim = price_instrument(fund, market, "2026-03-01", metrics=metrics)
    exit_mark = price_instrument(final, market, "2027-01-01", metrics=metrics)
    ax = Figure().subplots()
    assert plots.fund_multiples([exit_mark, interim], ax=ax) is ax
    dpi, tvpi = ax.lines[:2]
    assert np.asarray(dpi.get_xdata()).tolist() == [interim.as_of, exit_mark.as_of]
    assert dpi.get_drawstyle() == "steps-post"
    assert dpi.get_ydata() == pytest.approx([interim["dpi_lp"], exit_mark["dpi_lp"]])
    assert tvpi.get_ydata() == pytest.approx([interim["tvpi_lp"], exit_mark["dpi_lp"]])
    with pytest.raises(ValueError, match="per date"):
        plots.fund_multiples([interim, interim], ax=ax)
    with pytest.raises(ValueError, match="instrument"):
        plots.fund_multiples([], ax=ax)
    with pytest.raises(KeyError, match="tvpi_lp"):
        plots.fund_multiples([price_instrument(final, market, "2027-01-01", metrics=["dpi_lp"])], ax=ax)


def test_property_schedule_keeps_off_cycle_and_same_day_capex() -> None:
    asset = RealEstateAsset.example()
    costs: list[tuple[date | str, float]] = [(date(2026, 1, 1), 5_000.0), (date(2027, 4, 15), 11_000.0)]
    improved = asset.to_builder().capex_schedule(costs).build()
    left, right = Figure().subplots(1, 2)
    assert plots.property_cashflows(improved, ax=left) is left
    noi, capex = left.lines[:2]
    assert np.asarray(noi.get_ydata()).tolist() == [v for _, v in asset.noi_schedule]
    assert np.asarray(capex.get_xdata()).tolist() == [d for d, _ in costs]
    assert np.asarray(capex.get_ydata()).tolist() == [-5_000.0, -11_000.0]
    assert plots.property_cashflows(asset, ax=right).get_legend_handles_labels()[1] == ["NOI"]


def test_property_coverage_uses_engine_minima_in_case_order() -> None:
    keys = ["real_estate::dscr_min", "real_estate::dscr_min_interest_only"]
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.05, "act_365f"))

    def case(name: str, size: int, day: str) -> ValuationResult:
        bond = Bond.example_amortizing().to_builder().notional(Money(size, "USD")).build()
        debt: list[dict[str, object]] = [{"type": "bond", "spec": bond.to_dict()}]
        equity = LeveredRealEstateEquity.example().to_builder().id(name).financing(debt).build()
        return price_instrument(equity, market, day, metrics=keys)

    cases = [case("High", 1_100_000, "2025-01-01"), case("Base", 750_000, "2025-01-01")]
    ax = Figure().subplots()
    assert plots.property_coverage(cases, ax=ax) is ax
    assert [t.get_text() for t in ax.get_xticklabels()] == ["High", "Base"]
    for key, bars in zip(keys, ax.containers, strict=True):
        assert isinstance(bars, BarContainer)
        assert bars.datavalues == pytest.approx([r[key] for r in cases])
    assert ax.lines[0].get_ydata() == [1, 1]
    with pytest.raises(ValueError, match="distinct"):
        plots.property_coverage([cases[0], cases[0]], ax=ax)
    with pytest.raises(ValueError, match="valuation date"):
        plots.property_coverage([*cases, case("Earlier", 750_000, "2024-06-01")], ax=ax)


def test_basket_weights_and_funded_shifts_keep_independent_units() -> None:
    basket = Basket.example()
    market = MarketContext().insert_price("AAPL-SPOT", 185, "USD").insert_price("UST10Y-PRICE", 98.5, "USD")
    result = price_instrument(basket, market, "2025-01-01", metrics=["weight_risk", "basket_mark_shock"])
    weights, risks = Figure().subplots(1, 2)
    assert plots.basket_weights(basket, ax=weights) is weights
    assert [t.get_text() for t in weights.get_yticklabels()] == ["BOND-UST10", "EQ-AAPL"]
    assert [p.get_width() for p in weights.patches] == [0.4, 0.6]
    assert weights.xaxis.get_major_formatter().xmax == 1
    plots.metric_buckets(result, "weight_risk", ax=risks)
    assert sorted(p.get_width() for p in risks.patches) == pytest.approx([-8650, 8650])
    constituents = basket.constituents
    constituents[0]["units"] = 10
    physical = basket.to_builder().constituents(constituents).build()
    with pytest.raises(ValueError, match="explicit units"):
        plots.basket_weights(physical, ax=weights)
