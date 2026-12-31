"""Derivative and simulation charts retain native coordinates, signs and uncertainty."""

from datetime import date
import json
from pathlib import Path

from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import reporting
from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.models import OptionMarketParams, delta_hedge
from finstack_quant.models.monte_carlo import EuropeanPricer, LsmcPricer, PathDependentPricer, simulate_paths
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
    assert market.plot.profile(spots, ax=ax) is ax
    # Black–Scholes call, independently evaluated using the normal CDF and density.
    # MODELS-ANALYTIC-01 native derivatives. The independent daily ACT/365
    # theta and per-point vega/rho controls were converted offline to annual
    # decay and unit decimal moves, preserving the absolute comparison bound.
    np.testing.assert_allclose(
        ax.lines[0].get_ydata(), [5.091222078817552, 10.45058357218555, 21.790512528031144], rtol=0, atol=1e-12
    )
    controls = {
        "delta": [0.42983173188954316, 0.636830651175619, 0.8528671466462736],
        "gamma": [0.021819747579660095, 0.018762017345846895, 0.01000736802297332],
        "vega": [35.34799107904935, 37.52403469169379, 26.46948842076444],
        "theta": [-5.214480797467002, -6.414027546438198, -6.461409308890959],
        "rho_r": [33.59363379124133, 53.23248154537634, 76.28920933629033],
        "rho_q": [-38.68485587005888, -63.6830651175619, -98.07972186432147],
    }
    for metric, values in controls.items():
        axis = market.plot.profile(spots, metric=metric, ax=Figure().subplots())
        np.testing.assert_array_equal(axis.lines[0].get_xdata(), spots)
        np.testing.assert_allclose(axis.lines[0].get_ydata(), values, rtol=0, atol=1e-13)

    with pytest.raises(ValueError, match="unavailable"):
        OptionMarketParams(**{**_CALL, "volatility": 0.0}).plot.profile(spots, metric="gamma", ax=ax)
    with pytest.raises(ValueError, match="increasing"):
        market.plot.profile([100.0, 98.0], ax=ax)
    with pytest.raises(ValueError, match="metric"):
        market.plot.profile(spots, metric="missing", ax=ax)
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


def _sparse_report() -> ValuationResult:
    # A separate valuation report for testing missing coordinates, surface selection and dates.
    return ValuationResult.from_json((Path(__file__).parent / "data/sparse_vega.json").read_text())


def test_price_profile_orders_marks_and_rejects_different_dates() -> None:
    marks = {spot: _equity_mark(spot) for spot in (115.0, 95.0, 100.0)}
    ax = Figure().subplots()
    assert reporting.PriceProfile(marks).plot(xlabel="Spot (USD)", ax=ax) is ax
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), sorted(marks))
    # One-year 120 put at 20% volatility, continuously compounded r=5%, q=2%.
    np.testing.assert_allclose(
        ax.lines[0].get_ydata(), [22.682988709922355, 18.83943973765841, 9.76584952776291], rtol=0, atol=1e-12
    )
    with pytest.raises(ValueError, match="valuation date"):
        reporting.PriceProfile({**marks, 80: _sparse_report()}).plot(xlabel="Spot", ax=ax)


def test_sweep_prices_once_in_input_order_and_reuses_the_marks() -> None:
    calls = []

    def reprice(spot: float) -> ValuationResult:
        calls.append(spot)
        return _equity_mark(spot)

    profile = reporting.PriceProfile.sweep([115.0, 95.0, 100.0], reprice)
    assert profile.to_arrow().to_dict()["level"] == [115.0, 95.0, 100.0]
    assert profile.to_pandas()["pv"].tolist() == [mark.price for mark in profile.results.values()]
    assert profile.to_polars()["level"].to_list() == [115.0, 95.0, 100.0]
    profile.plot(xlabel="Spot", ax=Figure().subplots())
    assert calls == [115.0, 95.0, 100.0]
    with pytest.raises(ValueError, match="distinct"):
        reporting.PriceProfile.sweep([115.0, 115.0], reprice)
    with pytest.raises(ValueError, match="finite"):
        reporting.PriceProfile.sweep([115.0, np.nan], reprice)
    assert calls == [115.0, 95.0, 100.0]


