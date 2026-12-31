"""Verify credit charts preserve native units, signs, dates and strike conventions."""

from __future__ import annotations

from datetime import date

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.patches import Rectangle
import numpy as np
import pytest

from finstack_quant import reporting
from finstack_quant.core.market_data import (
    BaseCorrelationCurve,
    CreditIndexData,
    DiscountCurve,
    HazardCurve,
    MarketContext,
    VolSurface,
)
from finstack_quant.core.money import Money
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import CdsIndex, CdsOption, CdsTranche, CreditDefaultSwap, price_instrument

_TODAY = date(2025, 1, 15)
_CDS_METRICS = ["par_spread", "premium_leg_pv", "protection_leg_pv"]


@pytest.fixture
def market() -> MarketContext:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", _TODAY, 0.04, "act_365f"))
    hazard = HazardCurve.flat("CORP-HAZARD", _TODAY, 0.02, 0.4, "act_365f")
    index = HazardCurve.flat("CDX.NA.IG.HAZARD", _TODAY, 0.015, 0.4, "act_365f")
    corr = BaseCorrelationCurve("CDX-BC", [(3.0, 0.20), (7.0, 0.25), (100.0, 0.50)])
    vol = VolSurface.flat("CDSOPT-VOL", 0.40, secondary_axis="strike", quote_type="black_lognormal")
    market.insert(hazard).insert(index).insert(corr).insert(vol)
    binding = {
        "series": 42,
        "index_version": 1,
        "maturity": "2029-12-20",
        "market_origin": "2025-01-15",
        "curve_id": "CDX-BC",
        "quote_ids": [],
        "copula_fingerprint": "sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f",
    }
    return market.insert_credit_index(index.id, CreditIndexData(125, 0.4, index, corr, [binding]))


def _index_at(as_of: date) -> CdsIndex:
    return CdsIndex.example().to_builder().settlement({"as_of": as_of.isoformat(), "events": [], "earned": []}).build()


def test_cds_legs_keep_gross_amounts_and_signed_values(market: MarketContext) -> None:
    cds = CreditDefaultSwap.example()
    seller = cds.to_builder().id("Seller").side("receive").build()
    results = [
        price_instrument(trade, market, _TODAY, metrics=_CDS_METRICS) for trade in [cds, seller, _index_at(_TODAY)]
    ]
    fig = Figure()
    ax = fig.subplots()
    assert plots.cds_legs(results, ax=ax) is ax
    FigureCanvasAgg(fig).draw()
    expected = [result[metric] for metric in ("premium_leg_pv", "protection_leg_pv") for result in results]
    np.testing.assert_allclose([bar.get_height() for bar in ax.patches if isinstance(bar, Rectangle)], expected)
    np.testing.assert_allclose(np.asarray(ax.lines[-1].get_ydata()), [result.price for result in results])
    assert results[0].price > 0 > results[1].price
    assert "USD" in ax.get_ylabel()
    with pytest.raises(ValueError, match="instrument ID"):
        plots.cds_legs([results[0], results[0]], ax=ax)
    with pytest.raises(KeyError, match="premium_leg_pv"):
        plots.cds_legs([price_instrument(cds, market, _TODAY)], ax=ax)


def test_cds_spread_curve_orders_maturities_and_preserves_bp(market: MarketContext) -> None:
    cds = CreditDefaultSwap.example()
    index = _index_at(_TODAY)
    short = CreditDefaultSwap.from_convention(
        "isda_na",
        100.0,
        {
            "id": "Short",
            "notional": cds.notional,
            "side": "pay",
            "include_valuation_date_cashflows": False,
            "start": date(2024, 12, 20),
            "end": date(2026, 12, 20),
            "recovery_rate": 0.4,
            "discount_curve_id": "USD-OIS",
            "credit_curve_id": "CORP-HAZARD",
        },
    )
    nearby = price_instrument(short, market, _TODAY, metrics=_CDS_METRICS)
    single = price_instrument(cds, market, _TODAY, metrics=_CDS_METRICS)
    basket = price_instrument(index, market, _TODAY, metrics=_CDS_METRICS)
    fig = Figure()
    ax = fig.subplots()
    assert reporting.CdsSpreadCurve([(cds, single), (short, nearby)]).plot(ax=ax) is ax
    reporting.CdsSpreadCurve([(index, basket)]).plot(label="Index", ax=ax)
    FigureCanvasAgg(fig).draw()
    assert [line.get_label() for line in ax.lines] == [cds.protection_leg.credit_curve_id, "Index"]
    assert list(np.asarray(ax.lines[0].get_xdata())) == [short.premium_leg.end, cds.premium_leg.end]
    np.testing.assert_allclose(np.asarray(ax.lines[0].get_ydata()), [nearby["par_spread"], single["par_spread"]])
    np.testing.assert_allclose(np.asarray(ax.lines[1].get_ydata()), [basket["par_spread"]])
    assert "bp" in ax.get_ylabel()
    with pytest.raises(ValueError, match="credit curve"):
        reporting.CdsSpreadCurve([(cds, single), (index, basket)]).plot(ax=ax)
    with pytest.raises(ValueError, match="maturity"):
        reporting.CdsSpreadCurve([(cds, single), (cds, single)]).plot(ax=ax)
    with pytest.raises(ValueError, match="matching"):
        reporting.CdsSpreadCurve([(cds, basket)]).plot(ax=ax)


