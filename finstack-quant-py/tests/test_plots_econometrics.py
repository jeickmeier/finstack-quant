"""Check the plotted series against live econometric model results."""

from __future__ import annotations

import json
from typing import TYPE_CHECKING

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ
from finstack_quant.reporting import plots

if TYPE_CHECKING:
    from finstack_quant._wire.econ import VarFit


def _system() -> VarFit:
    return econ.var(
        [[1, 0], [2, -1], [3, 1], [1, 2], [2, 1], [3, 3], [4, -1], [1, 3]],
        {"names": ["x", "y"], "intercept": True, "lags": 1, "horizon": 3},
    )


def test_var_response_and_variance_shares_preserve_shock_order_and_distinct_start_steps() -> None:
    fit = _system()
    fig = Figure(figsize=(11, 4))
    left, right = fig.subplots(1, 2)
    assert plots.impulse_response(fit, "y", "x", ax=left) is left
    assert plots.variance_decomposition(fit, "y", ax=right) is right
    FigureCanvasAgg(fig).draw()
    np.testing.assert_array_equal(left.lines[0].get_xdata(), [0, 1, 2, 3])
    np.testing.assert_array_equal(left.lines[0].get_ydata(), np.reshape(fit["irf"], (4, 2, 2))[:, 1, 0])
    assert left.lines[0].get_ydata()[0] != 0
    shares = np.reshape(fit["fevd"], (3, 2, 2))[:, 1, :]
    assert [bars.get_label() for bars in right.containers] == ["x", "y"]
    for i, bars in enumerate(right.containers):
        np.testing.assert_allclose([bar.get_height() for bar in bars], shares[:, i], atol=1e-15, rtol=0)
        np.testing.assert_allclose([bar.get_x() + bar.get_width() / 2 for bar in bars], [1, 2, 3])
    np.testing.assert_array_equal([bar.get_y() for bar in right.containers[1]], shares[:, 0])
    assert "%" in right.yaxis.get_major_formatter()(0.5)


def test_unstable_var_is_visible_and_names_are_unambiguous() -> None:
    fit = _system()
    fit["stable"] = False
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="series"):
        plots.forecast_path(fit, ax=ax)
    with pytest.raises(ValueError, match="series"):
        plots.impulse_response(fit, "x", "missing", ax=ax)
    with pytest.raises(ValueError, match="series"):
        plots.variance_decomposition(fit, "missing", ax=ax)
    assert not ax.has_data()
    plots.forecast_path(fit, series="y", ax=ax)
    assert "unstable" in ax.get_title()
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), fit["forecasts"][1::2])


def test_arima_forecast_keeps_history_at_and_before_the_origin() -> None:
    y = [1, 3, 4, 7, 9]
    fit = econ.arima(y, {"p": 0, "d": 1, "q": 0, "intercept": True, "select_p": False, "horizon": 2})
    ax = plots.forecast_path(fit, history=y[-3:], ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [-2, -1, 0])
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), y[-3:])
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), [1, 2])
    np.testing.assert_array_equal(ax.lines[-1].get_ydata(), fit["forecasts"])
    with pytest.raises(ValueError, match="ARIMA"):
        plots.forecast_path(fit, series="x", ax=ax)
    with pytest.raises(ValueError, match="History"):
        plots.forecast_path(fit, history=[], ax=ax)


def test_kalman_has_distinct_paths_preserving_missing_periods() -> None:
    fit = econ.kalman(
        [10, None, 12],
        {
            "initial_mean": [10, 0],
            "initial_covariance": [1, 0, 0, 1],
            "transition": [1, 1, 0, 1],
            "state_offset": [0, 0],
            "process_covariance": [0.5, 0, 0, 0.2],
            "observation": [1, 0],
            "observation_offset": [0],
            "measurement_covariance": [1],
            "horizon": 1,
        },
    )
    ax = plots.kalman_state(fit, state=1, smoothed=True, ax=Figure().subplots())
    for line, key in zip(ax.lines, ["predicted_mean", "filtered_mean", "smoothed_mean"], strict=True):
        np.testing.assert_array_equal(line.get_xdata(), [1, 2, 3])
        np.testing.assert_array_equal(line.get_ydata(), fit[key][1::2])
    assert fit["observed"] == 2
    assert len(plots.kalman_state(fit, ax=Figure().subplots()).lines) == 2
    with pytest.raises(ValueError, match="state"):
        plots.kalman_state(fit, state=-1, ax=ax)


def test_forecast_revision_keeps_news_separate_from_outcome_revisions() -> None:
    spec = {
        "target": "FCF",
        "period": 4,
        "decision": 10,
        "components": [{"model": "plan", "weight": 1, "forecast": 10}],
        "actual": {"first": 13, "first_day": 20, "latest": 14, "latest_day": 25},
    }
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="update"):
        plots.forecast_revision(econ.explain_forecast(spec), ax=ax)
    report = econ.explain_forecast({
        **spec,
        "update": {
            "decision": 15,
            "components": [
                {"model": "plan", "weight": 1, "forecast": 12, "revised": 11, "news": 13, "assumptions": 10},
            ],
        },
    })
    plots.forecast_revision(report, ax=ax)
    assert [bar.get_y() for bar in ax.patches] == [0, 10, 11, 13, 10, 0]
    assert [bar.get_height() for bar in ax.patches] == [10, 1, 2, -3, 2, 12]
    assert report["update"] is not None
    assert ax.patches[-1].get_height() == report["update"]["forecast"]


def test_matched_forecast_scores_have_signed_bias_and_calibration_only_where_available() -> None:
    spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
    summary = econ.evaluate_forecasts(spec)["summaries"][0]
    fig = Figure(figsize=(12, 4))
    errors, calibration = fig.subplots(1, 2)
    plots.forecast_errors(summary, ax=errors)
    plots.quantile_calibration(summary, ax=calibration)
    FigureCanvasAgg(fig).draw()
    assert summary["policy"] in errors.get_title()
    assert summary["unit"] in errors.get_ylabel()
    assert [bar.get_height() for bar in errors.containers[0]] == [1, 10, -4]
    assert [bar.get_height() for bar in errors.containers[1]] == [1, 10, 4]
    assert len(calibration.lines) == 2
    assert calibration.lines[1].get_label() == "challenger"
    np.testing.assert_array_equal(calibration.lines[1].get_ydata(), [0, 1, 1])
    summary["scores"] = {}
    with pytest.raises(ValueError, match="matched"):
        plots.forecast_errors(summary, ax=errors)
    with pytest.raises(ValueError, match="quantile"):
        plots.quantile_calibration(summary, ax=calibration)


@pytest.mark.parametrize(("method", "baseline"), [("additive", 0), ("multiplicative", 1)])
def test_sector_effects_keep_neutral_reference_and_engine_total(method: str, baseline: int) -> None:
    spec = json.loads(econ.schema.get("decomposition_spec.schema.json"))["examples"][0]
    fit = econ.decompose({**spec, "method": method})
    ax = plots.output_decomposition(fit, ax=Figure().subplots())
    assert [bar.get_y() for bar in ax.patches] == [baseline] * 2
    np.testing.assert_allclose(
        [bar.get_height() + baseline for bar in ax.patches], [fit["technology"][0], fit["final_demand"][0]]
    )
    np.testing.assert_array_equal(ax.collections[0].get_offsets()[:, 1], fit["change"])
