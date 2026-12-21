"""Verify regression plots retain the engine's coordinates, support and inference."""

from __future__ import annotations

from statistics import fmean
from typing import TYPE_CHECKING

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ
from finstack_quant.reporting import plots

if TYPE_CHECKING:
    from finstack_quant._wire.econ import LinearFit, RollingFit


def _fit(*, exact: bool = False) -> LinearFit:
    return econ.linear(
        [[-2], [-1], [0], [1], [2]],
        [0, 1, 2, 3, 4] if exact else [0, 0, 2, 3, 5],
        {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.9},
    )


def test_regression_panels_preserve_fit_order_units_and_interval_limits() -> None:
    fit = _fit()
    fig = Figure(figsize=(12, 4))
    forest, residuals, influence = fig.subplots(1, 3)
    assert plots.coefficients(fit, ax=forest) is forest
    assert plots.residuals(fit, ax=residuals) is residuals
    assert plots.influence(fit, ax=influence) is influence
    assert len(fig.axes) == 3
    FigureCanvasAgg(fig).draw()

    assert [tick.get_text() for tick in forest.get_yticklabels()] == fit["names"]
    points = forest.lines[-1]
    assert points.get_label() == "90% pointwise CI"
    np.testing.assert_array_equal(points.get_xdata(), fit["coefficients"])
    np.testing.assert_array_equal(points.get_ydata(), forest.get_yticks())
    segments = np.asarray(forest.collections[0].get_segments())
    np.testing.assert_array_equal(segments[:, 0, 0], fit["lower"])
    np.testing.assert_array_equal(segments[:, 1, 0], fit["upper"])
    np.testing.assert_array_equal(residuals.collections[0].get_offsets().T, [fit["rows"], fit["residuals"]])
    dots = influence.collections[0]
    np.testing.assert_array_equal(dots.get_offsets().T, [fit["leverage"], fit["residuals"]])
    np.testing.assert_array_equal(np.argsort(dots.get_sizes()), np.argsort(fit["cooks_distance"]))
    assert f"Row {np.argmax(fit['cooks_distance'])}" in influence.texts[0].get_text()


def test_perfect_fit_displays_estimates_without_fabricated_intervals_or_distances() -> None:
    fit = _fit(exact=True)
    forest, influence = Figure().subplots(1, 2)
    plots.coefficients(fit, ax=forest)
    plots.influence(fit, ax=influence)
    assert not forest.collections
    assert forest.lines[-1].get_label() == "CI unavailable"
    np.testing.assert_array_equal(forest.lines[-1].get_xdata(), fit["coefficients"])
    assert influence.collections[0].get_label() == "Distance unavailable"
    assert not influence.texts
    fit["leverage"] = None
    with pytest.raises(ValueError, match="leverage"):
        plots.influence(fit, ax=influence)


@pytest.mark.parametrize("kind", ["acf", "pacf"])
def test_correlogram_omits_zero_lag_and_preserves_ljung_box(kind: str) -> None:
    fit = econ.correlogram(
        [1, 2, 1, 2, 1, 2], {"max_lag": 3, "fit_df": 1, "bandwidth": 1, "kernel": "bartlett", "demean": True}
    )
    ax = plots.correlogram(fit, kind=kind, ax=Figure().subplots())
    assert f"p = {fit['p_value']:.3g}" in ax.get_title()
    np.testing.assert_array_equal([bar.get_height() for bar in ax.patches], fit[kind][1:])
    with pytest.raises(ValueError, match="kind"):
        plots.correlogram(fit, kind="other", ax=ax)


def test_correlogram_retains_calendar_gaps_and_unavailable_reason() -> None:
    fit = econ.correlogram(
        [1, 2, 1, 2, 1, 2],
        {
            "max_lag": 3,
            "fit_df": 0,
            "bandwidth": 1,
            "kernel": "bartlett",
            "demean": True,
            "periods": list(range(0, 12, 2)),
        },
    )
    ax = plots.correlogram(fit, ax=Figure().subplots())
    assert fit["unavailable"] in ax.get_title()
    (bar,) = ax.patches
    assert bar.get_x() + bar.get_width() / 2 == pytest.approx(2.0)
    assert bar.get_height() == fit["acf"][2]


def _rolling(window: int) -> RollingFit:
    return econ.rolling_linear(
        [[i] for i in range(1, 9)],
        [1, 4, 3, 8, 9, 8, 10, 13],
        {
            "names": ["market"],
            "intercept": True,
            "window": window,
            "periods": [1, 2, 3, 4, 5, 7, 8, 9],
            "bandwidth": 1,
            "kernel": "bartlett",
            "level": 0.95,
        },
    )


