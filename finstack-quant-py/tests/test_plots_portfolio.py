"""Verify plotted values, observation spans and units against the Python bindings."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pandas as pd
import pytest

from finstack_quant.analytics import AnalyticsError, Performance
from finstack_quant.models.correlation import PortfolioLossResult
from finstack_quant.models.factor.risk import (
    PositionRiskDecomposition,
    PositionRiskRequest,
    PositionRiskSource,
    build_stress_attribution,
    position_risk_report,
)
from finstack_quant.reporting import plots


def _perf() -> Performance:
    frame = pd.DataFrame(
        {"Fund": [0.1, -0.04, -0.08, 0.03, -0.02, 0.05], "Later": [None, None, 0.1, -0.01, 0.04, 0.02]},
        index=pd.bdate_range("2025-01-02", periods=6),
    )
    return Performance.from_returns(frame, initial_date="2024-12-31")


def test_return_paths_keep_each_tickers_own_dates_and_scale() -> None:
    perf = _perf()
    fig = Figure()
    top, lower = fig.subplots(2, 1, sharex=True)
    assert plots.cumulative_returns(perf, tickers=["Later", 0], ax=top) is top
    for name in ("Later", "Fund"):
        assert plots.drawdown(perf, ticker=name, ax=lower) is lower
    assert len(fig.axes) == 2
    for ax, values in [(top, perf.cumulative_returns()), (lower, perf.get_drawdown_series())]:
        assert [line.get_label() for line in ax.lines] == ["Later", "Fund"]
        for line, index in zip(ax.lines, [1, 0], strict=True):
            dates = perf.get_active_dates_for_ticker(index)
            np.testing.assert_array_equal(line.get_xdata(), np.array(dates, dtype="datetime64[D]"))
            np.testing.assert_array_equal(line.get_ydata(), values[index])
        assert "%" in ax.yaxis.get_major_formatter()(0.1)
    assert len(lower.collections) == 2
    FigureCanvasAgg(fig).draw()


def test_selection_errors_leave_existing_axes_unchanged() -> None:
    perf = _perf()
    ax = Figure().subplots()
    with pytest.raises(KeyError):
        plots.cumulative_returns(perf, tickers=[0, "unknown"], ax=ax)
    with pytest.raises(TypeError):
        plots.cumulative_returns(perf, tickers="Fund", ax=ax)
    with pytest.raises(ValueError, match="at least one"):
        plots.cumulative_returns(perf, tickers=[], ax=ax)
    with pytest.raises(AnalyticsError):
        plots.drawdown(perf, ticker=-1, ax=ax)
    perf.reset_date_range("2025-03-01", "2025-04-01")
    with pytest.raises(ValueError, match="No active"):
        plots.drawdown(perf, ax=ax)
    with pytest.raises(ValueError, match="No active"):
        plots.return_distribution(perf, confidence=0.95, ax=ax)
    assert not ax.has_data()


def test_correlation_heatmap_uses_engine_common_sample_and_symmetric_scale() -> None:
    result = _perf().correlation_matrix()
    ax = plots.correlation_heatmap(result, ax=Figure().subplots())
    assert ax.images[0].get_clim() == (-1, 1)
    np.testing.assert_array_equal(ax.images[0].get_array(), result.matrix)
    assert [tick.get_text() for tick in ax.get_xticklabels()] == result.tickers
    assert [tick.get_text() for tick in ax.get_yticklabels()] == result.tickers
    assert str(result.n_obs) in ax.get_title()
    assert str(result.start_date) in ax.get_xlabel()
    assert str(result.end_date) in ax.get_xlabel()


def test_distribution_uses_signed_historical_var_and_fractional_es() -> None:
    perf = _perf()
    confidence = 0.75
    ax = plots.return_distribution(perf, ticker="Fund", confidence=confidence, bins=6, ax=Figure().subplots())
    assert len(ax.patches) == 6
    assert [bar.get_height() for bar in ax.patches] == [1, 1, 1, 1, 1, 1]
    var, es = [line.get_xdata()[0] for line in ax.lines]
    # R-7 lower quartile between -4% and -2%. The worst 1.5 observations are -8% and half of -4%.
    assert var == pytest.approx(-0.035, abs=1e-14)
    assert es == pytest.approx(-0.06666666666666667, abs=1e-14)
    assert es < var < 0
    assert "%" in ax.xaxis.get_major_formatter()(0.1)
    with pytest.raises(AnalyticsError):
        plots.return_distribution(perf, confidence=0.5, ax=ax)
    with pytest.raises(ValueError, match="positive integer"):
        plots.return_distribution(perf, confidence=confidence, bins=0, ax=ax)


def test_constant_gain_does_not_become_a_loss_or_two_identical_markers() -> None:
    frame = pd.Series([0.02] * 3, index=pd.bdate_range("2025-01-02", periods=3), name="Fund")
    perf = Performance.from_returns(frame, initial_date="2024-12-31")
    ax = plots.return_distribution(perf, confidence=0.95, ax=Figure().subplots())
    assert len(ax.patches) == len(ax.lines) == 1
    assert ax.patches[0].get_height() == 3
    assert ax.lines[0].get_xdata()[0] == 0.02
    assert "VaR = ES" in ax.lines[0].get_label()


def test_var_and_es_join_by_position_preserving_hedge_signs() -> None:
    source = PositionRiskSource.parametric([100, -20], [[0.04, 0.01], [0.01, 0.01]])
    request = PositionRiskRequest(["Equity", "Hedge"], source, confidence=0.95)
    decomp = position_risk_report(request).decomposition
    payload = json.loads(decomp.to_json())
    payload["es_contributions"].reverse()
    ax = plots.risk_contributions(
        PositionRiskDecomposition.from_json(json.dumps(payload)), unit="USD", ax=Figure().subplots()
    )
    assert "USD" in ax.get_xlabel()
    assert [tick.get_text() for tick in ax.get_yticklabels()] == ["Equity", "Hedge"]
    var, es = ax.containers
    assert [bar.get_width() for bar in var] == [r.component_var for r in decomp.var_contributions]
    assert [bar.get_width() for bar in es] == [r.component_es for r in decomp.es_contributions]
    assert var[0].get_width() < 0 < var[1].get_width()
    payload["es_contributions"] = []
    ax = plots.risk_contributions(PositionRiskDecomposition.from_json(json.dumps(payload)), ax=Figure().subplots())
    assert len(ax.containers) == 1


def test_stress_heatmap_retains_raw_pnl_and_fractional_tail_weights() -> None:
    pnl = [[-4.0, -8.0, 0.0, -2.0] + [1.0] * 6, [-6.0, 0.0, -2.0, 0.0] + [1.0] * 6]
    stress = build_stress_attribution(["Equity", "Bond"], pnl, confidence=0.75)
    ax = plots.stress_heatmap(stress, unit="EUR", ax=Figure().subplots())
    np.testing.assert_array_equal(ax.images[0].get_array(), [row.position_pnls for row in stress.tail_scenarios])
    assert ax.images[0].get_clim() == (-8, 8)
    assert "EUR" in ax.get_title()
    assert [tick.get_text() for tick in ax.get_xticklabels()] == stress.position_ids
    assert [tick.get_text() for tick in ax.get_yticklabels()][-1] == "3  (0.25)"
    FigureCanvasAgg(ax.figure).draw()


def test_stress_heatmap_names_rows_from_the_source_scenario_ids() -> None:
    pnl = [[-4.0, -8.0, 0.0, -2.0] + [1.0] * 6, [-6.0, 0.0, -2.0, 0.0] + [1.0] * 6]
    days = [f"2024-09-{day:02d}" for day in range(1, 11)]
    source = PositionRiskSource.historical(pnl, scenario_ids=days)
    stress = position_risk_report(PositionRiskRequest(["Equity", "Bond"], source, confidence=0.75)).stress
    ax = plots.stress_heatmap(stress, unit="EUR", ax=Figure().subplots())
    # Tail scenarios 0 and 1 carry full weight; the tied scenarios 2 and 3 share the remaining 0.5.
    rows = [tick.get_text() for tick in ax.get_yticklabels()]
    assert rows == ["2024-09-01  (1)", "2024-09-02  (1)", "2024-09-03  (0.25)", "2024-09-04  (0.25)"]


def test_exceedance_legend_sits_beside_the_panel() -> None:
    result = PortfolioLossResult.from_losses([0.0, 0.0, 60.0, 60.0, 120.0], 0.8)
    ax = plots.portfolio_loss(result, kind="exceedance", currency="USD", label="Gaussian", ax=Figure().subplots())
    FigureCanvasAgg(ax.figure).draw()
    legend = ax.get_legend().get_window_extent()
    assert legend.x0 > ax.get_window_extent().x1