def test_tranche_losses_show_amounts_by_attachment(market: MarketContext) -> None:
    equity = CdsTranche.example()
    mezz = equity.to_builder().id("Mezz").attach_pct(3.0).detach_pct(7.0).build()
    pairs = [(trade, price_instrument(trade, market, _TODAY, metrics=["expected_loss"])) for trade in [mezz, equity]]
    fig = Figure()
    ax = fig.subplots()
    assert reporting.TrancheLosses(pairs).plot(ax=ax) is ax
    FigureCanvasAgg(fig).draw()
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["0-3%", "3-7%"]
    np.testing.assert_allclose(
        [bar.get_height() for bar in ax.patches if isinstance(bar, Rectangle)],
        [r["expected_loss"] for _, r in reversed(pairs)],
    )
    assert "USD" in ax.get_ylabel()
    with pytest.raises(ValueError, match="band"):
        reporting.TrancheLosses([pairs[0], pairs[0]]).plot(ax=ax)


def _quoted_option(option: CdsOption, market: MarketContext, premium: int) -> tuple[CdsOption, float]:
    return option, option.implied_vol(market, _TODAY, Money(premium, "USD"), Money(0.01, "USD"))


def test_option_smile_displays_spread_strikes_in_bp_and_prices_in_points(market: MarketContext) -> None:
    option = (
        CdsOption.example().to_builder().underlying_is_index(True).coupon_bp("100").strike_index_factor(1.0).build()
    )
    higher = option.to_builder().id("Higher").strike({"spread": "0.014"}).build()
    price = option.to_builder().id("Price").strike({"clean_price_pct": "99.5"}).build()
    lower_pair = _quoted_option(option, market, 175_000)
    higher_pair = _quoted_option(higher, market, 65_000)
    price_pair = _quoted_option(price, market, 130_000)
    fig = Figure()
    left, right = fig.subplots(1, 2)
    smile = reporting.CdsOptionSmile([higher_pair, lower_pair], _TODAY)
    table = smile.to_pandas()
    assert table["strike_kind"].tolist() == ["spread", "spread"]
    assert table["strike"].tolist() == [0.014, 0.01]
    assert table["implied_vol"].tolist() == [higher_pair[1], lower_pair[1]]
    assert smile.plot(ax=left) is left
    reporting.CdsOptionSmile([price_pair], _TODAY).plot(ax=right)
    FigureCanvasAgg(fig).draw()
    np.testing.assert_allclose(np.asarray(left.lines[0].get_xdata()), [0.01, 0.014])
    np.testing.assert_allclose(np.asarray(left.lines[0].get_ydata()), [lower_pair[1], higher_pair[1]])
    assert left.xaxis.get_major_formatter()(0.01) == "100"
    assert left.yaxis.get_major_formatter()(0.4).endswith("%")
    assert np.asarray(right.lines[0].get_xdata())[0] == 99.5
    assert "points" in right.get_xlabel()
    with pytest.raises(ValueError, match="strike convention"):
        reporting.CdsOptionSmile([price_pair, higher_pair], _TODAY).plot(ax=right)
    with pytest.raises(ValueError, match="per strike"):
        reporting.CdsOptionSmile([lower_pair, lower_pair], _TODAY).plot(ax=left)


def test_empty_inputs_and_mixed_dates_fail_before_drawing(market: MarketContext) -> None:
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="at least one"):
        reporting.TrancheLosses([]).plot(ax=ax)
    earlier = price_instrument(CreditDefaultSwap.example(), market, _TODAY, metrics=_CDS_METRICS)
    later = price_instrument(_index_at(date(2025, 1, 16)), market, date(2025, 1, 16), metrics=_CDS_METRICS)
    with pytest.raises(ValueError, match="date"):
        plots.cds_legs([earlier, later], ax=ax)
    assert not ax.has_data()
