"""Native market curves, cohort support and signal alignment in the plot API."""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path

from matplotlib.axes import Axes
from matplotlib.figure import Figure
from matplotlib.patches import Rectangle
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.market_data import ForwardCurve, InflationCurve, PriceCurve
from finstack_quant.curve_fit import fit
from finstack_quant.features import transform_panel
from finstack_quant.reporting import plots
from tests.test_curve_fit_fit import by_rating


@pytest.fixture
def ax() -> Axes:
    return Figure().subplots()


def test_projection_derivative_samples_both_sides_of_jump(ax: Axes) -> None:
    curve = ForwardCurve(
        "F",
        "2025-01-01",
        [(0.0, 1.0), (0.5, 0.985), (2.0, 0.92), (5.0, 0.8)],
        day_count="act_360",
        interp="log_linear",
        extrapolation="error",
    )
    assert plots.forward_curve(curve, ax=ax) is ax
    times = np.asarray(ax.lines[0].get_xdata(), dtype=float)
    assert times[0] == 0
    assert times[-1] == 5
    assert np.nextafter(0.5, -np.inf) in times
    assert np.nextafter(0.5, np.inf) in times
    assert np.asarray(ax.lines[0].get_ydata()).tolist() == [curve.instantaneous_forward(float(t)) for t in times]
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)


def test_forward_curve_draws_extrapolation_to_the_requested_maturity(ax: Axes) -> None:
    curve = ForwardCurve(
        "F",
        "2025-01-01",
        [(0.0, 1.0), (0.5, 0.985), (2.0, 0.92)],
        day_count="act_360",
        interp="log_linear",
        extrapolation="extend",
    )
    plots.forward_curve(curve, until=4.0, ax=ax)
    times = np.asarray(ax.lines[0].get_xdata(), dtype=float)
    assert times[0] == 0
    assert times[-1] == 4
    assert np.asarray(ax.lines[0].get_ydata()).tolist() == [curve.instantaneous_forward(float(t)) for t in times]
    with pytest.raises(ValueError, match="until must be after the first knot"):
        plots.forward_curve(curve, until=0.0, ax=ax)


def test_cpi_growth_and_index_points_use_different_units(ax: Axes) -> None:
    cpi = InflationCurve(
        "CPI",
        "2025-01-01",
        [(0.0, 300.0), (1.0, 306.0), (3.0, 330.0)],
        day_count="act_365f",
        interp="log_linear",
        extrapolation="extend",
    )
    plots.inflation_curve(cpi, ax=ax)
    assert np.asarray(ax.lines[0].get_ydata()).tolist() == [cpi.inflation_rate(0.0, t) for t in (1.0, 3.0)]
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    strip = PriceCurve(
        "VIX",
        "2025-01-01",
        [(0.0, 18.0), (1.0, 20.0)],
        kind="vol_index",
        day_count="act_365f",
        interp="linear",
        extrapolation="flat",
    )
    grid = plots.price_curve(strip, ax=Figure().subplots())
    assert np.asarray(grid.lines[0].get_ydata()).tolist() == strip.prices
    assert "points" in grid.get_ylabel()
    assert not isinstance(grid.yaxis.get_major_formatter(), PercentFormatter)


def test_global_calibration_jacobian_is_native_and_signed(ax: Axes) -> None:
    fixture = Path(__file__).parent / "data" / "calibration_wasm_parity.json"
    envelope = json.loads(fixture.read_text())["envelope"]
    envelope["plan"]["settings"] = {"compute_diagnostics": True}
    step = envelope["plan"]["steps"][0]
    step["interpolation"] = "log_linear"
    with pytest.raises(ValueError, match="global fit"):
        plots.calibration_jacobian(calibrate(envelope).step_report("USD-OIS"), ax=ax)
    step["interpolation"] = "monotone_convex"
    report = calibrate(envelope).step_report("USD-OIS")
    diagnostics = report.diagnostics
    assert diagnostics is not None
    assert diagnostics.jacobian is not None
    assert plots.calibration_jacobian(report, ax=ax) is ax
    np.testing.assert_array_equal(ax.images[0].get_array(), diagnostics.jacobian)
    assert [t.get_text() for t in ax.get_yticklabels()] == [v.quote_label for v in diagnostics.per_quote]
    assert "κ₂(√W J)" in ax.get_title()


