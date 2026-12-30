"""Draw live model reports against the controls in econ/tests/reference/reporting.md."""

from __future__ import annotations

import json
from typing import TYPE_CHECKING

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.collections import LineCollection
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from finstack_quant.econ import ReportFit


def _linear() -> ReportFit:
    return econ.report(json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0])


def test_report_charts_preserve_full_precision_and_use_existing_axes() -> None:
    report = _linear()
    figure = Figure(figsize=(11, 8), layout="constrained")
    (forest, prediction), (sample, residuals) = figure.subplots(2, 2)
    residuals.set_title("Existing title")
    residuals.set_xlabel("Fitted output")
    reference = residuals.axhline(1)
    assert report.plot(ax=forest) is forest
    assert report.plot.predictions(ax=prediction) is prediction
    assert report.plot.fitted(ax=sample) is sample
    assert report.plot.residuals(against="fitted", ax=residuals) is residuals
    FigureCanvasAgg(figure).draw()
    for panel in (forest, prediction):
        legend = panel.get_legend().get_window_extent()
        for interval in panel.collections[0].get_paths():
            assert not legend.overlaps(interval.get_extents(panel.transData))

    assert [tick.get_text() for tick in forest.get_yticklabels()] == ["x", "intercept"]
    assert forest.lines[-1].get_label() == "90% confidence interval"
    np.testing.assert_allclose(forest.lines[-1].get_xdata(), [1.3, 2.0], rtol=0, atol=1e-9)
    assert isinstance(forest.collections[0], LineCollection)
    np.testing.assert_allclose(
        forest.collections[0].get_segments(),
        [[[0.916178039272665, 1], [1.683821960727336, 1]], [[1.506354321323949, 0], [2.493645678676051, 0]]],
        rtol=0,
        atol=1e-9,
    )
    assert prediction.get_xlabel() == "Prediction row"
    assert prediction.get_ylabel() == "output"
    assert prediction.lines[0].get_linestyle() == "None"
    np.testing.assert_allclose(prediction.lines[0].get_ydata(), [5.9], rtol=0, atol=1e-9)
    assert isinstance(prediction.collections[0], LineCollection)
    np.testing.assert_allclose(
        prediction.collections[0].get_segments(), [[[1, 4.881235519806690], [1, 6.91876448019331]]], rtol=0, atol=1e-9
    )
    np.testing.assert_array_equal(sample.lines[0].get_ydata(), [0, 0, 2, 3, 5])
    np.testing.assert_allclose(sample.lines[1].get_ydata(), [-0.6, 0.7, 2, 3.3, 4.6], rtol=0, atol=1e-9)
    assert residuals.get_title() == "Existing title"
    assert residuals.get_xlabel() == "Fitted output"
    assert residuals.lines[0] is reference
    np.testing.assert_allclose(
        residuals.collections[0].get_offsets(),
        [[-0.6, 0.6], [0.7, -0.7], [2, 0], [3.3, -0.3], [4.6, 0.4]],
        rtol=0,
        atol=1e-9,
    )


