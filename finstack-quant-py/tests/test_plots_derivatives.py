"""Derivative and simulation charts retain native coordinates, signs and uncertainty."""

from datetime import date
import json
from pathlib import Path

from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.models import OptionMarketParams, bs_greeks_many, bs_price_many
from finstack_quant.models.monte_carlo import EuropeanPricer, LsmcPricer, PathDependentPricer, simulate_paths
from finstack_quant.reporting import plots
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import FxForward, price_instrument

_CALL = {
    "spot": 100,
    "strike": 100,
    "rate": 0.05,
    "dividend_yield": 0,
    "volatility": 0.2,
    "time_to_expiry": 1,
    "option_type": "call",
}
_GRID = {"type": "times", "times": [0.0, 0.125, 0.5, 1.0]}


def test_option_profile_uses_native_batched_prices_and_greeks() -> None:
    market = OptionMarketParams(**_CALL)
    spots = np.array([90.0, 100.0, 115.0])
    ax = Figure().subplots()
    assert plots.option_profile(market, spots, ax=ax) is ax
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), bs_price_many(market, spots))
    greeks = bs_greeks_many(market, spots)
    for metric in ("delta", "gamma", "vega", "theta", "rho_r", "rho_q"):
        axis = plots.option_profile(_CALL, spots, metric=metric, ax=Figure().subplots())
        np.testing.assert_array_equal(axis.lines[0].get_xdata(), spots)
        np.testing.assert_array_equal(axis.lines[0].get_ydata(), [getattr(g, metric) for g in greeks])

    with pytest.raises(ValueError, match="unavailable"):
        plots.option_profile({**_CALL, "volatility": 0.0}, spots, metric="gamma", ax=ax)
    with pytest.raises(ValueError, match="increasing"):
        plots.option_profile(market, [100.0, 98.0], ax=ax)
    with pytest.raises(ValueError, match="metric"):
        plots.option_profile(_CALL, spots, metric="missing", ax=ax)
    assert len(ax.lines) == 1


def _equity_mark(spot: float, *, flat: bool = False, override: bool = False) -> ValuationResult:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_equity.json"
    fixture = json.loads(path.read_text())
    spec = fixture["instrument"]["instrument"]["spec"]
    spec.update(exercise_style="european", strike=120.0)
    if flat:
        level = VolSurface.flat(spec["vol_surface_id"], 0.2, secondary_axis="strike", quote_type="black_lognormal")
        clock = fixture["market"]["surfaces"][0]["expiry_clock"]
        fixture["market"]["surfaces"] = [{**json.loads(level.to_json()), "expiry_clock": clock}]
    if override:
        spec["instrument_pricing_overrides"] = {"market_quotes": {"implied_volatility": 0.2}}
    market = MarketContext.from_json(json.dumps(fixture["market"]))
    market.insert_price(spec["spot_id"], spot, currency="USD")
    return price_instrument(fixture["instrument"], market, fixture["as_of"], "black76", ["bucketed_vega"])


def test_price_profile_orders_marks_and_rejects_different_dates() -> None:
    marks = {spot: _equity_mark(spot) for spot in (115.0, 95.0, 100.0)}
    ax = Figure().subplots()
    assert plots.price_profile(marks, xlabel="Spot (USD)", ax=ax) is ax
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), sorted(marks))
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [marks[s].price for s in sorted(marks)])
    payload = json.loads(marks[100].to_json())
    payload["as_of"] = "2024-01-02"
    with pytest.raises(ValueError, match="valuation date"):
        plots.price_profile({**marks, 80: ValuationResult.from_json(json.dumps(payload))}, xlabel="Spot", ax=ax)


def test_vega_heatmap_matches_nonlexicographic_strikes_and_marks_holes() -> None:
    mark = _equity_mark(100)
    ax = plots.vega_heatmap(mark, ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_xticklabels()] == ["50", "100", "150"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["0.5y", "1y", "2y"]
    expected = {(e, k): value for (_, e, k), value in mark.metric_series("bucketed_vega")}
    grid = [[expected[e, k] for k in ("50", "100", "150")] for e in ("0.5y", "1y", "2y")]
    np.testing.assert_array_equal(ax.images[0].get_array(), grid)
    payload = json.loads(mark.to_json())
    measures = payload["measures"]
    del measures["bucketed_vega::VOL::1y::50"]
    measures["bucketed_vega::SECOND::1y::100"] = -4.5
    sparse = ValuationResult.from_json(json.dumps(payload))
    with pytest.raises(ValueError, match="surface"):
        plots.vega_heatmap(sparse, ax=ax)
    signed = plots.vega_heatmap(sparse, surface_id="SECOND", ax=Figure().subplots()).images[0]
    assert signed.get_clim() == (-4.5, 4.5)
    assert signed.get_array()[0, 0] == -4.5
    source = plots.vega_heatmap(sparse, surface_id="VOL", ax=Figure().subplots()).images[0]
    assert source.get_array().mask[1, 0]


def test_vega_heatmap_does_not_locate_flat_vol_vega_at_a_fictitious_strike() -> None:
    result = _equity_mark(100, flat=True)
    ((coords, amount),) = result.metric_series("bucketed_vega")
    assert coords == ["VOL", "1y", "1"]
    ax = Figure().subplots()
    ax.set_title("Custom title")
    plots.vega_heatmap(result, ax=ax)
    assert ax.get_title() == "Custom title"
    assert ax.images[0].get_array()[0, 0] == amount
    assert "Single bucket" in ax.get_xlabel()
    assert not any(t.get_text() for t in [*ax.get_xticklabels(), *ax.get_yticklabels()])
    residual = result.get_metric("bucketed_vega_residual")
    assert residual
    assert any(f"Instrument residual {residual:+.5g} USD per vol point" in t.get_text() for t in ax.texts)


def test_vega_heatmap_reports_unallocated_scalar_override_without_inventing_a_grid() -> None:
    result = _equity_mark(100, override=True)
    ax = plots.vega_heatmap(result, ax=Figure().subplots())
    assert not ax.images
    assert "No surface nodes" in ax.texts[0].get_text()
    assert f"{result.get_metric('bucketed_vega_residual'):+.5g} USD per vol point" in ax.texts[0].get_text()


def test_fx_forward_curve_uses_outrights_in_quote_per_base_order() -> None:
    day = date(2025, 1, 15)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
    market.insert(DiscountCurve.flat("EUR-OIS", day, 0.02, "act_365f"))
    strip = [
        FxForward.example().to_builder().maturity(d).quoted_spot(1.10).build() for d in ("2025-02-15", "2025-11-15")
    ]
    ax = plots.fx_forward_curve(strip[::-1], market, day, ax=Figure().subplots())
    assert ax.get_ylabel() == "USD per EUR"
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [f.maturity for f in strip])
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [f.market_forward_rate(market, day) for f in strip])
    with pytest.raises(ValueError, match="maturities"):
        plots.fx_forward_curve(strip * 2, market, day, ax=ax)


