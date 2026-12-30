"""Verify bound charts against the published Econ example records."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import econ


def test_structural_coefficients_and_retained_panel_rows() -> None:
    iv_record = json.loads(econ.schema.get("iv_fit.schema.json"))["examples"][0]
    fe_record = json.loads(econ.schema.get("fe_fit.schema.json"))["examples"][0]
    iv = econ.IvFit.from_json(json.dumps(iv_record))
    fe = econ.FeFit.from_json(json.dumps(fe_record))
    fig = Figure(figsize=(13, 4), layout="constrained")
    left, middle, right = fig.subplots(1, 3)
    assert iv.plot(reference=1.0, xlabel="Response", ax=left) is left
    assert fe.plot(ax=middle) is middle
    assert fe.plot.residuals(entity=1, ax=right) is right
    FigureCanvasAgg(fig).draw()
    assert left.get_xlabel() == "Response"
    assert [label.get_text() for label in left.get_yticklabels()] == ["intercept", "dose"]
    np.testing.assert_array_equal(left.lines[0].get_xdata(), [1.0, 1.0])
    np.testing.assert_array_equal(left.lines[1].get_xdata(), [0.591780821918, 2.75068493151])
    np.testing.assert_array_equal(middle.lines[1].get_xdata(), [3.2])
    assert right.lines[1].get_label() == "Entity 1"
    np.testing.assert_array_equal(right.lines[1].get_xdata(), [0, 1])
    np.testing.assert_array_equal(right.lines[1].get_ydata(), [2.2, -2.2])
    with pytest.raises(ValueError, match="retained residuals"):
        fe.plot.residuals(entity=99, ax=right)


def test_forecast_series_preserves_model_names_and_signed_errors() -> None:
    spec = json.loads(econ.schema.get("forecast_evaluation_spec.schema.json"))["examples"][0]
    spec["schedule"].append({**spec["schedule"][0], "id": "other", "scenario": "upside"})
    spec["forecasts"] += [{**row, "schedule_id": "other"} for row in spec["forecasts"]]
    fit = econ.evaluate_forecasts(spec)
    assert [series.scenario for series in fit.summaries] == ["base", "upside"]
    fig = Figure()
    ax = fig.subplots()
    assert fit.plot(summary=1, ax=ax) is ax
    FigureCanvasAgg(fig).draw()
    assert "upside" in ax.get_title()
    assert "USD" in ax.get_ylabel()
    assert [line.get_label() for line in ax.lines[1:]] == ["challenger", "management", "seasonal"]
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [3])
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [1.0])
    np.testing.assert_array_equal(ax.lines[2].get_ydata(), [10.0])
    np.testing.assert_array_equal(ax.lines[3].get_ydata(), [-4.0])
    with pytest.raises(ValueError, match="summary index"):
        fit.plot(summary=-1, ax=ax)


def test_signal_horizon_and_date_axes_preserve_native_decimal_coordinates() -> None:
    spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
    fit = econ.evaluate_signals(spec)
    fig = Figure(figsize=(10, 4))
    left, right = fig.subplots(1, 2)
    assert fit.plot(ax=left) is left
    assert fit.horizons[0].plot(term="revision", delay=0, ax=right) is right
    FigureCanvasAgg(fig).draw()
    assert left.lines[1].get_label() == "CI unavailable"
    assert left.lines[1].get_marker() == "x"
    np.testing.assert_array_equal(left.lines[1].get_xdata(), [1, 2])
    np.testing.assert_array_equal(right.lines[1].get_xdata(), [0])
    # The schema example publishes these decimal premia to twelve decimal places.
    np.testing.assert_allclose(left.lines[1].get_ydata(), [0.377272727273, 0.393045454545], rtol=0, atol=5e-13)
    np.testing.assert_allclose(right.lines[1].get_ydata(), [0.377272727273], rtol=0, atol=5e-13)
    with pytest.raises(ValueError, match="No coefficient"):
        fit.plot(term="missing", ax=left)
    with pytest.raises(ValueError, match="No entry delay"):
        fit.horizons[0].plot(delay=3, ax=right)
