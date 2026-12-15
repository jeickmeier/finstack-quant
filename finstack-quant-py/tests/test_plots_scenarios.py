"""Verify DCF, statement and scenario charts against native result fields."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import statements as st, statements_analytics as sa
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.portfolio import Portfolio, Position, ScenarioPnl, scenario_pnl
from finstack_quant.reporting import plots
from finstack_quant.scenarios import HorizonResult, OperationSpec, ScenarioSpec, compute_horizon_return
from finstack_quant.valuations.instruments import Bond

_DAY = "2024-12-31"
type _Plan = tuple[st.FinancialModelSpec, st.StatementResult, sa.CorporateDcfRequest]


@pytest.fixture
def plan() -> _Plan:
    model = (
        st
        .ModelBuilder("test-issuer")
        .periods("2024..2026", "2024")
        .currency("USD")
        .source_snapshot("close")
        .value_money("ufcf", [("2024", Money(100, "USD"))])
        .availability_dates("ufcf", [("2024", _DAY)])
        .forecast("ufcf", st.ForecastSpec.normal(4, 8, 42))
        .build()
    )
    results = st.Evaluator().evaluate_with_market(model, MarketContext(), _DAY, _DAY)
    request = sa.CorporateDcfRequest(
        cut=sa.StatementValuationCut(_DAY, _DAY, "USD"),
        inputs=sa.DcfInputs(wacc=0.10, terminal_value=sa.TerminalValueSpec.gordon_growth(0.02)),
        projection=sa.DcfProjection(
            terminal_date="2026-12-31", normalized_annual_fcff=sa.TerminalFcffBasis.trailing_additive()
        ),
        options=sa.DcfOptions(
            equity_bridge=sa.EquityBridge(total_debt=50, cash=75, minority_interest=25),
            valuation_discounts=sa.ValuationDiscounts(dlom=0.10),
        ),
    )
    return model, results, request


def test_bridge_and_discounted_flows_share_currency_and_use_reported_totals(plan: _Plan) -> None:
    result = sa.evaluate_dcf_from_results(*plan)
    fig = Figure()
    left, right = fig.subplots(1, 2)
    assert plots.equity_bridge(result, ax=left) is left
    assert plots.dcf_cashflows(result, ax=right) is right
    FigureCanvasAgg(fig).draw()
    assert [p.get_height() for p in left.patches] == pytest.approx([
        result.enterprise_value.amount,
        25,
        -25,
        -result.valuation_discount.amount,
        result.equity_value.amount,
    ])
    assert "USD" in left.get_ylabel()
    assert [p.get_height() for p in right.patches] == [p["free_cash_flow"] for p in result.periods]
    np.testing.assert_array_equal(
        right.collections[0].get_offsets()[:, 1], [p["present_value"] for p in result.periods]
    )
    assert [t.get_text() for t in right.get_xticklabels()] == ["2025", "2026"]
    data = json.loads(result.to_json())
    data["net_debt"]["currency"] = "CAD"
    with pytest.raises(ValueError, match="currency"):
        plots.equity_bridge(sa.CorporateValuationResult.from_json(json.dumps(data)), ax=left)


def test_dcf_grid_masks_unavailable_combinations_without_sorting_axes(plan: _Plan) -> None:
    grid = sa.dcf_sensitivity_grid(*plan, sa.DcfSensitivityGridSpec([0.10, 0.09], [0.02, 0.095]))
    ax = plots.dcf_grid(grid, terminal="growth", ax=Figure().subplots())
    values = ax.images[0].get_array()
    assert values[0, 0] == grid.baseline_enterprise_value.amount
    assert values[0, 1] == grid.cells[0][1].enterprise_value.amount
    assert np.ma.is_masked(values[1, 1])
    assert [t.get_text() for t in ax.get_xticklabels()] == ["2%", "9.5%"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["10%", "9%"]
    with pytest.raises(ValueError, match="growth or multiple"):
        plots.dcf_grid(grid, terminal="unknown", ax=ax)


def test_tornado_preserves_low_high_direction_unavailable_endpoints_and_rank(plan: _Plan) -> None:
    report = sa.dcf_sensitivity_on_results(
        *plan,
        {
            "wacc": {"low": "0.09", "high": "0.01"},
            "terminal": {"parameter": "stable_growth", "shocks": {"low": "0.005", "high": "0.005"}},
        },
    )
    ax = plots.tornado(report, ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_yticklabels()] == [pair.parameter_id for pair in report.pairs]
    assert [p.get_width() for p in ax.patches] == [
        endpoint.change.amount
        for side in ("low", "high")
        for pair in report.pairs
        if (endpoint := getattr(pair, side)).change is not None
    ]
    assert [t.get_text() for t in ax.texts] == ["N/A"]
    assert "USD" in ax.get_xlabel()
    entry = sa.TornadoEntry.from_json('{"parameter_id":"cost","downside":6,"upside":2}')
    row = plots.tornado([entry], unit="Δ margin", ax=Figure().subplots())
    assert [p.get_width() for p in row.patches] == [6, 2]
    assert row.get_xlabel() == "Δ margin"


def test_fan_and_distribution_read_configured_quantiles(plan: _Plan) -> None:
    model, results, request = plan
    settings = st.MonteCarloConfig(60, 7, ["ufcf"], [0.1, 0.5, 0.9], include_path_data=True)
    samples = st.Evaluator().evaluate_monte_carlo(model, settings, MarketContext(), _DAY, _DAY)
    distribution = sa.evaluate_dcf_monte_carlo(model, results, samples, request)
    fig = Figure()
    fan, histogram = fig.subplots(1, 2)
    plots.forecast_fan(samples, "ufcf", bounds=(0.1, 0.9), ax=fan)
    np.testing.assert_array_equal(fan.lines[0].get_ydata(), list(samples.percentile_by_period("ufcf", 0.5).values()))
    assert [t.get_text() for t in fan.get_xticklabels()] == samples.forecast_periods
    band = fan.collections[0].get_paths()[0].vertices[:, 1]
    for probability in (0.1, 0.9):
        for value in samples.percentile_by_period("ufcf", probability).values():
            assert value in band
    plots.dcf_distribution(distribution, metric="equity_value", bins=10, ax=histogram)
    assert len(histogram.patches) == 10
    assert sum(p.get_height() for p in histogram.patches) == 60
    assert [line.get_xdata()[0] for line in histogram.lines] == [
        float(q["equity_value"]["amount"]) for q in distribution.quantiles
    ]
    FigureCanvasAgg(fig).draw()
    empty = Figure().subplots()
    with pytest.raises(ValueError, match="percentile"):
        plots.forecast_fan(samples, "ufcf", ax=empty)
    with pytest.raises(ValueError, match="bracketing"):
        plots.forecast_fan(samples, "ufcf", bounds=(0.5, 0.9), ax=empty)
    with pytest.raises(ValueError, match="bins"):
        plots.dcf_distribution(distribution, bins=0, ax=empty)
    assert not empty.has_data()


def test_variance_bridge_preserves_explicit_unexplained_step() -> None:
    def case(value: float) -> st.StatementResult:
        model = st.ModelBuilder("plan").periods("2025..2025").value("sales", [("2025", value)])
        return st.Evaluator().evaluate(model.compute("profit", "sales * 0.4").build())

    bridge = sa.variance_bridge(case(100), case(120), "profit", "2025", ["sales"], "Budget", "Revision")
    ax = plots.variance_bridge(bridge, ax=Figure().subplots())
    assert [p.get_height() for p in ax.patches] == [40, 20, -12, 48]
    assert [t.get_text() for t in ax.get_xticklabels()] == ["Budget", "sales", "Unexplained", "Revision"]


def test_horizon_and_batch_keep_return_and_pnl_scales_separate() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    book = Portfolio.builder("desk", "USD", day).position(Position("lot", bond, 1.0)).build()
    cases = [
        ScenarioSpec("rates", [OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, shock)])
        for shock in (25.0, -25.0)
    ]
    batch = scenario_pnl(book, cases, market)
    horizon = compute_horizon_return(bond, market, day, cases[0])
    fig = Figure()
    first, second = fig.subplots(1, 2)
    plots.scenario_comparison(batch, ax=first)
    plots.horizon_returns(horizon, ax=second)
    assert [p.get_width() for p in first.patches] == [item.pnl.total for item in batch]
    assert first.get_xlabel() == "P&L (USD)"
    assert [t.get_text() for t in first.get_yticklabels()] == ["rates", "rates"]
    assert second.patches[-1].get_height() == horizon.total_return
    assert second.patches[0].get_height() == horizon.factor_contribution("rates_curves")
    assert "%" in second.yaxis.get_major_formatter()(0.05)
    FigureCanvasAgg(fig).draw()


def test_comparison_refuses_mixed_currencies_and_nonfinite_scenarios() -> None:
    markets = {
        currency: ScenarioPnl.from_json(json.dumps({"total": {"amount": "1", "currency": currency}, "by_position": {}}))
        for currency in ("USD", "EUR")
    }
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="currency"):
        plots.scenario_comparison(markets, ax=ax)
    with pytest.raises(ValueError, match="finite"):
        plots.scenario_comparison({"stress": np.nan}, ax=ax)
    with pytest.raises(TypeError, match="labeled"):
        plots.scenario_comparison(list(markets.values()), ax=ax)
    assert not ax.has_data()


def test_horizon_rejects_mixed_buckets_before_drawing_and_preserves_reconciliation_flags() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    shift = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, 25)
    horizon = compute_horizon_return(bond, market, day, ScenarioSpec("up", [shift]))
    data = json.loads(horizon.to_json())
    data["attribution"]["rates_curves_pnl"]["currency"] = "EUR"
    mixed = HorizonResult.from_json(json.dumps(data))
    assert np.isfinite(mixed.total_return)
    assert np.isnan(mixed.factor_contribution("rates_curves"))
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="Currency mismatch"):
        plots.horizon_returns(mixed, ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()

    data["attribution"]["rates_curves_pnl"]["currency"] = "USD"
    data["attribution"]["result_invalid"] = True
    data["attribution"]["residual"]["amount"] = "100000"
    bad = HorizonResult.from_json(json.dumps(data))
    ax.set_title("Rates desk")
    plots.horizon_returns(bad, ax=ax)
    assert ax.get_title() == "Rates desk"
    assert "Invalid result" in ax.texts[0].get_text()
    assert "Residual outside tolerance" in ax.texts[0].get_text()


def test_batch_distinguishes_unapplied_shocks_from_clean_zero_pnl() -> None:
    day = "2025-01-15"
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    book = Portfolio.builder("desk", "USD", day).position(Position("lot", bond, 1.0)).build()
    cases = [
        ScenarioSpec("Loans", [OperationSpec.instrument_spread_bp_by_type(["term_loan"], 25)]),
        ScenarioSpec("Correlation", [OperationSpec.asset_correlation_pts(0.05)]),
        ScenarioSpec("Flat", [OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, 0)]),
    ]
    batch = scenario_pnl(book, cases, market)
    ax = plots.scenario_comparison(batch, ax=Figure().subplots())
    assert [p.get_width() for p in ax.patches] == [0, 0, 0]
    assert [tick.get_text() for tick in ax.get_yticklabels()] == [
        "Loans\nWarning · unresolved target",
        "Correlation\nWarning · correlation shock no match",
        "Flat",
    ]
