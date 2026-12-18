"""Verify model charts preserve fitted quantities and time alignment."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ
from finstack_quant.reporting import plots


def test_pca_preserves_unrenormalized_shares_and_signed_loading_axes() -> None:
    fit = econ.pca(
        [[-2, -1, 0], [-1, 3, 2], [0, 0, -1], [1, 1, 2], [3, 0, -4]],
        {"names": ["2y", "5y", "10y"], "components": 2, "standardize": True},
    )
    fig = Figure()
    scree, loadings = fig.subplots(1, 2)
    assert plots.pca_scree(fit, ax=scree) is scree
    assert plots.pca_loadings(fit, ax=loadings) is loadings
    assert len(fig.axes) == 2
    FigureCanvasAgg(fig).draw()
    # NumPy eigvalsh of the sample correlation matrix, normalized by the full trace of three.
    np.testing.assert_allclose(scree.lines[0].get_ydata(), [0.6215968934035276, 0.3162467950399472], rtol=0, atol=1e-13)
    np.testing.assert_array_equal(scree.lines[0].get_xdata(), [1, 2])
    np.testing.assert_array_equal(scree.lines[0].get_ydata(), fit["explained_variance"])
    assert "%" in scree.yaxis.get_major_formatter()(0.5)
    np.testing.assert_array_equal(loadings.images[0].get_array(), fit["loadings"])
    assert loadings.images[0].get_clim() == (-1, 1)
    assert [t.get_text() for t in loadings.get_xticklabels()] == ["PC1", "PC2"]
    assert [t.get_text() for t in loadings.get_yticklabels()] == fit["names"]
    invalid = {**fit, "components": 3}
    with pytest.raises(ValueError, match="variance share"):
        plots.pca_scree(invalid, ax=scree)
    with pytest.raises(ValueError, match="matrix"):
        plots.pca_loadings(invalid, ax=loadings)


def test_filtered_state_selects_higher_variance_and_handles_ties_and_lags() -> None:
    y = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    fit = econ.regime({"y": y, "names": [], "x": [], "lags": 0, "train_rows": len(y)})
    assert fit["variances"][1] > fit["variances"][0]
    ax = plots.regime_probability(fit, ax=Figure().subplots())
    assert len(ax.lines) == 1
    assert ax.get_ylim() == (0, 1)
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [row[1] for row in fit["filtered"]])
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), list(range(1, len(y) + 1)))
    assert "full-window" in ax.get_title()
    both = plots.regime_probability(fit, smoothed=True, ax=Figure().subplots())
    np.testing.assert_array_equal(both.lines[1].get_ydata(), [row[1] for row in fit["smoothed"]])
    assert "retrospective" in both.lines[1].get_label()

    # Opposite mean & variance ordering selects state 0 for high-variance plotting.
    y_opp = [-3.0, -1.4, -1.8, -2.1, 1.8, 1.9, 2.1, 2.0, -2.5, -1.5, -1.6, -1.9, 2.1, 1.8, 1.95, 2.0]
    opp_fit = econ.regime({"y": y_opp, "names": [], "x": [], "lags": 0, "train_rows": len(y_opp)})
    assert opp_fit["means"][0] < opp_fit["means"][1]
    assert opp_fit["variances"][0] > opp_fit["variances"][1]
    opp_ax = plots.regime_probability(opp_fit, ax=Figure().subplots())
    np.testing.assert_array_equal(opp_ax.lines[0].get_ydata(), [row[0] for row in opp_fit["filtered"]])
    assert "High-variance" in opp_ax.get_title()

    # Equal variances label by state without claiming high-variance, and respect first > 0 lag offset.
    equal_var = {
        **opp_fit,
        "first": 2,
        "train_rows": 12,
        "variances": [1.5, 1.5],
        "filtered": opp_fit["filtered"][2:],
        "smoothed": opp_fit["smoothed"][2:],
    }
    eq_ax = plots.regime_probability(equal_var, ax=Figure().subplots())
    assert "High-variance" not in eq_ax.get_title()
    assert "State 2" in eq_ax.get_title()
    assert "frozen training fit" in eq_ax.get_title()
    np.testing.assert_array_equal(eq_ax.lines[0].get_xdata(), list(range(3, 3 + len(equal_var["filtered"]))))

    fit["smoothed"][0].pop()
    with pytest.raises(ValueError, match="two state"):
        plots.regime_probability(fit, smoothed=True, ax=ax)


@pytest.mark.parametrize("horizon", [1, 4])
def test_conditional_variance_starts_forecast_after_sample_in_squared_units(horizon: int) -> None:
    fit = json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0]
    forecast = econ.volatility_forecast(fit, {"horizon": horizon, "seed": 42})
    fig = Figure()
    history, extended = fig.subplots(2)
    assert plots.conditional_variance(fit, ax=history) is history
    assert len(history.lines) == 1
    assert plots.conditional_variance(fit, forecast=forecast, ax=extended) is extended
    FigureCanvasAgg(fig).draw()
    n = fit["n_obs"]
    fitted, projected = extended.lines
    np.testing.assert_array_equal(fitted.get_xdata(), range(1, n + 1))
    np.testing.assert_array_equal(fitted.get_ydata(), fit["variance"])
    np.testing.assert_array_equal(projected.get_xdata(), range(n + 1, n + 1 + horizon))
    np.testing.assert_array_equal(projected.get_ydata(), forecast["variance"])
    assert "squared" in extended.get_ylabel()
    forecast["variance"].pop()
    with pytest.raises(ValueError, match="forecast variance"):
        plots.conditional_variance(fit, forecast=forecast, ax=extended)
