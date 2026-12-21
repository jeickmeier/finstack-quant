"""Market plots preserve the native calibration, curve, quote and risk conventions."""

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

from finstack_quant.calibration import CalibrationEnvelope, CalibrationPlan, CalibrationReport, calibrate
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import StubKind
from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.core.types import Rate
from finstack_quant.reporting import plots
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, price_instrument


@pytest.fixture
def ax() -> Axes:
    return Figure().subplots()


def test_curve_pillars_forwards_and_overlays(ax: Axes) -> None:
    curve = DiscountCurve.from_zero_rates(
        "USD",
        "2025-01-15",
        [(0.25, -0.01), (1.0, 0.01), (5.0, 0.04)],
        "continuous",
        "act_365f",
        "log_linear",
        "error",
    )
    assert plots.yield_curve(curve, ax=ax) is ax
    zero, forward = ax.lines
    assert np.asarray(zero.get_xdata()).tolist() == [0.25, 1.0, 5.0]
    assert zero.get_ydata() == pytest.approx([-0.01, 0.01, 0.04])
    assert np.asarray(forward.get_xdata()).tolist() == [0.0, 0.25, 1.0, 5.0]
    assert forward.get_drawstyle() == "steps-post"
    # Log-linear discounts give constant interval rates from successive rate-time products.
    np.testing.assert_allclose(forward.get_ydata(), [-0.01, 0.016666666666666666, 0.0475, 0.0475], rtol=0, atol=1e-14)
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    second = DiscountCurve.flat("CAD", "2025-01-15", 0.03, "act_365f")
    plots.yield_curve(second, forwards=False, ax=ax)
    assert len(ax.lines) == 3
    assert "CAD" in str(ax.lines[-1].get_label())
    factors = plots.discount_factors(curve, ax=Figure().subplots())
    np.testing.assert_allclose(
        factors.lines[0].get_ydata(),
        [1.0, 1.0025031276057952, 0.9900498337491681, 0.8187307530779818],
        rtol=0,
        atol=1e-14,
    )
    assert factors.get_ylim()[1] > 1.0


def test_calibration_signed_native_errors_and_tolerance_ratios(ax: Axes) -> None:
    fixture = Path(__file__).parent / "data" / "calibration_wasm_parity.json"
    result = calibrate(json.loads(fixture.read_text())["envelope"])
    step = result.step_report("USD-OIS")
    # The 3M deposit and 2Y swap reprice at par. Check the live solver before the exact display cases below.
    assert step.success
    plots.calibration_residuals(step, ax=ax)
    np.testing.assert_allclose(
        [p.get_width() for p in ax.patches if isinstance(p, Rectangle)], [0, 0], rtol=0, atol=1e-9
    )
    assert "bp of notional" in ax.get_xlabel()
    assert "off scale" in ax.get_xlabel()
    assert "passed" in ax.get_title()
    plan = plots.calibration_residuals(result.report, max_quotes=1, ax=Figure().subplots())
    # The solver must clear the declared step tolerance.
    assert 0 <= result.report.max_residual_ratio <= 1
    assert [p.get_width() for p in plan.patches if isinstance(p, Rectangle)] == [result.report.max_residual_ratio]
    assert [np.asarray(line.get_xdata())[0] for line in plan.lines] == [0, 1]
    assert "1 of 2" in plan.get_title()


def test_calibration_plot_selects_largest_normalized_error(ax: Axes) -> None:
    # Separate report with a half-tolerance miss and an exact quote.
    report = CalibrationReport.from_json(
        json.dumps({
            "success": True,
            "residual_units": "absolute_residual_over_step_tolerance",
            "residuals": {"deposit": 0.0, "swap": 0.5},
            "iterations": 4,
            "objective_value": 0.25,
            "max_residual": 0.5,
            "convergence_reason": "tolerance satisfied",
            "rmse": 0.3535533905932738,
            "metadata": {},
        })
    )
    plots.calibration_residuals(report, max_quotes=1, ax=ax)
    assert [p.get_width() for p in ax.patches if isinstance(p, Rectangle)] == [0.5]
    assert [tick.get_text() for tick in ax.get_yticklabels()] == ["swap"]
    assert [np.asarray(line.get_xdata())[0] for line in ax.lines] == [0, 1]


@pytest.mark.parametrize(
    ("outcome", "fields", "widths", "lines"),
    [
        (
            "passed",
            {"success": True, "success_tolerance": 0.01, "residual_units": "pv_per_unit_notional"},
            [-2, 1],
            [0, -100, 100],
        ),
        (
            "failed",
            {"success": False, "success_tolerance": 0.00015, "residual_units": "pv_per_unit_notional"},
            [-2, 1],
            [0, -1.5, 1.5],
        ),
        ("failed", {"success": False}, [-0.0002, 0.0001], [0]),
    ],
)
def test_calibration_display_units(
    ax: Axes, outcome: str, fields: dict[str, object], widths: list[float], lines: list[float]
) -> None:
    # Explicit signed PV errors of -2 and +1 bp. Each report is a standalone input to the plot.
    report = CalibrationReport.from_json(
        json.dumps({
            **fields,
            "residuals": {"A": 0.0001, "B": -0.0002},
            "iterations": 4,
            "objective_value": 5e-8,
            "max_residual": 0.0002,
            "rmse": 0.00015811388300841897,
            "metadata": {},
            "convergence_reason": "iteration limit",
        })
    )
    plots.calibration_residuals(report, ax=ax)
    assert outcome in ax.get_title()
    np.testing.assert_allclose(
        [p.get_width() for p in ax.patches if isinstance(p, Rectangle)], widths, rtol=0, atol=1e-14
    )
    np.testing.assert_allclose([line.get_xdata()[0] for line in ax.lines], lines, rtol=0, atol=1e-14)
    if outcome == "passed":
        assert "off scale" in ax.get_xlabel()
    elif len(lines) == 1:
        assert "unspecified" in ax.get_xlabel()
    else:
        assert "off scale" not in ax.get_xlabel()
        assert ax.get_xlim()[0] <= -1.5
        assert ax.get_xlim()[1] >= 1.5


