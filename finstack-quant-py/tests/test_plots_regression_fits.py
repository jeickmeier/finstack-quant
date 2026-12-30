"""Check that the regression plots keep each native fit's units, order and inference."""

from __future__ import annotations

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.collections import LineCollection
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ


def test_huber_forest_reuses_axes_and_shows_stored_percentile_limits() -> None:
    fit = econ.robust(
        [[-2], [-1], [0], [1], [2]] * 3,
        [-0.1, -0.1, 2.9, 3.9, 7.9, 0, 0, 3, 4, 8, 0.1, 0.1, 3.1, 4.1, 8.1],
        {
            "names": ["signal"],
            "intercept": True,
            "bootstrap": {"seed": 67, "replications": 20, "level": 0.9, "clusters": [0] * 5 + [1] * 5 + [2] * 5},
        },
    )
    fig = Figure()
    ax = fig.subplots()
    ax.set_title("Training sample")
    line = ax.axvline(-1)
    assert fit.plot(reference=1.0, xlabel="Sales (USD m)", ax=ax) is ax
    FigureCanvasAgg(fig).draw()
    assert ax.get_title() == "Training sample"
    assert ax.get_xlabel() == "Sales (USD m)"
    assert ax.lines[0] is line
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [1.0, 1.0])
    assert [tick.get_text() for tick in ax.get_yticklabels()] == fit.names
    assert ax.lines[-1].get_label() == "90% pointwise percentile CI"
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), fit.coefficients)
    limits = fit.uncertainty
    assert limits is not None
    whiskers = ax.collections[0]
    assert isinstance(whiskers, LineCollection)
    segments = np.asarray(whiskers.get_segments())
    np.testing.assert_array_equal(segments[:, 0, 0], limits["lower"])
    np.testing.assert_array_equal(segments[:, 1, 0], limits["upper"])


def test_logit_displays_model_standard_errors_on_log_odds_scale() -> None:
    fit = econ.logit(
        [[0]] * 4 + [[1]] * 4,
        [0, 0, 0, 1, 0, 1, 1, 1],
        {"names": ["event"], "intercept": True},
    )
    ax = Figure().subplots()
    assert fit.plot(ax=ax) is ax
    assert ax.get_xlabel() == "Log odds"
    assert [tick.get_text() for tick in ax.get_yticklabels()] == fit.names
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), fit.coefficients)
    assert ax.get_legend_handles_labels()[1] == ["Estimate ± 1 SE"]
    # Group odds 1:3 and 3:1 give log(1/3) ± sqrt(4/3) and log(9) ± sqrt(8/3).
    whiskers = ax.collections[0]
    assert isinstance(whiskers, LineCollection)
    segments = np.asarray(whiskers.get_segments())
    np.testing.assert_allclose(
        segments[:, :, 0],
        [[-2.253312827047361, 0.0560882497111417], [0.5642314154807675, 3.830217739191672]],
        atol=1e-8,
        rtol=0,
    )


def test_estimate_only_plots_do_not_invent_limits() -> None:
    huber = econ.robust([], [1, 2, 3, 4, 5], {"names": [], "intercept": True})
    ridge = econ.logit([[0], [0], [1], [1]], [0, 0, 1, 1], {"names": ["event"], "intercept": True, "ridge": 1.0})
    median = econ.quantile([], [1, 2, 3, 4, 5], {"names": [], "intercept": True, "quantiles": [0.5]})
    fig = Figure(figsize=(12, 4))
    panels = fig.subplots(1, 3)
    for ax, fit in zip(panels, (huber, ridge, median), strict=True):
        assert fit.plot(ax=ax) is ax
        assert not ax.collections
        assert ax.lines[-1].get_label() == "Estimate only"
        np.testing.assert_array_equal(ax.lines[-1].get_xdata(), fit.to_arrow().to_dict()["estimate"])
    FigureCanvasAgg(fig).draw()
    assert len(fig.axes) == 3


def test_quantile_term_selection_preserves_each_bootstrap_row() -> None:
    fit = econ.quantile(
        [[0]] * 5 + [[1]] * 5,
        [-10, -3, 0, 3, 10, -2, -1, 0, 1, 2],
        {
            "names": ["market"],
            "intercept": True,
            "quantiles": [0.25, 0.75],
            "bootstrap": {"seed": 42, "replications": 20},
        },
    )
    whole, selected = Figure().subplots(1, 2)
    assert fit.plot(ax=whole) is whole
    assert fit.plot("market", ax=selected) is selected
    assert [tick.get_text() for tick in whole.get_yticklabels()] == [
        "intercept · τ=0.25",
        "market · τ=0.25",
        "intercept · τ=0.75",
        "market · τ=0.75",
    ]
    assert [tick.get_text() for tick in selected.get_yticklabels()] == ["market · τ=0.25", "market · τ=0.75"]
    np.testing.assert_array_equal(selected.lines[-1].get_xdata(), [fit.coefficients[0][1], fit.coefficients[1][1]])
    limits = fit.uncertainty
    assert limits is not None
    assert limits["lower"] is not None
    assert limits["upper"] is not None
    segments = np.asarray(selected.collections[0].get_segments())
    np.testing.assert_array_equal(segments[:, 0, 0], limits["lower"][1::2])
    np.testing.assert_array_equal(segments[:, 1, 0], limits["upper"][1::2])
    with pytest.raises(ValueError, match="Unknown coefficient"):
        fit.plot("other", ax=selected)


def test_failed_cluster_bootstrap_keeps_estimates_and_marks_unavailable_intervals() -> None:
    # Sampling either cluster alone makes the regression design singular.
    fit = econ.quantile(
        [[0]] * 5 + [[1]] * 5,
        [-10, -3, 0, 3, 10, -2, -1, 0, 1, 2],
        {
            "names": ["market"],
            "intercept": True,
            "quantiles": [0.25, 0.75],
            "bootstrap": {"seed": 42, "replications": 20, "clusters": [0] * 5 + [1] * 5},
        },
    )
    limits = fit.uncertainty
    assert limits is not None
    assert limits["lower"] is None
    ax = fit.plot(ax=Figure().subplots())
    assert not ax.collections
    assert ax.lines[-1].get_marker() == "x"
    assert ax.lines[-1].get_label() == "Interval unavailable"
    np.testing.assert_array_equal(ax.lines[-1].get_xdata(), fit.to_arrow().to_dict()["estimate"])