def test_grid_snapshots_the_supplied_coordinates() -> None:
    points = [(115.0, 1.0), (95.0, 0.0)]
    grid = reporting.MetricGrid.sweep(points, lambda pair: _equity_mark(pair[0], flat=bool(pair[1])))
    points.clear()
    assert list(grid.results) == [(115.0, 1.0), (95.0, 0.0)]
    frame = grid.to_pyarrow().to_pydict()
    assert frame["x"] == [115.0, 95.0]
    assert frame["y"] == [1.0, 0.0]
    marks = dict(grid.results)
    copied = reporting.MetricGrid(marks)
    marks.clear()
    assert copied.results == grid.results


def test_price_profile_draws_references_on_a_log_axis() -> None:
    marks = {spot: _equity_mark(spot) for spot in (95.0, 100.0, 115.0)}
    ax = reporting.PriceProfile(marks).plot(
        xlabel="Spot", references={"Formula": 20.0}, logx=True, ax=Figure().subplots()
    )
    assert ax.get_xscale() == "log"
    assert list(ax.lines[1].get_ydata()) == [20.0, 20.0]
    assert ax.get_legend_handles_labels()[1][1] == "Formula"
    assert [ax.xaxis.get_major_formatter()(x) for x in (95.0, 100.0, 115.0)] == ["95", "100", "115"]


def test_estimate_profile_draws_engine_intervals_by_level() -> None:
    marks = {
        spot: EuropeanPricer(64, 7, False, False).price_gbm({**_CALL, "spot": spot}, _GRID, currency="USD").estimate
        for spot in (110.0, 90.0)
    }
    ax = reporting.EstimateProfile(marks).plot(
        xlabel="Spot", label="Call", references={"Exact": 10.0}, ax=Figure().subplots()
    )
    assert ax.get_ylabel() == "Price (USD)"
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [90.0, 110.0])
    np.testing.assert_array_equal(ax.lines[1].get_ydata(), [marks[90.0].mean.amount, marks[110.0].mean.amount])
    np.testing.assert_array_equal(
        ax.collections[0].get_segments()[0], [[90.0, marks[90.0].ci_lower.amount], [90.0, marks[90.0].ci_upper.amount]]
    )
    assert ax.get_legend_handles_labels()[1] == ["Exact", "Call · 95% pointwise CI"]
    with pytest.raises(ValueError, match="finite"):
        reporting.EstimateProfile({}).plot(xlabel="Spot", ax=Figure().subplots())