def test_equation_and_term_selectors_preserve_quantile_axes_and_percentile_bounds() -> None:
    """Independent quantiles and cluster bootstrap controls in reference/2026-12-30-shared.md."""
    fit = econ.quantile(
        [[0], [1], [0], [1], [0], [1], [0], [1], [0], [1]],
        [0, 2, 1, 4, 2, 8, 3, 15, 4, 19],
        {
            "names": ["x"],
            "intercept": True,
            "quantiles": [0.25, 0.75],
            "bootstrap": {"seed": 11, "replications": 24, "level": 0.9, "clusters": [1, 1, 2, 2, 3, 3, 4, 4, 5, 5]},
        },
    )
    report = econ.report({"model": {"kind": "quantile", "fit": fit, "response": "y", "predict": [0, 1]}})
    figure = Figure(figsize=(11, 8), layout="constrained")
    (forest, single), (prediction, sample) = figure.subplots(2, 2)
    report.plot.coefficients(terms="x", ax=forest)
    report.plot.coefficients(equation="y [q=0.25]", terms=["x", "intercept"], ax=single)
    report.plot.predictions(equation="y [q=0.75]", ax=prediction)
    report.plot.fitted(equation="y [q=0.25]", ax=sample)
    FigureCanvasAgg(figure).draw()
    assert [tick.get_text() for tick in forest.get_yticklabels()] == ["y [q=0.25] · x", "y [q=0.75] · x"]
    assert forest.lines[-1].get_label() == "90% percentile interval"
    np.testing.assert_allclose(forest.lines[-1].get_xdata(), [3, 12], rtol=0, atol=1e-10)
    assert isinstance(forest.collections[0], LineCollection)
    np.testing.assert_allclose(
        forest.collections[0].get_segments(), [[[2, 1], [12, 1]], [[3.45, 0], [15, 0]]], rtol=0, atol=1e-10
    )
    np.testing.assert_allclose(single.lines[-1].get_xdata(), [3, 1], rtol=0, atol=1e-10)
    np.testing.assert_allclose(prediction.lines[0].get_ydata(), [3, 15], rtol=0, atol=1e-10)
    assert not prediction.collections
    assert len(sample.lines) == 1
    np.testing.assert_allclose(sample.lines[0].get_ydata(), [1, 4, 1, 4, 1, 4, 1, 4, 1, 4], rtol=0, atol=1e-10)
    with pytest.raises(ValueError, match="equation"):
        report.plot.residuals(ax=sample)
    with pytest.raises(ValueError, match="equation"):
        report.plot.predictions(equation="y", ax=prediction)


def test_arima_forecast_uses_steps_and_residuals_keep_original_row_indices() -> None:
    fit = econ.arima([1, 1, 0, 0, 1], {"p": 1, "d": 0, "q": 0, "intercept": False, "select_p": False, "horizon": 2})
    report = econ.report({
        "model": {"kind": "arima", "fit": json.loads(fit.to_json()), "response": "level"},
        "scope": {"simultaneous": True},
    })
    figure = Figure(figsize=(12, 4), layout="constrained")
    coefficients, forecast, residuals = figure.subplots(1, 3)
    report.plot(ax=coefficients)
    report.plot.predictions(ax=forecast)
    report.plot.residuals(ax=residuals)
    FigureCanvasAgg(figure).draw()
    assert not coefficients.collections
    assert coefficients.lines[-1].get_label() == "Interval unavailable"
    assert coefficients.get_xlabel() == "Estimate"
    assert forecast.get_xlabel() == "Forecast step"
    assert forecast.collections[0].get_label() == "68% simultaneous prediction interval"
    np.testing.assert_array_equal(forecast.lines[0].get_xdata(), [1, 2])
    np.testing.assert_allclose(forecast.lines[0].get_ydata(), [0.5, 0.25], rtol=0, atol=1e-9)
    np.testing.assert_array_equal(residuals.collections[0].get_offsets()[:, 0], [1, 2, 3, 4])
    with pytest.raises(ValueError, match="fitted"):
        report.plot.fitted(ax=forecast)
    with pytest.raises(ValueError, match="fitted"):
        report.plot.residuals(against="fitted", ax=residuals)


def test_invalid_selectors_leave_axes_untouched() -> None:
    ax = Figure().subplots()
    report = _linear()
    for terms in ([], ["x", "x"], ["unknown"]):
        with pytest.raises(ValueError, match="terms"):
            report.plot.coefficients(terms=terms, ax=ax)
    with pytest.raises(ValueError, match="equation"):
        report.plot(equation="unknown", ax=ax)
    assert not ax.has_data()


def test_default_figure_displays_equation_literally_and_missing_predictions_fail() -> None:
    from matplotlib import pyplot as plt

    spec = json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0]
    spec["model"]["response"] = "Sales $US$"
    spec["model"]["predict"] = None
    report = econ.report(spec)
    ax = report.plot()
    try:
        assert ax.get_title() == "Coefficients · Sales $US$"
        assert not ax.title.get_parse_math()
        assert not ax.title.get_usetex()
        with pytest.raises(ValueError, match="predictions"):
            report.plot.predictions(ax=ax)
    finally:
        plt.close(ax.get_figure(root=True))