def test_published_curves_respect_observed_range_and_surface_missing_cohorts(ax: Axes) -> None:
    spec, frame = by_rating()
    model = fit(spec, frame)
    curve = model.publish("2025-01-15")
    plots.fitted_curves(curve, xlabel="Duration (years)", ylabel="Spread (bp)", ax=ax)
    assert len(ax.lines) == 1
    line = ax.lines[0]
    assert line.get_label() == "A"
    times = np.asarray(line.get_xdata(), dtype=float)
    assert times[0] == frame.x.min()
    assert times[-1] == frame.x.max()
    assert np.asarray(line.get_ydata()).tolist() == [
        curve.value({"cohort": "A", "x": float(t), "levels": {}}) for t in times
    ]
    diagnostics = model.get_diagnostics()
    chart = plots.cohort_support(diagnostics, ax=Figure().subplots())
    assert [t.get_text() for t in chart.get_yticklabels()] == ["A · converged", "BBB · no data"]
    assert [p.get_width() for p in chart.patches if isinstance(p, Rectangle)] == [
        len(frame),
        0,
        diagnostics.cohorts[0]["effective_sample_size"],
        0,
    ]


def test_panel_dates_missing_and_original_row_order(ax: Axes) -> None:
    dates = [date(2025, 1, d) for d in [7, 7, 1, 1, 4, 4]]
    entities = ["A", "B"] * 3
    panel = transform_panel({
        "values": [1.0, 4.0, 3.0, 1.0, None, 3.0],
        "time_key": dates,
        "operations": [{"name": "rank", "family": "cross_sectional", "op": "rank"}],
    })
    plots.signal_history(panel, "rank", entity=entities, time=dates, ax=ax)
    assert np.asarray(ax.lines[0].get_xdata()).tolist() == sorted(set(dates))
    values = np.asarray(ax.lines[0].get_ydata())
    np.testing.assert_array_equal(values, [1.0, np.nan, 0.0])
    grid = plots.signal_heatmap(panel, "rank", entity=entities, time=dates, ax=Figure().subplots())
    data = grid.images[0].get_array()
    assert np.ma.getmaskarray(np.ma.asarray(data)).tolist() == [[False, True, False], [False, False, False]]
    np.testing.assert_array_equal(np.asarray(data)[0], values)


def test_signal_rejects_ambiguous_keys_and_unavailable_columns(ax: Axes) -> None:
    panel = transform_panel({
        "values": [1.0, 3.0],
        "time_key": ["t", "t"],
        "operations": [{"name": "r", "family": "cross_sectional", "op": "rank"}],
    })
    with pytest.raises(ValueError, match="unique"):
        plots.signal_heatmap(panel, "r", entity=["A", "A"], time=["t", "t"], ax=ax)
    with pytest.raises(ValueError, match="per input row"):
        plots.signal_history(panel, "r", entity=["A"], time=["t", "t"], ax=ax)
    with pytest.raises(KeyError):
        plots.signal_history(panel, "absent", entity=["A", "B"], time=["t", "t"], ax=ax)
    assert not ax.has_data()


def test_forward_curve_overlays_take_caller_labels() -> None:
    ax = Figure().subplots()
    plots.forward_curve(ForwardCurve.flat("USD-SOFR", "2025-01-01", 0.04, "act_360"), label="Base", ax=ax)
    plots.forward_curve(ForwardCurve.flat("USD-SOFR", "2025-01-01", 0.0415, "act_360"), label="+15 bp", ax=ax)
    assert ax.get_legend_handles_labels()[1] == ["Base", "+15 bp"]


def test_yield_forecast_and_components_draw_engine_curves_on_a_log_tenor_axis() -> None:
    from finstack_quant.models.rates import dtsm

    panel = dtsm.YieldPanel(
        [1.0, 2.0, 5.0, 10.0],
        [
            [0.022, 0.025, 0.032, 0.033],
            [0.020, 0.027, 0.030, 0.037],
            [0.023, 0.026, 0.033, 0.035],
            [0.020, 0.025, 0.030, 0.035],
            [0.021, 0.024, 0.031, 0.034],
            [0.019, 0.026, 0.029, 0.036],
        ],
    )
    forecast = dtsm.DieboldLi().fit(panel).forecast(3)
    ax = plots.yield_forecast(forecast, panel=panel, ax=Figure().subplots())
    assert ax.get_xscale() == "log"
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), forecast.yields)
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [0.019, 0.026, 0.029, 0.036])
    pca = dtsm.YieldPca.fit(panel)
    moves = plots.yield_components(pca, count=2, ax=Figure().subplots())
    np.testing.assert_array_equal(moves.lines[1].get_ydata(), pca.scenario([2.0]))
    np.testing.assert_array_equal(moves.lines[2].get_ydata(), pca.scenario([0.0, 2.0]))
    assert moves.yaxis.get_major_formatter()(0.0025) == "25.0"
    with pytest.raises(ValueError, match="components"):
        plots.yield_components(pca, count=0, ax=Figure().subplots())
