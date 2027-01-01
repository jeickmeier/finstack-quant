"""Check portfolio and factor plots against the native marks, coordinates and risk signs."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant import portfolio
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
from finstack_quant.models.factor.risk import RiskBudgetResult, decompose_factors, evaluate_risk_budget
from finstack_quant.valuations.instruments import Bond

_DAY = "2025-01-15"


@pytest.fixture
def book() -> portfolio.Portfolio:
    bond = Bond.example()
    return (
        portfolio.Portfolio
        .builder("Notes", "USD", _DAY)
        .entity("Long")
        .entity("Short")
        .position(portfolio.Position("A", bond, 2.0, entity_id="Long"))
        .position(portfolio.Position("B", bond, -0.5, entity_id="Short"))
        .build()
    )


def _snapshot(day: str, rate: float) -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat(Bond.example().discount_curve_id, day, rate, "act_365f"))


@pytest.fixture
def value(book: portfolio.Portfolio) -> portfolio.PortfolioValuation:
    return portfolio.value_portfolio(book, _snapshot(_DAY, 0.04), metrics=["dv01", "bucketed_dv01"])


def test_holdings_sort_by_magnitude_and_keep_degraded_marks(value: portfolio.PortfolioValuation) -> None:
    payload = json.loads(value.to_json())
    payload["degraded_positions"] = ["A"]
    payload["position_values"]["A"].update(risk_metrics_complete=False, risk_error="risk unavailable")
    partial = portfolio.PortfolioValuation.from_json(json.dumps(payload))
    positions, entities = Figure().subplots(1, 2)
    assert partial.plot(limit=1, ax=positions) is positions
    assert "1 of 2" in positions.get_title()
    assert positions.get_yticklabels()[0].get_text() == "A (risk withheld)"
    assert positions.patches[0].get_width() == value.position_values["A"].value_base.amount
    value.plot(by="entity", limit=None, ax=entities)
    assert [t.get_text() for t in entities.get_yticklabels()] == ["Long", "Short"]
    assert [p.get_width() for p in entities.patches] == [value.by_entity[name].amount for name in ("Long", "Short")]
    assert entities.patches[1].get_width() < 0
    with pytest.raises(ValueError, match="positive integer"):
        value.plot(limit=0, ax=positions)


def test_sensitivity_scalar_and_tenor_coordinates_are_distinct(value: portfolio.PortfolioValuation) -> None:
    metrics = portfolio.aggregate_metrics(value)
    entity, ladder = Figure().subplots(1, 2)
    metrics.plot("dv01", ax=entity)
    assert [bar.get_height() for bar in entity.patches] == list(metrics.aggregated["dv01"]["by_entity"].values())
    assert "direct rate" in entity.get_title()
    assert "USD" in entity.get_ylabel()
    assert metrics.get_metric("bucketed_dv01") is not None
    metrics.plot("bucketed_dv01", ax=ladder)
    labels = [label.get_text() for label in ladder.get_xticklabels()]
    assert labels[0].endswith(" · 3m")
    assert labels[-1].endswith(" · 30y")
    expected = {" · ".join(row["components"]): row["total"] for row in metrics.metric_series("bucketed_dv01")}
    assert [bar.get_height() for bar in ladder.patches] == [expected[label] for label in labels]


def test_portfolio_sensitivity_refuses_partial_or_incompatible_buckets(value: portfolio.PortfolioValuation) -> None:
    payload = json.loads(portfolio.aggregate_metrics(value).to_json())
    key = next(k for k in payload["aggregated"] if k.startswith("bucketed_dv01::"))
    ax = Figure().subplots()
    payload["aggregated"][key]["basis"]["shock"] = "rate_quote"
    mixed = portfolio.PortfolioMetrics.from_json(json.dumps(payload))
    with pytest.raises(ValueError, match="mixes risk bases"):
        mixed.plot("bucketed_dv01", ax=ax)
    group = payload["aggregated"].pop(key)
    payload["subtotals"] = {key: [{**group, "missing_positions": ["B"]}]}
    partial = portfolio.PortfolioMetrics.from_json(json.dumps(payload))
    with pytest.raises(ValueError, match="subtotals"):
        partial.plot("bucketed_dv01", ax=ax)
    with pytest.raises(ValueError, match="subtotals"):
        partial.plot("not_a_metric", ax=ax)
    assert not ax.has_data()


def test_cashflows_use_native_ladder_without_currency_pooling(book: portfolio.Portfolio) -> None:
    flows = portfolio.aggregate_full_cashflows(book, _snapshot(_DAY, 0.04), _DAY, True)
    dates, amounts = zip(*flows.net_in_currency_by_date("USD"), strict=True)
    ax = flows.plot("USD", ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), np.asarray(dates, dtype="datetime64[D]"))
    np.testing.assert_array_equal(ax.lines[-1].get_ydata(), amounts)
    with pytest.raises(ValueError, match="No cashflows"):
        flows.plot("EUR", ax=ax)
    FigureCanvasAgg(ax.figure).draw()


def test_replay_preserves_unknown_first_change_and_skipped_snapshots(book: portfolio.Portfolio) -> None:
    end = "2025-01-17"
    snapshots = [(_DAY, _snapshot(_DAY, 0.04)), ("2025-01-16", MarketContext()), (end, _snapshot(end, 0.05))]
    replay = portfolio.replay_portfolio(book, snapshots, {"mode": "pv_and_pnl", "on_error": "best_effort"})
    marks, changes = Figure().subplots(2, 1)
    replay.plot(ax=marks)
    replay.plot(series="cumulative_mtm_pnl", ax=changes)
    summary = replay.summary
    np.testing.assert_array_equal(
        marks.lines[0].get_ydata(), [summary.start_value.amount, np.nan, summary.end_value.amount]
    )
    np.testing.assert_array_equal(changes.lines[0].get_ydata(), [np.nan, np.nan, summary.total_mtm_pnl.amount])
    daily = replay.plot(series="daily_mtm_pnl", ax=Figure().subplots())
    assert not daily.lines[:-1]
    np.testing.assert_array_equal(daily.lines[-1].get_ydata(), [0, 0])
    assert len(daily.patches) == 3
    values_only = portfolio.replay_portfolio(book, snapshots[:1], {"mode": "pv_only"})
    with pytest.raises(ValueError, match="No daily"):
        values_only.plot(series="daily_mtm_pnl", ax=changes)


def test_strategy_allocation_and_solver_weights_use_distinct_scales(book: portfolio.Portfolio) -> None:
    allocation = portfolio.allocate_weights({
        "scheme": "equal",
        "total_capital": "1",
        "capital_decimal_places": 2,
        "strategies": [{"id": "A"}, {"id": "B"}],
    })
    strategy, weights = Figure().subplots(1, 2)
    allocation.plot(ax=strategy)
    assert [bar.get_height() for bar in strategy.patches] == [0.5, 0.5]
    assert isinstance(strategy.yaxis.get_major_formatter(), PercentFormatter)
    objective = portfolio.Objective.minimize(portfolio.MetricExpr.weighted_sum(portfolio.PerPositionMetric.constant(1)))
    spec = portfolio.PortfolioOptimizationSpec(book, objective).with_constraint(portfolio.Constraint.budget(1.0))
    market = _snapshot(_DAY, 0.04)
    result = portfolio.optimize_portfolio(spec, market)
    result.plot(ax=weights)
    assert not isinstance(weights.yaxis.get_major_formatter(), PercentFormatter)
    assert [bar.get_height() for bar in weights.containers[0]] == list(result.current_weights.values())
    assert [bar.get_height() for bar in weights.containers[1]] == list(result.optimal_weights.values())
    cap = portfolio.Constraint.weight_bounds(portfolio.PositionFilter.all(), 0, 0.1)
    failed = portfolio.optimize_portfolio(spec.with_constraint(cap), market)
    with pytest.raises(ValueError, match="feasible"):
        failed.plot(ax=weights)


def test_brinson_single_and_linked_effects_follow_sector_order() -> None:
    basis = {
        "portfolio_series_id": "PORT",
        "benchmark_series_id": "BENCH",
        "return_policy": "total_return",
        "valuation": "eod",
        "fx": "USD",
        "fees": "gross",
    }
    c1 = {"start": "2025-01-01", "end": "2025-04-01", "currency": "USD", "basis": basis}
    c2 = {"start": "2025-04-01", "end": "2025-07-01", "currency": "USD", "basis": basis}
    period = [
        {
            "sector": "Tech",
            "portfolio_weight": "0.7",
            "benchmark_weight": "0.5",
            "portfolio_return": 0.10,
            "benchmark_return": 0.06,
        },
        {
            "sector": "Energy",
            "portfolio_weight": "0.3",
            "benchmark_weight": "0.5",
            "portfolio_return": 0.04,
            "benchmark_return": 0.05,
        },
    ]
    for result in (
        portfolio.brinson_fachler(period, c1),
        portfolio.brinson_linked([{"config": c1, "sectors": period}, {"config": c2, "sectors": period}]),
    ):
        ax = result.plot(ax=Figure().subplots())
        assert [label.get_text() for label in ax.get_xticklabels()] == ["Tech", "Energy"]
        table = result.to_pandas()
        for bars, key in zip(ax.containers, ("allocation", "selection", "interaction"), strict=True):
            np.testing.assert_array_equal([bar.get_height() for bar in bars], table[key])


def test_budget_uses_engine_threshold_diversifiers_and_zero_targets() -> None:
    budget = evaluate_risk_budget(["A", "B", "Hedge"], [-11, -1, 2], [0.9, 0, 0.1], -10, 1.3)
    ax = budget.plot(ax=Figure().subplots())
    assert [label.get_text() for label in ax.get_yticklabels()] == ["A", "B (+∞) (breach)", "Hedge"]
    assert [bar.get_width() for bar in ax.patches] == [budget.positions[0].utilization, budget.positions[2].utilization]
    assert ax.patches[0].get_width() > 1
    assert ax.patches[-1].get_width() < 0
    assert list(ax.lines[-1].get_xdata()) == [1.3, 1.3]
    assert ax.get_legend_handles_labels()[1] == ["Breach threshold (130%)"]
    FigureCanvasAgg(ax.figure).draw()


def test_budget_missing_utilization_is_distinct_from_a_zero_target() -> None:
    budget = evaluate_risk_budget(["A", "B"], [-8, -2], [0.5, 0.5], -10, 1.1)
    wire = json.loads(budget.to_json())
    wire["positions"][0]["utilization"] = "nan"
    # FACTOR-010. Use of a nonzero target is defined and cannot be replaced by NaN.
    with pytest.raises(ValueError, match=r"utilization|budget"):
        RiskBudgetResult.from_json(json.dumps(wire))
    ax = budget.plot(ax=Figure().subplots())
    assert ax.get_yticklabels()[0].get_text() == "A (breach)"
    assert [bar.get_width() for bar in ax.patches] == [1.6, 0.4]

    undefined = evaluate_risk_budget(["A", "B"], [0, -10], [0, 1], -10, 1.1)
    restored = RiskBudgetResult.from_json(undefined.to_json())
    ax = restored.plot(ax=Figure().subplots())
    assert ax.get_yticklabels()[0].get_text() == "A (N/A)"
    assert [bar.get_width() for bar in ax.patches] == [1.0]


def test_factor_heatmap_and_tail_decomposition_keep_order_and_signs() -> None:
    matrix = SensitivityMatrix.from_json(
        '{"base_currency":"CAD","position_ids":["P","Q"],"factor_ids":["X","Y"],"data":[[1.0,2.0],[3.0,-1.0]]}'
    )
    covariance = FactorCovarianceMatrix(["X", "Y"], [[0.04, 0.01], [0.01, 0.09]])
    risk = decompose_factors(
        matrix,
        covariance,
        {"var": {"confidence": 0.95}},
        {
            "reporting_currency": "CAD",
            "horizon_years": 1.0,
            "sensitivity_units": ["rates_bp", "equity_pct"],
            "covariance_units": ["rates_bp", "equity_pct"],
        },
    )
    matrix_ax, factors = Figure().subplots(1, 2)
    matrix.plot(ax=matrix_ax)
    np.testing.assert_array_equal(matrix_ax.images[0].get_array(), [[1, 2], [3, -1]])
    assert matrix_ax.images[0].get_clim() == (-3, 3)
    assert "CAD" in matrix_ax.get_title()
    assert [text.get_text() for text in matrix_ax.texts] == ["1.00", "2.00", "3.00", "-1.00"]
    risk.plot(unit="CAD", ax=factors)
    expected = {row.factor_id: row.absolute_risk for row in risk.factor_contributions}
    # Exposures (4, 1), covariance product (.17, .13), sigma .9, normal quantile -1.6448536269514722.
    assert expected == pytest.approx({"X": -1.24277829591889, "Y": -0.2375899683374349}, abs=1e-12)
    assert [bar.get_width() for bar in factors.patches] == [expected[t.get_text()] for t in factors.get_yticklabels()]
    assert "95.00%" in factors.get_title()
    assert all(bar.get_width() < 0 for bar in factors.patches)


def test_full_repricing_profile_plots_market_moves_by_position() -> None:
    profile = portfolio.FactorPnlProfile.from_json(
        '{"base_currency":"CAD","factor_id":"F","position_ids":["A","B"],"shifts":[-2,0,2],'
        '"bump_size":5.0,"bump_units":"percent","coordinate":"equity_pct","position_pnls":[[-1,2],[0,0],[1,-2]]}'
    )
    ax = profile.plot(ax=Figure().subplots())
    assert "CAD" in ax.get_ylabel()
    assert ax.get_xlabel() == "F move (%)"
    assert ax.get_legend_handles_labels()[1] == ["F · A", "F · B"]
    # Two shifts of a 5% bump on each side: the axis reads the move, -10% to +10%.
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), [-10, 0, 10])
    np.testing.assert_array_equal(ax.lines[-1].get_ydata(), [2, 0, -2])


def test_campisi_bridge_preserves_single_period_and_linked_active_return() -> None:
    from finstack_quant.core.money import Money

    basis = portfolio.ReportingBasis("fund", "index", "reinvested", "dirty", "native", "net")
    bond = portfolio.FiPositionSnapshot("A", "Core", "1", 0.02, Money(100, "USD"), Money(5, "USD"))
    ref = portfolio.FiPositionSnapshot("B", "Core", "1", 0.01, Money(100, "USD"), Money(3, "USD"))
    periods = [
        portfolio.campisi_attribution([bond], [ref], portfolio.FiAttributionConfig(start, end, "USD", basis, ["Core"]))
        for start, end in (("2025-01-01", "2025-02-01"), ("2025-02-01", "2025-03-01"))
    ]
    linked = portfolio.campisi_carino_link(periods)
    first, both = Figure().subplots(1, 2)
    periods[0].plot(ax=first)
    linked.plot(ax=both)
    assert first.patches[1].get_height() == periods[0].total_active_carry
    assert first.patches[-1].get_height() == periods[0].active_return
    assert [bar.get_height() for bar in both.patches] == [
        linked.linked_allocation,
        linked.linked_active_carry,
        linked.linked_active_treasury,
        linked.linked_active_spread,
        linked.linked_residual,
        linked.active_return_compounded,
    ]
    assert isinstance(both.yaxis.get_major_formatter(), PercentFormatter)