def test_paths_select_factor_and_keep_irregular_times() -> None:
    paths = simulate_paths({
        "process": {
            "type": "heston",
            "r": 0.03,
            "q": 0.0,
            "kappa": 1.5,
            "theta": 0.04,
            "vol_of_vol": 0.2,
            "rho": -0.6,
            "v0": 0.04,
        },
        "initial_state": [100.0],
        "time_grid": _GRID,
        "num_paths": 18,
        "seed": "21",
    })
    ax = plots.simulated_paths(paths, factor="variance", count=3, ax=Figure().subplots())
    assert len(ax.lines) == 3
    for i, line in enumerate(ax.lines):
        np.testing.assert_array_equal(line.get_xdata(), paths.times)
        np.testing.assert_array_equal(line.get_ydata(), paths.to_numpy()[i, :, 1])
    hist = plots.terminal_distribution(paths, factor="variance", bins=4, ax=Figure().subplots())
    counts, _ = np.histogram(paths.terminal_values("variance"), bins=4)
    np.testing.assert_array_equal([bar.get_height() for bar in hist.patches], counts)
    with pytest.raises(ValueError, match="positive"):
        plots.simulated_paths(paths, count=0, ax=ax)
    with pytest.raises(KeyError):
        plots.terminal_distribution(paths, factor="unknown", ax=hist)


def test_terminal_distribution_labels_sampled_capture() -> None:
    sample = {"mode": "sample", "count": 4, "seed": "17"}
    run = EuropeanPricer(32, 17).price_gbm(_CALL, _GRID, capture=sample)
    ax = plots.terminal_distribution(run.capture.paths, bins=3, ax=Figure().subplots())
    assert "4 retained" in ax.get_title()
    assert sum(bar.get_height() for bar in ax.patches) == 4


def test_convergence_preserves_physical_path_counts_and_missing_intervals() -> None:
    schedule = {
        "time_grid": _GRID,
        "averaging": "arithmetic",
        "history": [],
        "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 4)],
    }
    pair = PathDependentPricer(16, seed=7, antithetic=True).price_asian(_CALL, schedule).estimate
    sobol = (
        PathDependentPricer(
            sobol={"replicates": 3, "points_per_replicate": 4, "construction": "chronological", "seed": "9"}
        )
        .price_asian(_CALL, schedule)
        .estimate
    )
    ax = plots.mc_convergence([pair, sobol], ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [32])
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [12])
    assert ax.lines[1].get_marker() == "x"
    np.testing.assert_array_equal(
        ax.collections[0].get_segments()[0], [[32, pair.ci_lower.amount], [32, pair.ci_upper.amount]]
    )
    euro = EuropeanPricer(8, 7).price_gbm(_CALL, _GRID, currency="EUR").estimate
    with pytest.raises(ValueError, match="currency"):
        plots.mc_convergence([pair, euro], ax=ax)
    with pytest.raises(ValueError, match="one estimate"):
        plots.mc_convergence([pair, pair], ax=ax)


def test_exercise_boundary_marks_missing_crossings_without_filling_zero() -> None:
    result = LsmcPricer({
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 8},
        "exercise_at_start": True,
        "training_paths": 128,
        "num_paths": 128,
        "seed": "0",
        "antithetic": True,
        "use_parallel": False,
        "basis_degree": 2,
        "rank_tolerance": 1e-10,
        "max_iterations": 100,
        "currency": "USD",
    }).price_american({**_CALL, "option_type": "put"})
    ax = plots.exercise_boundary(result, ax=Figure().subplots())
    rows = result.exercise_boundary
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [p.time for p in rows])
    np.testing.assert_allclose(ax.lines[0].get_ydata(), np.asarray([p.critical_spot for p in rows], dtype=float))
    assert np.isnan(ax.lines[0].get_ydata()).any()
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [p.time for p in rows if p.critical_spot is None])
