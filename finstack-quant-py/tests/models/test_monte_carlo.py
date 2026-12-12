"""Tests for Monte Carlo pricing through the pricer and engine surfaces."""

from collections.abc import Callable
import json
import math
import pickle

import pytest

from finstack_quant.models import HestonParams
from finstack_quant.models.monte_carlo import (
    Estimate,
    EuropeanPricer,
    LrmGreeks,
    PathDependentPricer,
    PathSummary,
    finite_diff_delta,
    finite_diff_gamma,
    simulate_paths,
)

GreekFunction = Callable[..., Estimate]


_ONE_STEP = {"type": "uniform", "expiry": 1.0, "num_steps": 1}
_MONTHLY = {
    "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
    "averaging": "arithmetic",
    "fixings": [{"step": step, "multiplier": 1.0} for step in range(1, 13)],
    "history": [],
}


class TestEuropeanPricer:
    """EuropeanPricer produces reasonable option prices under GBM."""

    @pytest.fixture
    def pricer(self) -> EuropeanPricer:
        """Deterministic pricer with enough paths for rough convergence."""
        return EuropeanPricer(num_paths=50_000, seed=42)

    def test_call_price_positive(self, pricer: EuropeanPricer) -> None:
        """ATM call price should be positive."""
        result = pricer.price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        assert result.mean.amount > 0.0

    def test_put_price_positive(self, pricer: EuropeanPricer) -> None:
        """ATM put price should be positive."""
        result = pricer.price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "put",
            },
            _ONE_STEP,
        )
        assert result.mean.amount > 0.0

    def test_call_itm_more_expensive(self, pricer: EuropeanPricer) -> None:
        """A lower strike (deeper ITM) call should be more expensive."""
        atm = pricer.price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        itm = pricer.price_gbm(
            {
                "spot": 100.0,
                "strike": 80.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        assert itm.mean.amount > atm.mean.amount

    def test_put_call_parity_approx(self, pricer: EuropeanPricer) -> None:
        """Put-call parity: C - P ≈ e^(-rT) * (S*e^((r-q)T) - K)."""
        spot, strike, r, q, vol, expiry = 100.0, 100.0, 0.05, 0.0, 0.20, 1.0
        call = pricer.price_gbm(
            {
                "spot": spot,
                "strike": strike,
                "rate": r,
                "dividend_yield": q,
                "volatility": vol,
                "time_to_expiry": expiry,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        put = pricer.price_gbm(
            {
                "spot": spot,
                "strike": strike,
                "rate": r,
                "dividend_yield": q,
                "volatility": vol,
                "time_to_expiry": expiry,
                "option_type": "put",
            },
            _ONE_STEP,
        )
        lhs = call.mean.amount - put.mean.amount
        forward = spot * math.exp((r - q) * expiry)
        rhs = math.exp(-r * expiry) * (forward - strike)
        assert lhs == pytest.approx(rhs, abs=2.0)

    def test_result_attributes(self, pricer: EuropeanPricer) -> None:
        """MoneyEstimate exposes stderr, ci_lower, ci_upper, num_paths."""
        result = pricer.price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        assert result.stderr > 0.0
        assert result.ci_lower.amount < result.mean.amount
        assert result.ci_upper.amount > result.mean.amount
        assert result.num_paths == 50_000

    def test_seed_reproducibility(self) -> None:
        """Same seed produces identical results."""
        p1 = EuropeanPricer(num_paths=10_000, seed=123)
        p2 = EuropeanPricer(num_paths=10_000, seed=123)
        r1 = p1.price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        r2 = p2.price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.20,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            _ONE_STEP,
        )
        assert r1.mean.amount == pytest.approx(r2.mean.amount, abs=1e-10)


_GBM_SPEC = {
    "process": {"type": "gbm", "r": 0.05, "q": 0.01, "sigma": 0.2},
    "initial_state": [100.0],
    "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
    "num_paths": 3,
    "seed": "42",
}


def test_simulate_paths_is_typed_deterministic_and_shaped() -> None:
    first = simulate_paths(_GBM_SPEC)
    second = simulate_paths(json.loads(json.dumps(_GBM_SPEC)))
    with pytest.raises(ValueError, match="invalid PathSimulationSpec: invalid type: string"):
        simulate_paths(json.dumps(_GBM_SPEC))
    assert isinstance(first, PathSummary)
    assert first.times == second.times == [0.0, 0.25, 0.5, 0.75, 1.0]
    assert first.values == second.values
    assert first.num_paths == 3
    assert first.num_simulated_paths == 3
    assert first.dim == 1
    assert first.factor_names == ["spot"]
    assert len(first.values) == 3 * 5
    assert first.values[0::5] == [100.0, 100.0, 100.0]
    assert repr(first) == 'PathSummary(paths=3, points=5, factors=["spot"])'


def test_path_summary_round_trips_through_json_and_pickle() -> None:
    summary = simulate_paths(_GBM_SPEC)
    pickled = pickle.loads(pickle.dumps(summary))  # noqa: S301 - trusted in-process round trip
    for restored in (PathSummary.from_json(summary.to_json()), pickled):
        assert restored.values == summary.values
        assert restored.times == summary.times
        assert restored.factor_names == summary.factor_names
    with pytest.raises(ValueError, match="invalid PathSummary JSON"):
        PathSummary.from_json("{}")


@pytest.mark.parametrize(
    ("process", "initial_state", "factor_names"),
    [
        (
            {
                "type": "heston",
                "r": 0.04,
                "q": 0.01,
                "kappa": 2.0,
                "theta": 0.05,
                "vol_of_vol": 0.3,
                "rho": -0.7,
                "v0": 0.03,
            },
            [100.0],
            ["spot", "variance"],
        ),
        (
            {
                "type": "hull_white_1f",
                "kappa": 0.8,
                "volatility": {"times": [0.0], "values": [0.01]},
                "theta_curve": [0.05],
                "theta_times": [0.0],
            },
            [0.02],
            ["short_rate"],
        ),
        (
            {
                "type": "cheyette_rough",
                "kappa": 0.03,
                "sigma_base": {"interpolation": "constant_intervals", "amplitudes": [[0.5, 0.0], [1.0, 0.005]]},
                "hurst": {"h": 0.1},
                "eta": 1.2,
                "rho": -0.3,
                "phi_times": [0.0],
                "phi_values": [0.02],
            },
            [0.0, 0.0],
            ["x", "y"],
        ),
        ({"type": "cir", "kappa": 0.5, "theta": 0.04, "sigma": 0.1}, [0.03], ["short_rate"]),
        (
            {
                "type": "multi_gbm",
                "assets": [{"r": 0.04, "q": 0.01, "sigma": 0.25}, {"r": 0.04, "q": 0.03, "sigma": 0.15}],
                "correlation": [1.0, 0.6, 0.6, 1.0],
            },
            [100.0, 50.0],
            ["spot_0", "spot_1"],
        ),
    ],
)
def test_simulate_paths_reaches_non_gbm_processes(
    process: dict[str, object], initial_state: list[float], factor_names: list[str]
) -> None:
    summary = simulate_paths({**_GBM_SPEC, "process": process, "initial_state": initial_state})
    dim = len(factor_names)
    assert summary.factor_names == factor_names
    assert summary.dim == dim
    assert len(summary.values) == 3 * 5 * dim
    if process["type"] == "heston":
        assert summary.values[:dim] == [*initial_state, process["v0"]]
        with pytest.raises(ValueError, match="one initial_state value"):
            simulate_paths({**_GBM_SPEC, "process": process, "initial_state": [*initial_state, process["v0"]]})
    else:
        assert summary.values[:dim] == initial_state
    assert all(math.isfinite(value) for value in summary.values)


def test_simulate_paths_antithetic_stores_each_stream_and_its_mirror() -> None:
    plain = simulate_paths(_GBM_SPEC)
    paired = simulate_paths({**_GBM_SPEC, "antithetic": True})
    assert paired.num_paths == 3
    assert paired.num_simulated_paths == 6
    # Stored path 2k is stream k; path 2k + 1 negates its normal draws.
    assert paired.values[0:5] == plain.values[0:5]
    assert paired.values[10:15] == plain.values[5:10]
    drift = (0.05 - 0.01 - 0.5 * 0.2**2) * 0.25
    up = math.log(paired.values[1] / 100.0) - drift
    down = math.log(paired.values[6] / 100.0) - drift
    assert up == pytest.approx(-down, abs=1e-12)


def test_simulate_paths_scheme_changes_the_paths_but_not_the_seeded_draws() -> None:
    exact = simulate_paths(_GBM_SPEC)
    euler = simulate_paths({**_GBM_SPEC, "scheme": "euler"})
    assert euler.values != exact.values
    assert simulate_paths({**_GBM_SPEC, "scheme": "default"}).values == exact.values


@pytest.mark.parametrize(
    ("spec", "message"),
    [
        ({**_GBM_SPEC, "paths": 3}, "unknown field"),
        ({**_GBM_SPEC, "process": {"type": "variance_gamma"}}, "unknown variant"),
        ({**_GBM_SPEC, "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": -0.2}}, "sigma"),
        ({**_GBM_SPEC, "initial_state": [-100.0]}, "initial"),
        ({**_GBM_SPEC, "initial_state": [100.0, 1.0]}, "initial_state"),
        ({**_GBM_SPEC, "num_paths": 0}, "num_paths"),
        (
            {**_GBM_SPEC, "process": {"type": "cir", "kappa": 0.5, "theta": 0.04, "sigma": 0.1}, "scheme": "milstein"},
            "scheme 'milstein' is not available for process 'cir'",
        ),
        ("{bad", "invalid PathSimulationSpec: invalid type: string"),
        (42, "invalid PathSimulationSpec"),
    ],
)
def test_simulate_paths_maps_invalid_specs_to_value_error(spec: object, message: str) -> None:
    with pytest.raises(ValueError, match=message):
        simulate_paths(spec)  # type: ignore[arg-type]


def test_lrm_greeks_share_the_plain_asian_price_and_bracket_the_bump_delta() -> None:
    pricer = PathDependentPricer(20_000, 7, use_parallel=False)
    call = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.04,
        "dividend_yield": 0.01,
        "volatility": 0.25,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    greeks = pricer.price_with_lrm_greeks(call, settings=_MONTHLY)

    assert isinstance(greeks, LrmGreeks)
    assert greeks.price.mean.amount == pricer.price_asian(call, settings=_MONTHLY).mean.amount
    assert str(greeks.price.mean.currency) == "USD"
    assert greeks.delta.num_paths == greeks.vega.num_paths == 20_000

    bump = 0.5
    up = pricer.price_asian({**call, "spot": 100.0 + bump}, settings=_MONTHLY).mean.amount
    down = pricer.price_asian({**call, "spot": 100.0 - bump}, settings=_MONTHLY).mean.amount
    assert abs(greeks.delta.mean - (up - down) / (2 * bump)) < 5 * greeks.delta.stderr
    assert greeks.vega.stderr > 0.0

    put = pricer.price_with_lrm_greeks({**call, "option_type": "put"}, settings=_MONTHLY, currency="EUR")
    assert put.delta.mean < 0.0
    assert str(put.price.mean.currency) == "EUR"


def test_lrm_greeks_round_trip_and_tabulate() -> None:
    greeks = PathDependentPricer(2_000, 7, use_parallel=False).price_with_lrm_greeks(
        {
            "spot": 100.0,
            "strike": 100.0,
            "rate": 0.04,
            "dividend_yield": 0.01,
            "volatility": 0.25,
            "time_to_expiry": 1.0,
            "option_type": "call",
        },
        settings=_MONTHLY,
    )

    assert set(json.loads(greeks.to_json())) == {"price", "delta", "vega"}
    pickled = pickle.loads(pickle.dumps(greeks))  # noqa: S301 - trusted in-process round trip
    for restored in (LrmGreeks.from_json(greeks.to_json()), pickled):
        assert restored.to_json() == greeks.to_json()
    with pytest.raises(ValueError, match="invalid LrmGreeks JSON"):
        LrmGreeks.from_json('{"price": 1.0}')

    frame = greeks.to_pandas()
    assert list(frame.index) == ["price", "delta", "vega"]
    assert list(frame.columns) == ["mean", "stderr", "ci_lower", "ci_upper"]
    assert frame.loc["delta", "mean"] == greeks.delta.mean
    assert frame.loc["price", "ci_upper"] == greeks.price.ci_upper.amount
    assert "<table" in (greeks._repr_html_() or "")
    assert repr(greeks).startswith("LrmGreeks(")
    assert "price=" in repr(greeks)


_CALL = {
    "spot": 100.0,
    "strike": 100.0,
    "rate": 0.04,
    "dividend_yield": 0.01,
    "volatility": 0.25,
    "time_to_expiry": 1.0,
    "option_type": "call",
}


def test_lrm_streams_more_than_four_million_grid_points() -> None:
    settings = {**_MONTHLY, "time_grid": {**_ONE_STEP, "num_steps": 40}}
    greeks = PathDependentPricer(100_001).price_with_lrm_greeks(_CALL, settings)
    assert greeks.price.num_paths == 100_001
    assert 0.0 < greeks.delta.mean < 1.0


@pytest.mark.parametrize(
    ("field", "value"), [("spot", 0.0), ("strike", -1.0), ("volatility", -0.2), ("time_to_expiry", 0.0)]
)
def test_mc_raw_market_validation(field: str, value: float) -> None:
    market = {**_CALL, field: value}
    with pytest.raises(ValueError, match=field):
        EuropeanPricer(500).price_gbm(market, _ONE_STEP)
    asian = PathDependentPricer(500)
    for price in (asian.price_asian, asian.price_with_lrm_greeks):
        with pytest.raises(ValueError, match=field):
            price(market, _MONTHLY)


@pytest.mark.parametrize("averaging", ["arithmetic", "geometric"])
def test_asian_schedule_duplicates_and_history(averaging: str) -> None:
    settings = {
        "time_grid": {"type": "times", "times": [0.0, 0.2, 0.9, 1.0]},
        "averaging": averaging,
        "fixings": [{"step": 2, "multiplier": 1.0}, {"step": 2, "multiplier": 2.0}],
        "history": [80.0],
    }
    pricer = PathDependentPricer(500, 7, use_parallel=False, antithetic=True)
    fixed = {**_CALL, "rate": 0.0, "dividend_yield": 0.0, "volatility": 0.0, "strike": 90.0}
    assert EuropeanPricer(500).price_gbm(fixed, _ONE_STEP).mean.amount == pytest.approx(10.0)
    average = 380.0 / 3.0 if averaging == "arithmetic" else (100.0 * 200.0 * 80.0) ** (1 / 3)
    assert pricer.price_asian(fixed, settings).mean.amount == pytest.approx(average - 90.0)
    with pytest.raises(ValueError, match="vol"):
        pricer.price_with_lrm_greeks(fixed, settings)
    greeks = pricer.price_with_lrm_greeks(_CALL, settings)
    assert greeks.price.mean.amount == pytest.approx(pricer.price_asian(_CALL, settings).mean.amount)
    assert greeks.price.num_paths == greeks.delta.num_paths == greeks.vega.num_paths == 500
    assert greeks.price.num_simulated_paths == 1000


def test_mc_requires_matching_grid_and_explicit_fixings() -> None:
    short_grid = {"type": "uniform", "expiry": 0.5, "num_steps": 12}
    with pytest.raises(ValueError, match="expiry"):
        EuropeanPricer(500).price_gbm(_CALL, short_grid)
    asian = PathDependentPricer(500)
    for price in (asian.price_asian, asian.price_with_lrm_greeks):
        for key in ("time_grid", "averaging", "fixings", "history"):
            with pytest.raises(ValueError, match=key):
                price(_CALL, {k: v for k, v in _MONTHLY.items() if k != key})
        with pytest.raises(ValueError, match="expiry"):
            price(_CALL, {**_MONTHLY, "time_grid": short_grid})
    with pytest.raises(ValueError, match="Sobol"):
        PathDependentPricer(512, use_sobol=True, use_parallel=False).price_with_lrm_greeks(_CALL, _MONTHLY)
    with pytest.raises(ValueError, match="Sobol"):
        PathDependentPricer(512, use_brownian_bridge=True, use_sobol=False, use_parallel=False)


def test_mc_rejects_oversized_runs_before_building_the_grid() -> None:
    with pytest.raises(ValueError, match="10000000"):
        EuropeanPricer(10_000_001).price_gbm(_CALL, _ONE_STEP)
    for name in ("price_asian", "price_with_lrm_greeks"):
        with pytest.raises(ValueError, match="10000000"):
            getattr(PathDependentPricer(10_000_001), name)(_CALL, _MONTHLY)
    huge_grid = {**_ONE_STEP, "num_steps": 1_000_000_000}
    with pytest.raises(ValueError, match=r"storage|overflow"):
        EuropeanPricer(2).price_gbm(_CALL, huge_grid)


def test_heston_params_feller_condition_includes_the_boundary() -> None:
    assert HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7).satisfies_feller()
    assert HestonParams(v0=0.04, kappa=1.0, theta=0.045, vol_of_vol=0.3, rho=-0.7).satisfies_feller()
    assert not HestonParams(v0=0.04, kappa=1.0, theta=0.04, vol_of_vol=0.5, rho=-0.7).satisfies_feller()


@pytest.mark.parametrize(
    "greek",
    [
        finite_diff_delta,
        finite_diff_gamma,
    ],
)
@pytest.mark.parametrize(
    ("spot", "bump_size", "message"),
    [
        (0.0, 0.01, "initial_spot"),
        # A non-finite float has no JSON form, so the spec itself is rejected.
        (float("nan"), 0.01, "invalid GbmEuropeanFdSpec"),
        (100.0, 0.0, "bump_size"),
        (100.0, float("inf"), "invalid GbmEuropeanFdSpec"),
        (1e-8, 2.0, "central stencil"),
    ],
)
def test_finite_difference_greeks_map_invalid_stencils_to_value_error(
    greek: GreekFunction,
    spot: float,
    bump_size: float,
    message: str,
) -> None:
    with pytest.raises(ValueError, match=message):
        greek({
            "spot": spot,
            "strike": 100.0,
            "rate": 0.05,
            "dividend_yield": 0.0,
            "volatility": 0.2,
            "time_to_expiry": 1.0,
            "option_type": "call",
            "num_paths": 8,
            "num_steps": 1,
            "bump_size": bump_size,
        })