def test_vega_heatmap_matches_nonlexicographic_strikes_and_marks_holes() -> None:
    mark = _equity_mark(100)
    ax = mark.plot.vega_heatmap(ax=Figure().subplots())
    assert [t.get_text() for t in ax.get_xticklabels()] == ["50", "100", "150"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["0.5y", "1y", "2y"]
    # Independent BSM reprices for ±1 point at each pillar. The option sits on
    # the 1y expiry with strike weights 60% and 40% at 100 and 150 respectively.
    grid = [[0, 0, 0], [0, 0.18846546926987173, 0.12565858038777122], [0, 0, 0]]
    np.testing.assert_allclose(ax.images[0].get_array(), grid, rtol=0, atol=1e-12)
    sparse = _sparse_report()
    with pytest.raises(ValueError, match="surface"):
        sparse.plot.vega_heatmap(ax=ax)
    signed = sparse.plot.vega_heatmap(surface_id="SECOND", ax=Figure().subplots()).images[0]
    assert signed.get_clim() == (-4.5, 4.5)
    assert signed.get_array()[0, 0] == -4.5
    source = sparse.plot.vega_heatmap(surface_id="VOL", ax=Figure().subplots()).images[0]
    assert source.get_array().mask[1, 0]


def test_vega_heatmap_does_not_locate_flat_vol_vega_at_a_fictitious_strike() -> None:
    result = _equity_mark(100, flat=True)
    ((coords, amount),) = result.metric_series("bucketed_vega")
    assert coords == ["VOL", "1y", "1"]
    ax = Figure().subplots()
    ax.set_title("Custom title")
    result.plot.vega_heatmap(ax=ax)
    assert ax.get_title() == "Custom title"
    # A single strike gets the full 19%/21% central difference.
    assert amount == pytest.approx(0.31398952703678873, abs=1e-12)
    assert ax.images[0].get_array()[0, 0] == amount
    assert "Single bucket" in ax.get_xlabel()
    assert not any(t.get_text() for t in [*ax.get_xticklabels(), *ax.get_yticklabels()])
    residual = result.get_metric("bucketed_vega_residual")
    # Analytic parallel vega less the single central-difference bucket.
    assert residual == pytest.approx(0.0001867800506649142, abs=1e-12)
    assert any(f"Instrument residual {residual:+.5g} USD per vol point" in t.get_text() for t in ax.texts)


def test_vega_heatmap_reports_unallocated_scalar_override_without_inventing_a_grid() -> None:
    result = _equity_mark(100, override=True)
    ax = result.plot.vega_heatmap(ax=Figure().subplots())
    # A scalar quote has no nodes. The full analytic BSM vega is unallocated.
    assert result.get_metric("bucketed_vega_residual") == pytest.approx(0.31417630708745364, abs=1e-12)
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
    curve = reporting.FxForwardCurve(strip[::-1], market, day)
    table = curve.to_pyarrow().to_pydict()
    assert table["maturity"] == [strip[1].maturity, strip[0].maturity]
    assert table["forward_rate"] == list(curve.rates)
    ax = curve.plot(ax=Figure().subplots())
    assert ax.get_ylabel() == "USD per EUR"
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [f.maturity for f in strip])
    # Covered interest parity with a 2% continuous USD-EUR spread, 31 and 304 days.
    np.testing.assert_allclose(ax.lines[0].get_ydata(), [1.101870080988996, 1.118476748978712], rtol=0, atol=1e-14)
    with pytest.raises(ValueError, match="maturities"):
        reporting.FxForwardCurve(strip * 2, market, day).plot(ax=ax)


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
        "scheme": "qe_m",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0],
        "time_grid": _GRID,
        "num_paths": 18,
        "seed": "21",
    })
    ax = paths.plot(factor="variance", count=3, ax=Figure().subplots())
    assert len(ax.lines) == 3
    grey = paths.plot(factor="variance", count=3, color="0.45", alpha=0.35, ax=Figure().subplots())
    assert {(line.get_color(), line.get_alpha()) for line in grey.lines} == {("0.45", 0.35)}
    # NumPy worksheet using Random123 Philox4x32-10 and Box-Muller draws.
    # Andersen QE uses the quadratic branch at all three dates. Allow for
    # binary64 differences in exp, sqrt and the normal transform.
    variance = [
        [0.04, 0.0444936223449795, 0.045017030470504996, 0.0932580472049685],
        [0.04, 0.03735230978852083, 0.08134033828386178, 0.023674020412590265],
        [0.04, 0.04043557597107958, 0.02593855574164813, 0.051615555162285914],
    ]
    for line, expected in zip(ax.lines, variance, strict=True):
        np.testing.assert_array_equal(line.get_xdata(), [0.0, 0.125, 0.5, 1.0])
        np.testing.assert_allclose(line.get_ydata(), expected, atol=1e-14, rtol=0)
    hist = paths.plot.terminal_distribution(factor="variance", bins=4, ax=Figure().subplots())
    # Four equal-width bins over all 18 paths, from 0.01154522 to 0.13756599.
    np.testing.assert_array_equal([bar.get_height() for bar in hist.patches], [11, 3, 2, 2])
    with pytest.raises(ValueError, match="positive"):
        paths.plot(count=0, ax=ax)
    with pytest.raises(KeyError):
        paths.plot.terminal_distribution(factor="unknown", ax=hist)


