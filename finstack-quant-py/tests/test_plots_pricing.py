"""Check pricing chart coordinates and labels against native engine results."""

from __future__ import annotations

import json
from pathlib import Path

from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.attribution import PnlAttribution
from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.models import vanilla_expiry_payoff_curve
from finstack_quant.portfolio import Portfolio, attribute_portfolio_pnl
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import Bond, EquityOption, InstrumentCashflowEnvelope, instrument_cashflows

_ROOT = Path(__file__).parent


def test_factor_order_tracks_the_engine() -> None:
    from finstack_quant.attribution import default_waterfall_order
    from finstack_quant.reporting.plots._pricing import _WF_FIELD

    assert list(_WF_FIELD) == list(default_waterfall_order())


def test_payoffs_overlay_per_unit_on_the_same_axes() -> None:
    ax = Figure().subplots()
    call = EquityOption.example()
    put = call.to_builder().option_type("put").quantity(17).build()
    for option in (call, put):
        assert plots.expiry_payoff(option, ax=ax) is ax
        expected = vanilla_expiry_payoff_curve(option.strike, option.option_type == "call")
        np.testing.assert_array_equal(ax.lines[-2].get_xydata(), expected)
        assert ax.lines[-1].get_xdata() == [option.strike, option.strike]
    assert len(ax.get_legend_handles_labels()[0]) == 2
    assert ax.get_ylabel() == "Payoff per long unit (USD)"


def test_survival_uses_native_years_and_probabilities() -> None:
    curve = HazardCurve("HY", "2025-01-01", [(0.25, 0.02), (7.0, 0.11)], recovery_rate=0.4, day_count="act_365f")
    ax = Figure().subplots()
    assert plots.survival_curve(curve, ax=ax) is ax
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    years = ax.lines[0].get_xdata()
    assert years[0] == 0
    assert years[-1] == curve.knots[-1]
    np.testing.assert_array_equal(years[ax.lines[0].get_markevery()], curve.knots)
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [curve.sp(t) for t in years])
    plots.survival_curve(curve, times=[1, 3, 5], ax=ax)
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [curve.sp(t) for t in (1, 3, 5)])
    for bad in ([], [1.0, 0.25], [0, 0], [float("nan")], [-1]):
        with pytest.raises(ValueError, match=r"increasing|non-negative"):
            plots.survival_curve(curve, times=bad, ax=ax)
    assert len(ax.lines) == 2


def test_ladder_preserves_opening_outflow_and_stacks_same_sign_payments() -> None:
    bond = Bond.example()
    curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
    rows = flows.calendar_year_ladder_by_currency()[0]["rows"]
    ax = Figure().subplots()
    assert plots.cashflow_ladder(flows, ax=ax) is ax
    income, principal = ax.containers
    np.testing.assert_array_equal(income.datavalues, [row["non_principal"] for row in rows])
    np.testing.assert_array_equal(principal.datavalues, [row["principal"] for row in rows])
    assert principal[0].get_height() < 0
    assert principal[0].get_y() == 0
    assert principal[-1].get_y() == rows[-1]["non_principal"]
    np.testing.assert_array_equal(ax.collections[0].get_offsets(), [[row["year"], row["pv"]] for row in rows])


def test_ladder_requires_native_currency_and_does_not_use_translated_pv() -> None:
    fixture = json.loads((_ROOT / "fixtures" / "currency_ladder.json").read_text())
    flows = InstrumentCashflowEnvelope.from_json(json.dumps(fixture["envelope"]))
    ax = Figure().subplots()
    for code in (None, "CAD"):
        with pytest.raises(ValueError, match=r"EUR.*USD"):
            plots.cashflow_ladder(flows, currency=code, ax=ax)
    assert not ax.has_data()
    plots.cashflow_ladder(flows, currency="EUR", ax=ax)
    assert ax.get_ylabel() == "Amount (EUR)"
    np.testing.assert_array_equal(ax.collections[0].get_offsets(), [[2026, 9.0], [2027, 80.0]])
    single = plots.cashflow_ladder(flows, currency="USD", ax=Figure().subplots())
    np.testing.assert_array_equal(single.get_xticks(), [2026])


def test_waterfall_preserves_native_total_and_flags_unreconciled_results() -> None:
    payload = json.loads((_ROOT / "data" / "attribution_bond.json").read_text())
    payload["total_pnl"]["amount"] = "0"
    payload["residual"]["amount"] = "-500"
    payload["result_invalid"] = True
    result = PnlAttribution.from_json(json.dumps(payload))
    ax = Figure().subplots()
    ax.set_title("Desk")
    assert plots.pnl_waterfall(result, ax=ax) is ax
    assert ax.get_title() == "Desk"
    assert "Invalid result" in ax.texts[0].get_text()
    assert "Residual outside tolerance" in ax.texts[0].get_text()
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Carry", "Rates", "Residual", "Total P&L"]
    assert ax.patches[1].get_y() == pytest.approx(result.carry)
    assert ax.patches[1].get_height() == pytest.approx(result.rates_curves_pnl)
    assert ax.patches[-1].get_y() == 0
    assert ax.patches[-1].get_height() == result.total_pnl
    payload["carry"]["currency"] = "EUR"
    with pytest.raises(ValueError, match="Currency mismatch"):
        plots.pnl_waterfall(PnlAttribution.from_json(json.dumps(payload)), ax=ax)


def test_empty_portfolio_has_one_base_currency_total_bar() -> None:
    spec = '{"id":"empty","base_currency":"CAD","as_of":"2025-01-01","entities":{},"positions":[]}'
    result = attribute_portfolio_pnl(
        Portfolio.from_json(spec), MarketContext(), MarketContext(), "2025-01-01", "2025-01-02", "parallel"
    )
    ax = plots.pnl_waterfall(result, ax=Figure().subplots())
    assert len(ax.patches) == 1
    assert ax.patches[0].get_height() == 0
    assert ax.get_ylabel() == "P&L (CAD)"


def test_survival_curve_overlays_take_caller_labels() -> None:
    ax = Figure().subplots()
    plots.survival_curve(HazardCurve.flat("ACME", "2025-01-01", 0.02, 0.4, "act_365f"), label="Base", ax=ax)
    plots.survival_curve(HazardCurve.flat("ACME", "2025-01-01", 0.04, 0.4, "act_365f"), label="Wider", ax=ax)
    assert ax.get_legend_handles_labels()[1] == ["Base", "Wider"]
