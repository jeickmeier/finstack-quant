"""Verify notebook composition and alignment of dated financial diagnostics."""

from __future__ import annotations

import json
import sys
from typing import TYPE_CHECKING

from matplotlib import pyplot as plt
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant import econ
from finstack_quant.reporting import plots

if TYPE_CHECKING:
    from finstack_quant._wire.econ import SignalStudy


def test_missing_optional_plot_dependency(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setitem(sys.modules, "matplotlib", None)
    with pytest.raises(ModuleNotFoundError, match=r"finstack-quant-py\[plots\]"):
        plots.var_backtest({"forecasts": [{"period": 1, "actual": 0.0, "failure": "missing"}]})


def test_replay_gaps_breaches_and_ties_match_engine() -> None:
    forecasts = [{"period": i, "issued": i - 1, "var": -0.02, "es": -0.03} for i in (2, 3, 5, 6)]
    spec = {"periods": [2, 3, 4, 5, 6], "window": 0, "model": {"external": forecasts}, "confidence": 0.95}
    replay = econ.risk_replay([-0.02, -0.04, -0.05, 0.02, 0.0], spec)
    fig = Figure()
    first, second = fig.subplots(2, 1, sharex=True)
    assert plots.var_backtest(replay, ax=first) is first
    assert isinstance(first.yaxis.get_major_formatter(), PercentFormatter)
    assert [row["breached"] for row in replay["forecasts"]] == [False, True, None, False, False]
    curves = {line.get_label(): line for line in first.lines}
    for name, value in (("VaR", -0.02), ("ES", -0.03)):
        np.testing.assert_array_equal(curves[name].get_xdata(), spec["periods"])
        np.testing.assert_allclose(curves[name].get_ydata(), [value, value, np.nan, value, value])
    points = {group.get_label(): group.get_offsets() for group in first.collections}
    np.testing.assert_array_equal(points["Breach"], [[3, -0.04]])
    np.testing.assert_array_equal(points["Unscored"], [[4, -0.05]])
    missing = econ.risk_replay([2, 0, -4, 1, 1], {**spec, "model": {"external": []}})
    plots.var_backtest(missing, currency="EUR", ax=second)
    assert second.get_title() == "No matched forecasts"
    assert second.get_ylabel() == "P&L (EUR)"
    assert "VaR" not in second.get_legend_handles_labels()[1]
    FigureCanvasAgg(fig).draw()


def test_axes_creation_does_not_show_or_modify_an_existing_panel(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(plt, "show", lambda: pytest.fail("plot called show()"))
    spec = {"periods": [0, 1, 2, 3], "window": 2, "model": "historical", "confidence": 0.95}
    replay = econ.risk_replay([0.02, 0.03, 0.04, -0.04], spec)
    before = set(plt.get_fignums())
    first = plots.var_backtest(replay)
    try:
        assert len(set(plt.get_fignums()) - before) == 1
        other = Figure().subplots()
        other.set_title("My own title")
        line = other.axhline(0.001)
        assert plots.var_backtest(replay, ax=other) is other
        assert other.lines[0] is line
        assert other.get_title() == "My own title"
        assert len(set(plt.get_fignums()) - before) == 1
        assert plt.gca() is first
    finally:
        plt.close(first.figure)


def _signal_study(copies: int) -> SignalStudy:
    panel = json.loads(econ.schema.get("forward_returns.schema.json"))["examples"][0]
    # Repeat the three one-period cross sections on distinct dates for the interval test.
    panel["rows"] = [{**row, "period": row["period"] + 3 * i} for i in range(copies) for row in panel["rows"]]
    return econ.signal_study(panel, {"signal": panel["names"][0], "quantiles": 2, "bandwidth": 0})


@pytest.fixture
def study() -> SignalStudy:
    return _signal_study(1)


def test_short_signal_study_shows_mean_without_an_interval(study: SignalStudy) -> None:
    summary = study["delays"][0]["rank_ic"]
    assert summary["disjoint_windows"] == 3
    assert summary["lower"] is None
    assert summary["upper"] is None
    ax = plots.signal_decay(study, metric="rank_ic", ax=Figure().subplots())
    assert ax.lines[1].get_ydata()[0] == summary["mean"]
    assert not ax.collections
    assert "CI unavailable" in ax.get_legend_handles_labels()[1]


def test_signal_estimates_use_engine_limits_and_quantile_order() -> None:
    study = _signal_study(6)
    fig = Figure()
    left, middle, right = fig.subplots(1, 3)
    profile = study["delays"][0]
    plots.signal_decay(study, metric="rank_ic", ax=left)
    assert left.lines[1].get_ydata()[0] == profile["rank_ic"]["mean"]
    limits = left.collections[0].get_segments()[0][:, 1]
    np.testing.assert_allclose(limits, [profile["rank_ic"]["lower"], profile["rank_ic"]["upper"]])
    plots.quantile_returns(study, ax=middle)
    np.testing.assert_allclose([p.get_height() for p in middle.patches], [q["mean"] for q in profile["quantiles"]])
    assert isinstance(middle.yaxis.get_major_formatter(), PercentFormatter)
    profile["dates"][1]["rank_ic"] = None
    plots.information_coefficient(study, ax=right)
    assert np.isnan(right.lines[-1].get_ydata()[1])
    assert right.lines[1].get_ydata()[1] == profile["dates"][1]["ic"]
    FigureCanvasAgg(fig).draw()


def test_missing_signal_data_never_appears_as_zero(study: SignalStudy) -> None:
    profile = study["delays"][0]
    profile["quantiles"][0]["mean"] = None
    profile["quantiles"][1]["upper"] = None
    ax = plots.quantile_returns(study, ax=Figure().subplots())
    assert ax.texts[0].get_text() == "N/A"
    assert len(ax.patches) == 1
    assert "CI unavailable" in ax.get_legend_handles_labels()[1]
    with pytest.raises(ValueError, match="Delay"):
        plots.information_coefficient(study, delay=100, ax=ax)
    with pytest.raises(ValueError, match="Choose"):
        plots.signal_decay(study, metric="wrong", ax=ax)
    for delay in study["delays"]:
        delay["ic"]["mean"] = None
    empty = Figure().subplots()
    with pytest.raises(ValueError, match="supported dates"):
        plots.signal_decay(study, ax=empty)
    assert not empty.get_title()
    assert not empty.has_data()


def test_unsupported_delays_remain_visible_on_long_axes(study: SignalStudy) -> None:
    first = study["delays"][0]
    study["delays"] = [first, {**first, "delay": 1}]
    for delay in range(2, 13):
        study["delays"].append({**first, "delay": delay, "ic": {**first["ic"], "mean": None}})
    ax = plots.signal_decay(study, ax=Figure().subplots())
    assert ax.get_xlim()[1] > 12
    assert len(ax.texts) == 11


def test_spread_training_cutoff_preserves_periods_and_frozen_scores() -> None:
    study = json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0]
    first, second = Figure().subplots(2, 1)
    plots.spread_history(study, unit="bp", ax=first)
    plots.spread_zscore(study, ax=second)
    assert first.lines[0].get_xdata()[-1] == study["spec"]["train_end"]
    assert first.lines[1].get_xdata()[0] == study["spec"]["train_end"] + 1
    np.testing.assert_array_equal(first.lines[1].get_xdata(), second.lines[0].get_xdata())
    np.testing.assert_array_equal(second.lines[0].get_ydata(), study["holdout_z_scores"])
    assert first.get_ylabel() == "bp"