def test_terminal_distribution_labels_sampled_capture() -> None:
    sample = {"mode": "sample", "count": 4, "seed": "17"}
    run = EuropeanPricer(32, 17, False, False).price_gbm(_CALL, _GRID, capture=sample, currency="USD")
    ax = run.capture.paths.plot.terminal_distribution(bins=3, ax=Figure().subplots())
    assert "4 retained" in ax.get_title()
    # Rank the unsigned capture scores at seed 17. Independent Philox
    # log-GBM increments on the three unequal steps give these terminal spots.
    assert run.capture.paths.outcomes_table().to_dict()["path_id"] == [3, 11, 16, 17]
    np.testing.assert_allclose(
        run.capture.paths.terminal_values(),
        [78.49876889450167, 102.20256950638537, 122.81097151437133, 100.00508497268987],
        rtol=0,
        atol=1e-11,
    )
    np.testing.assert_array_equal([bar.get_height() for bar in ax.patches], [1, 2, 1])


def test_convergence_preserves_physical_path_counts_and_missing_intervals() -> None:
    schedule = {
        "time_grid": _GRID,
        "averaging": "arithmetic",
        "history": [],
        "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 4)],
    }
    pair = (
        PathDependentPricer(16, seed=7, antithetic=True, use_parallel=False)
        .price_asian(_CALL, schedule, currency="USD")
        .estimate
    )
    sobol = (
        PathDependentPricer(
            sobol={"replicates": 3, "points_per_replicate": 4, "construction": "chronological", "seed": "9"}
        )
        .price_asian(_CALL, schedule, currency="USD")
        .estimate
    )
    curve = reporting.McConvergence([pair, sobol])
    assert curve.to_arrow().to_dict()["paths"] == [32, 12]
    ax = curve.plot(ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [32])
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [12])
    assert ax.lines[1].get_marker() == "x"
    np.testing.assert_array_equal(
        ax.collections[0].get_segments()[0], [[32, pair.ci_lower.amount], [32, pair.ci_upper.amount]]
    )
    euro = EuropeanPricer(8, 7, False, False).price_gbm(_CALL, _GRID, currency="EUR").estimate
    with pytest.raises(ValueError, match="currency"):
        reporting.McConvergence([pair, euro]).plot(ax=ax)
    seeds = reporting.McConvergence([pair, pair]).plot(intervals=False, logx=True, ax=Figure().subplots())
    np.testing.assert_array_equal(seeds.lines[0].get_xdata(), [32, 32])
    np.testing.assert_array_equal(seeds.lines[0].get_ydata(), [pair.mean.amount, pair.mean.amount])
    assert not seeds.collections
    assert seeds.get_xscale() == "log"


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
    ax = result.plot(ax=Figure().subplots())
    rows = result.exercise_boundary
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [p.time for p in rows])
    np.testing.assert_allclose(ax.lines[0].get_ydata(), np.asarray([p.critical_spot for p in rows], dtype=float))
    assert np.isnan(ax.lines[0].get_ydata()).any()
    np.testing.assert_array_equal(ax.lines[1].get_xdata(), [p.time for p in rows if p.critical_spot is None])


def test_hedge_pnl_draws_each_close_after_the_opening_trade() -> None:
    ledger = delta_hedge(_CALL, -1.0, "2025-01-15", [("2025-01-16", 101.0), ("2025-01-17", 99.0)])
    ax = Figure().subplots()
    assert ledger.plot(ax=ax) is ax
    closes = ledger.rows[1:]
    bars = [bar.get_height() for bar in ax.patches]
    assert bars == [row.pnl for row in closes] + [row.gamma_theta_pnl for row in closes]
    assert ax.lines[0].get_ydata().tolist() == [row.cumulative_pnl for row in closes]
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["Thu 16 Jan", "Fri 17 Jan"]