def test_rolling_exposure_uses_window_end_periods_and_breaks_band_at_missing_limits() -> None:
    fit = _rolling(4)
    fit["lower"][2][1] = fit["upper"][2][1] = None
    ax = plots.rolling_coefficient(fit, "market", ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), fit["end_periods"])
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [row[1] for row in fit["coefficients"]])
    np.testing.assert_array_equal(ax.lines[2].get_xdata(), [7])
    first, second = ax.collections[0].get_paths()
    assert set(first.vertices[:, 0]) == {4, 5}
    assert set(second.vertices[:, 0]) == {8, 9}
    plots.rolling_coefficient(fit, "intercept", ax=ax)
    assert ax.get_legend_handles_labels()[1] == [
        "market · 95% pointwise CI",
        "market · CI unavailable",
        "intercept · 95% pointwise CI",
    ]
    with pytest.raises(ValueError, match="Unknown coefficient"):
        plots.rolling_coefficient(fit, "other", ax=ax)


def test_single_rolling_window_has_visible_interval_and_marker() -> None:
    fit = _rolling(8)
    ax = plots.rolling_coefficient(fit, "intercept", ax=Figure().subplots())
    assert ax.get_legend_handles_labels()[1] == ["intercept · 95% pointwise CI"]
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), [9])
    (interval,) = ax.collections[0].get_segments()
    np.testing.assert_array_equal(interval[:, 1], [fit["lower"][0][0], fit["upper"][0][0]])


def test_event_study_respects_reference_and_unsupported_horizons() -> None:
    fit = econ.did(
        [0, 1, 2, 3, 1, 2, 5, 6, 1, 3, 6, 7, 1, 1, 1, 1],
        [False, False, True, True] * 2 + [False] * 8,
        {"entities": [0] * 4 + [1] * 4 + [2] * 4 + [3] * 4, "periods": [1, 2, 3, 5] * 4, "level": 0.9},
    )
    ax = plots.event_study(fit, ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), [-2, -1, 0, 2])
    np.testing.assert_array_equal(ax.lines[-1].get_ydata(), [event["effect"]["estimate"] for event in fit["events"]])
    segments = np.asarray(ax.collections[0].get_segments())
    np.testing.assert_array_equal(segments[:, 0, 1], [event["effect"]["lower"] for event in fit["events"]])
    np.testing.assert_array_equal(segments[:, 1, 1], [event["effect"]["upper"] for event in fit["events"]])


def test_event_study_marks_singleton_inference_as_unavailable() -> None:
    fit = econ.did(
        [0, 4, 1, 2], [False, True, False, False], {"entities": [0, 0, 1, 1], "periods": [1, 2, 1, 2], "level": 0.95}
    )
    ax = plots.event_study(fit, ax=Figure().subplots())
    known, unknown = ax.lines[-2:]
    np.testing.assert_array_equal(known.get_xydata(), [[-1, 0]])
    np.testing.assert_array_equal(unknown.get_xydata(), [[0, 3]])
    assert unknown.get_label() == "CI unavailable"


def test_coefficients_compare_one_term_across_fits_and_metric_tests_share_a_null() -> None:
    spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
    first = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
    second = econ.linear([[-2], [-1], [0], [1], [2]], [1, 0, 2, 4, 5], spec)
    ax = plots.coefficients({"OLS": first, "Other": second}, term="market", reference=1.0, ax=Figure().subplots())
    points = ax.lines[1]
    np.testing.assert_array_equal(points.get_xdata(), [first["coefficients"][1], second["coefficients"][1]])
    assert list(ax.lines[0].get_xdata()) == [1.0, 1.0]
    with pytest.raises(ValueError, match="absent"):
        plots.coefficients({"OLS": first}, term="rates", ax=Figure().subplots())
    with pytest.raises(ValueError, match="Name the term"):
        plots.coefficients({"OLS": first}, ax=Figure().subplots())
    resampling = {"block_length": 2, "replications": 99, "seed": 7}
    tests = {
        name: econ.metric_test(series, None, fmean, resampling)
        for name, series in {"A": [0.01, 0.02, -0.01, 0.03], "B": [0.0, -0.01, 0.01, 0.0]}.items()
    }
    forest = plots.metric_tests(tests, xlabel="Mean (bp)", factor=1e4, ax=Figure().subplots())
    np.testing.assert_array_equal(forest.lines[1].get_xdata(), [tests["A"]["estimate"], tests["B"]["estimate"]])
    assert forest.xaxis.get_major_formatter()(0.0001) == "1"
    with pytest.raises(ValueError, match="factor"):
        plots.metric_tests(tests, factor=0.0, ax=Figure().subplots())
