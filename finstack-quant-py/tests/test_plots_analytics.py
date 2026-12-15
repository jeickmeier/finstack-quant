"""Check unit conventions, date alignment and notebook composition for analytics charts."""

from __future__ import annotations

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pandas as pd
import pytest

from finstack_quant.analytics import AnalyticsError, Performance, multi_factor_greeks
from finstack_quant.reporting import plots


@pytest.fixture
def perf() -> Performance:
    frame = pd.DataFrame(
        {
            "Fund": [0.03, -0.04, 0.0, 0.01, -0.03, 0.04, 0.01, -0.02],
            "Market": [None, None, 0.01, 0.02, -0.05, 0.04, -0.01, -0.01],
            "Later": [None, None, None, 0.005, -0.04, 0.03, 0.02, None],
        },
        index=pd.date_range("2024-11-30", periods=8, freq="ME"),
    )
    return Performance.from_returns(frame, initial_date="2024-10-31", benchmark_ticker="Market", frequency="monthly")


def test_calendar_charts_keep_partial_years_and_gaps_distinct_from_zero(perf: Performance) -> None:
    fig = Figure(figsize=(10, 7))
    grid, bars, horizons = fig.subplots(3, 1)
    assert plots.monthly_returns(perf, ax=grid) is grid
    cells = grid.images[0].get_array()
    assert cells.shape == (2, 12)
    assert [t.get_text() for t in grid.get_yticklabels()] == ["2024", "2025"]
    assert np.ma.is_masked(cells[0, 0])
    assert np.ma.is_masked(cells[1, -1])
    assert cells[1, 0] == 0.0
    np.testing.assert_array_equal(cells.compressed(), perf.get_returns_for_ticker("Fund"))
    assert grid.images[0].get_clim() == (-0.04, 0.04)
    assert plots.period_returns(perf, ticker="Fund", ax=bars) is bars
    assert [t.get_text() for t in bars.get_xticklabels()] == ["2024", "2025"]
    assert [p.get_height() for p in bars.patches] == [v for _, v in perf.periodic_returns("annual")[0]]
    result = perf.lookback_returns()
    assert plots.lookback_returns(result, ax=horizons) is horizons
    np.testing.assert_array_equal(horizons.images[0].get_array().filled(np.nan), result.to_pandas().to_numpy())
    assert np.ma.is_masked(horizons.images[0].get_array()[2, 0])
    FigureCanvasAgg(fig).draw()


def test_rolling_units_overlays_and_empty_windows(perf: Performance) -> None:
    fig = Figure()
    vol, ratio, empty = fig.subplots(3, 1)
    for name in ("Fund", "Later"):
        path = perf.rolling_volatility(name, 3)
        assert plots.rolling_metric(path, label=name, ax=vol) is vol
        np.testing.assert_array_equal(vol.lines[-1].get_xdata(), np.asarray(path.dates, dtype="datetime64[D]"))
        np.testing.assert_array_equal(vol.lines[-1].get_ydata(), path.values)
    assert isinstance(vol.yaxis.get_major_formatter(), PercentFormatter)
    assert vol.get_legend_handles_labels()[1] == ["Fund", "Later"]
    plots.rolling_metric(perf.rolling_sharpe("Fund", 3, 0.02), ax=ratio)
    assert not isinstance(ratio.yaxis.get_major_formatter(), PercentFormatter)
    assert ratio.get_ylabel() == "Sharpe ratio"
    with pytest.raises(ValueError, match="finite"):
        plots.rolling_metric(perf.rolling_returns("Fund", 100), ax=empty)
    with pytest.raises(ValueError, match="finite"):
        plots.rolling_metric(perf.rolling_volatility("Fund", 1), ax=empty)
    assert not empty.has_data()


def test_risk_return_uses_engine_annualization_and_ticker_order(perf: Performance) -> None:
    ax = plots.risk_return(perf, ax=Figure().subplots())
    np.testing.assert_array_equal(
        ax.collections[0].get_offsets().T, [perf.volatility(True).to_list(), perf.cagr().to_list()]
    )
    assert [t.get_text() for t in ax.texts] == perf.get_ticker_names()
    assert isinstance(ax.xaxis.get_major_formatter(), PercentFormatter)
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)


