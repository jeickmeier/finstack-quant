"""Scenario labels and fitted units in notebook regression tables."""

import pandas as pd
import pytest

from finstack_quant import econ
from finstack_quant.reporting import tables


def test_mean_and_huber_paths_retain_the_case_index() -> None:
    # Symmetric pairs around the line y = 2 + 3x. The paired residuals
    # have opposite signs and equal magnitudes within every x group.
    x = [[0], [0], [1], [1], [2], [2], [3], [3]]
    y = [1, 3, 4, 6, 7, 9, 10, 12]
    spec = {"names": ["x"], "intercept": True}
    cases = pd.DataFrame({"x": [4, 2]}, index=pd.Index(["stress", "base"], name="case"))
    ols = econ.linear(x, y, {**spec, "covariance": "hc0", "level": 0.95})
    huber = econ.robust(x, y, spec)
    for fit, label in [(ols, "mean"), (huber, "location")]:
        frame = tables.predictions(fit, cases)
        pd.testing.assert_index_equal(frame.index, cases.index)
        assert frame.columns.tolist() == [label]
        assert frame[label].tolist() == pytest.approx([14.0, 8.0], abs=1e-10)
        with pytest.raises(ValueError, match="names"):
            tables.predictions(fit, cases.rename(columns={"x": "other"}))


def test_logit_uses_probabilities_and_quantile_columns_are_numeric() -> None:
    # Two groups with exact event frequencies of one and three in four.
    fit = econ.logit([[0]] * 4 + [[1]] * 4, [0, 0, 0, 1, 0, 1, 1, 1], {"names": ["x"], "intercept": True})
    cases = pd.DataFrame({"x": [1, 0]}, index=["high", "low"])
    scores = tables.predictions(fit, cases)
    assert scores.loc["high", "probability"] == pytest.approx(0.75)
    assert scores.loc["low", "probability"] == pytest.approx(0.25)

    # Intercept-only empirical quartiles are the second and fourth order statistics.
    quantiles = econ.quantile([], [0, 1, 3, 5, 100], {"names": [], "intercept": True, "quantiles": [0.25, 0.75]})
    estimates = tables.predictions(quantiles, pd.DataFrame(index=["base"]))
    assert estimates.columns.name == "quantile"
    assert estimates.loc["base", 0.25] == pytest.approx(1.0)
    assert estimates.loc["base", 0.75] == pytest.approx(5.0)
    with pytest.raises(ValueError, match="intercept-only"):
        tables.predictions(quantiles, pd.DataFrame(index=["first", "second"]))
    with pytest.raises(ValueError, match="at least one case"):
        tables.predictions(quantiles, pd.DataFrame())