def test_empty_calibration_and_invalid_limit(ax: Axes) -> None:
    report = calibrate(CalibrationEnvelope(CalibrationPlan([], id="smoke"), [])).report
    with pytest.raises(ValueError, match="no quote"):
        plots.calibration_residuals(report, ax=ax)
    with pytest.raises(ValueError, match="max_quotes"):
        plots.calibration_residuals(report, max_quotes=0, ax=ax)
    assert not ax.has_data()


def test_smile_selection_and_heatmap_follow_expiry_rows(ax: Axes) -> None:
    surface = VolSurface(
        "EQ",
        [0.1, 1.0],
        [80.0, 100.0, 110.0],
        [[0.3, 0.2, 0.24], [0.23, 0.21, 0.22]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    assert plots.volatility_smile(surface, expiries=[1.0, 0.1], ax=ax) is ax
    assert np.asarray(ax.lines[0].get_xdata()).tolist() == surface.secondary_values
    assert np.asarray(ax.lines[0].get_ydata()).tolist() == surface.vols[1]
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    shifted = VolSurface(
        "Stress",
        [1.0],
        surface.secondary_values,
        [[0.28, 0.26, 0.27]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    plots.volatility_smile(shifted, ax=ax)
    assert ax.get_legend_handles_labels()[1] == ["EQ · 1y", "EQ · 0.1y", "Stress · 1y"]
    assert ax.get_title() == "Volatility smile"
    grid = plots.volatility_surface(surface, ax=Figure().subplots())
    np.testing.assert_array_equal(grid.images[0].get_array(), surface.vols)
    assert [t.get_text() for t in grid.get_xticklabels()] == ["80", "100", "110"]
    assert [t.get_text() for t in grid.get_yticklabels()] == ["0.1", "1"]
    for bad in ([], [1.0, 1.0], [0.75]):
        with pytest.raises(ValueError, match="quoted expiries"):
            plots.volatility_smile(surface, expiries=bad, ax=ax)


def test_normal_volatility_tenor_matrix_is_in_basis_points(ax: Axes) -> None:
    surface = VolSurface(
        "USD",
        [1.0, 2.0],
        [2.0, 5.0],
        [[0.008, 0.009], [0.009, 0.010]],
        secondary_axis="tenor",
        quote_type="normal",
        interpolation_mode="vol",
    )
    assert plots.volatility_surface(surface, ax=ax) is ax
    np.testing.assert_allclose(np.asarray(ax.images[0].get_array(), dtype=float), [[80, 90], [90, 100]])
    assert "bp" in ax.get_title()
    assert "tenor" in ax.get_xlabel()
    with pytest.raises(ValueError, match="strike grid"):
        plots.volatility_smile(surface, ax=ax)
    flat = VolSurface.flat("FLAT", 0.2, secondary_axis="strike", quote_type="black_lognormal")
    with pytest.raises(ValueError, match="flat"):
        plots.volatility_surface(flat, ax=ax)


def test_signed_dv01_sorting_and_curve_selection(ax: Axes) -> None:
    start = date(2025, 1, 15)
    bond = Bond.fixed(
        "B", Money(1_000_000, Currency("USD")), Rate(0.05), start, date(2030, 1, 15), StubKind.NONE, "USD-OIS"
    )
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", start, 0.04, "act_365f"))
    result = price_instrument(bond, market, start, metrics=["bucketed_dv01"])
    assert plots.key_rate_dv01(result, ax=ax) is ax
    labels = [tick.get_text() for tick in ax.get_xticklabels()]
    assert labels.index("3m") < labels.index("2y") < labels.index("10y")
    assert [p.get_height() for p in ax.patches if isinstance(p, Rectangle)] == [
        result[f"bucketed_dv01::USD-OIS::{label}"] for label in labels
    ]
    assert "USD / bp" in ax.get_ylabel()
    payload = json.loads(result.to_json())
    payload["measures"]["bucketed_dv01::USD-SOFR::5y"] = 23.0
    multi = ValuationResult.from_json(json.dumps(payload))
    grouped = plots.key_rate_dv01(multi, ax=Figure().subplots())
    assert len(grouped.patches) == len(labels) + 1
    assert len(grouped.get_legend_handles_labels()[1]) == 2
    one = plots.key_rate_dv01(multi, curve_id="USD-SOFR", ax=Figure().subplots())
    assert [p.get_height() for p in one.patches if isinstance(p, Rectangle)] == [23.0]
    with pytest.raises(ValueError, match="bucketed_dv01"):
        plots.key_rate_dv01(multi, curve_id="absent", ax=ax)


def test_sabr_smile_draws_the_engine_smile_with_its_quotes() -> None:
    from finstack_quant.models.volatility import SabrParameters, SabrSmile

    smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
    ax = plots.sabr_smile(smile, [90.0, 100.0, 110.0], quotes={95.0: 0.21}, ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), smile.generate_smile([90.0, 100.0, 110.0]))
    np.testing.assert_array_equal(ax.collections[0].get_offsets(), [[95.0, 0.21]])
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