def test_relative_paths_use_only_paired_spans_and_rebase_drawdowns(perf: Performance) -> None:
    for metric, expected in (
        ("wealth", perf.cumulative_returns_outperformance()),
        ("drawdown", perf.drawdown_difference()),
    ):
        ax = Figure().subplots()
        ax.set_title("My comparison")
        for i in (0, 2):
            name = perf.get_ticker_names()[i]
            assert plots.relative_performance(perf, ticker=name, metric=metric, ax=ax) is ax
            line = ax.get_legend_handles_labels()[0][-1]
            np.testing.assert_array_equal(line.get_ydata(), expected[i])
            np.testing.assert_array_equal(line.get_xdata(), np.asarray(perf.get_paired_dates(i), dtype="datetime64[D]"))
        assert ax.get_title() == "My comparison"
        assert ax.get_legend_handles_labels()[1] == ["Fund vs Market", "Later vs Market"]


def test_rolling_greeks_link_values_to_window_ends_and_gap_at_constant_benchmark(perf: Performance) -> None:
    result = perf.rolling_greeks("Fund", 2, risk_free_rate=0.02)
    alpha, beta = Figure().subplots(2, 1)
    for ax, metric, expected in ((alpha, "alpha", result.alphas), (beta, "beta", result.betas)):
        assert plots.rolling_greeks(result, metric=metric, ax=ax) is ax
        np.testing.assert_array_equal(ax.lines[0].get_xdata(), np.asarray(result.dates, dtype="datetime64[D]"))
        np.testing.assert_array_equal(ax.lines[0].get_ydata(), expected)
        assert np.isnan(ax.lines[0].get_ydata()[-1])
    assert isinstance(alpha.yaxis.get_major_formatter(), PercentFormatter)
    assert not isinstance(beta.yaxis.get_major_formatter(), PercentFormatter)


def test_capture_ratios_exclude_benchmark_and_show_unavailable_regime(perf: Performance) -> None:
    top, bottom = Figure().subplots(2, 1)
    assert plots.capture_ratios(perf, ax=top) is top
    assert [tick.get_text() for tick in top.get_yticklabels()] == ["Fund", "Later"]
    for bars, values in zip(top.containers, [perf.up_capture(), perf.down_capture()], strict=True):
        assert [bar.get_width() for bar in bars] == [values["Fund"], values["Later"]]
    perf.reset_date_range("2024-12-31", "2025-02-28")
    plots.capture_ratios(perf, ax=bottom)
    assert [text.get_text() for text in bottom.texts] == ["Down N/A", "Down N/A"]
    assert bottom.get_legend_handles_labels()[1] == ["Up"]
    assert len(bottom.patches) == 2


def test_factor_betas_show_signed_exposures_in_fit_order() -> None:
    fit = multi_factor_greeks([0.04, -0.02, 0.03, 0.01], [[0.04, 0, 0, 0], [0, 0.03, 0, 0]], 12, "excess")
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="one label"):
        plots.factor_betas(fit, factor_names=["Market"], ax=ax)
    assert not ax.has_data()
    assert plots.factor_betas(fit, factor_names=["Market", "Style"], ax=ax) is ax
    assert [p.get_width() for p in ax.patches] == list(fit.betas)
    assert [t.get_text() for t in ax.get_yticklabels()] == ["Market", "Style"]


def test_failed_selections_leave_axes_untouched(perf: Performance) -> None:
    ax = Figure().subplots()
    with pytest.raises(KeyError):
        plots.monthly_returns(perf, ticker="Unknown", ax=ax)
    with pytest.raises(AnalyticsError):
        plots.period_returns(perf, ticker=-1, ax=ax)
    with pytest.raises(ValueError, match="wealth"):
        plots.relative_performance(perf, ticker="Fund", metric="other", ax=ax)
    no_benchmark = Performance(pd.DataFrame({"Fund": [1, 2]}, index=pd.date_range("2025-01-01", periods=2)))
    with pytest.raises(ValueError, match="benchmark"):
        plots.relative_performance(no_benchmark, ticker="Fund", ax=ax)
    with pytest.raises(ValueError, match="benchmark"):
        plots.capture_ratios(no_benchmark, ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()
