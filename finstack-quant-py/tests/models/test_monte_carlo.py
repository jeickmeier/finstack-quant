"""Tests for Monte Carlo pricing through the pricer and engine surfaces.

Seeded references use offline NumPy 2.5.1 Philox4x32-10 replay with the
declared seed, path ID as stream, open midpoint uniforms and Box-Muller
normals. The exact GBM samples and antithetic groups are in model years.
Tolerances of 1e-12 to 1e-10 allow for floating-point reduction order.
"""

from collections.abc import Callable
import json
import math
from pathlib import Path
import pickle

import pytest

from finstack_quant.models import HestonParams
from finstack_quant.models.monte_carlo import (
    EuropeanPricer,
    FiniteDiffEstimate,
    LrmGreeks,
    PathDependentPricer,
    PathSummary,
    finite_diff_delta,
    finite_diff_gamma,
    simulate_paths,
)

GreekFunction = Callable[..., FiniteDiffEstimate]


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
        return EuropeanPricer(num_paths=50_000, seed=42, use_parallel=False, antithetic=False)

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
            currency="USD",
        ).estimate
        assert result.mean.amount == pytest.approx(10.471323184623945, abs=1e-11)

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
            currency="USD",
        ).estimate
        assert result.mean.amount == pytest.approx(5.620304503592065, abs=1e-11)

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
            currency="USD",
        ).estimate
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
            currency="USD",
        ).estimate
        assert itm.mean.amount == pytest.approx(24.559900286550615, abs=1e-11)
        assert itm.mean.amount > atm.mean.amount

    def test_seeded_call_and_put(self, pricer: EuropeanPricer) -> None:
        """Independent one-step Philox replay and continuous-rate Black-Scholes prices."""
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
            currency="USD",
        ).estimate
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
            currency="USD",
        ).estimate
        assert call.mean.amount == pytest.approx(10.471323184623945, abs=1e-11)
        assert put.mean.amount == pytest.approx(5.620304503592065, abs=1e-11)
        # Four standard errors from the independent seeded Philox sample.
        assert call.stderr == pytest.approx(0.06623672792250317, abs=1e-12)
        assert put.stderr == pytest.approx(0.038714206115870294, abs=1e-12)
        assert call.mean.amount == pytest.approx(10.450583572185565, abs=0.26494691169001267)
        assert put.mean.amount == pytest.approx(5.573526022256971, abs=0.15485682446348117)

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
            currency="USD",
        ).estimate
        assert result.stderr == pytest.approx(0.06623672792250317, abs=1e-12)
        assert result.ci_lower.amount < result.mean.amount
        assert result.ci_upper.amount > result.mean.amount
        assert result.num_paths == 50_000

    def test_seed_reproducibility(self) -> None:
        """Same seed produces identical results."""
        p1 = EuropeanPricer(num_paths=10_000, seed=123, use_parallel=False, antithetic=False)
        p2 = EuropeanPricer(num_paths=10_000, seed=123, use_parallel=False, antithetic=False)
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
            currency="USD",
        ).estimate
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
            currency="USD",
        ).estimate
        assert r1.mean.amount == r2.mean.amount
        assert r1.mean.amount == pytest.approx(10.5892675696753, abs=1e-10)


_GBM_SPEC = {
    "process": {"type": "gbm", "r": 0.05, "q": 0.01, "sigma": 0.2},
    "scheme": "exact",
    "use_parallel": False,
    "antithetic": False,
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


def test_checked_dividend_grid_and_frozen_forward_replay() -> None:
    # MC-06, zero carry and volatility, adjacent post-ex nodes.
    raw = {**_GBM_SPEC, "num_paths": 1, "time_grid": {"type": "uniform", "expiry": 2.0, "num_steps": 2}}
    payments = {
        "type": "gbm_with_dividends",
        "params": {"r": 0.0, "q": 0.0, "sigma": 0.0},
        "dividends": [[1.0, {"cash": 10.0}], [1.0000000000000002, {"cash": 5.0}]],
    }
    dividends = simulate_paths({**raw, "process": payments})
    assert dividends.times == [0.0, 1.0, 1.0000000000000002, 2.0]
    assert dividends.values == [100.0, 90.0, 85.0, 85.0]
    lmm = {
        "type": "lmm",
        "num_factors": 2,
        "initial_forwards": [0.03],
        "tenors": [0.0, 2.0],
        "displacements": [0.01],
        "accrual_factors": [2.0],
        "vol_times": [],
        "vol_values": [[[0.2, -0.1]]],
    }
    spec = {**raw, "scheme": "lmm_predictor_corrector", "initial_state": [], "process": lmm}
    fixed = simulate_paths(spec)
    assert fixed.factor_names == ["forward_0"]
    assert fixed.values == [0.03, 0.03, 0.03]
    with pytest.raises(ValueError, match="initial_state"):
        simulate_paths({**spec, "initial_state": [0.03]})
    with pytest.raises(ValueError, match="loading"):
        simulate_paths({**spec, "process": {**lmm, "vol_values": [[[0.2, -0.1, 0.0]]]}})


def test_exact_hull_white_preserves_signed_endpoints_and_rejects_missing_origin() -> None:
    # MC-07, the half-life at kappa=ln(2) is one year. Zero volatility
    # puts the endpoint halfway between the opening rate and signed level.
    levels = {
        "type": "hull_white_1f",
        "kappa": 0.6931471805599453,
        "volatility": {"times": [0.0], "values": [0.0]},
        "theta_times": [0.0],
        "theta_curve": [-0.03],
    }
    spec = {**_GBM_SPEC, "process": levels, "num_paths": 1, "time_grid": _ONE_STEP, "initial_state": [-0.01]}
    paths = simulate_paths(spec)
    assert paths.factor_names == ["short_rate"]
    assert paths.values == pytest.approx([-0.01, -0.02], rel=0, abs=1e-16)
    with pytest.raises(ValueError, match="theta schedule"):
        simulate_paths({**spec, "process": {**levels, "theta_times": [1.0]}})
    with pytest.raises(ValueError, match=r"scheme|unknown variant"):
        simulate_paths({**spec, "scheme": "euler"})


def test_zero_speed_commodity_and_deterministic_ou_reductions() -> None:
    raw = {**_GBM_SPEC, "num_paths": 1, "time_grid": _ONE_STEP}
    commodity = {
        "type": "schwartz_smith",
        "kappa": 0.0,
        "sigma_x": 0.0,
        "sigma_y": 0.0,
        "rho_xy": 1.0,
        "lambda_x": 0.25,
        "mu_y": -0.125,
    }
    paths = simulate_paths({**raw, "process": commodity, "scheme": "exact_schwartz_smith", "initial_state": [0.5, 4.0]})
    assert paths.factor_names == ["x", "y"]
    assert paths.values == [0.5, 4.0, 0.25, 3.875]
    ou = {"type": "multi_ou", "kappas": [3.0], "thetas": [0.0], "sigmas": [0.0]}
    # MC-05, exact OU mean at one year.
    assert simulate_paths({**raw, "process": ou, "initial_state": [1.0]}).values[1] == pytest.approx(
        0.049787068367863944, abs=1e-15
    )


def test_full_width_replay_and_correlation_controls() -> None:
    spec = {**_GBM_SPEC, "seed": "18446744073709551615", "antithetic": True}
    paths = simulate_paths(spec)
    assert paths.replay["seed"] == "18446744073709551615"
    assert simulate_paths(paths.replay).values == paths.values
    assert simulate_paths({**paths.replay, "use_parallel": True}).values == paths.values
    matrix = {"type": "multi_brownian", "mus": [0.0], "sigmas": [1.0], "correlation": [1.0]}
    with pytest.raises(ValueError, match="pivot_tolerance"):
        simulate_paths({**spec, "process": matrix})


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
                "pivot_tolerance": 0.0,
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
    scheme = {
        "heston": "qe_m",
        "hull_white_1f": "exact",
        "cheyette_rough": "cheyette_rough_frozen_amplitude",
        "cir": "qe",
        "multi_gbm": "exact",
    }[str(process["type"])]
    summary = simulate_paths({**_GBM_SPEC, "scheme": scheme, "process": process, "initial_state": initial_state})
    dim = len(factor_names)
    assert summary.factor_names == factor_names
    assert summary.dim == dim
    assert len(summary.values) == 3 * 5 * dim
    if process["type"] == "heston":
        assert summary.values[:dim] == [*initial_state, process["v0"]]
        with pytest.raises(ValueError, match="one initial_state value"):
            simulate_paths({
                **_GBM_SPEC,
                "scheme": scheme,
                "process": process,
                "initial_state": [*initial_state, process["v0"]],
            })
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
    # First quarter spots for Philox4x32-10 stream 0 and its mirror (NumPy replay).
    assert paired.values[1] == pytest.approx(94.57612640211201, abs=1e-12)
    assert paired.values[6] == pytest.approx(106.79758259391055, abs=1e-12)


@pytest.mark.parametrize("scheme", ["default", "euler", "milstein", "log_euler"])
def test_simulate_paths_rejects_non_exact_gbm(scheme: str) -> None:
    with pytest.raises(ValueError, match=r"unknown variant|scheme"):
        simulate_paths({**_GBM_SPEC, "scheme": scheme})


@pytest.mark.parametrize(
    ("spec", "message"),
    [
        ({**_GBM_SPEC, "paths": 3}, "unknown field"),
        ({**_GBM_SPEC, "process": {"type": "variance_gamma"}}, "unknown variant"),
        ({**_GBM_SPEC, "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": -0.2}}, "sigma"),
        ({**_GBM_SPEC, "initial_state": [-100.0]}, "initial"),
        (
            {
                **_GBM_SPEC,
                "process": {
                    "type": "gbm_with_dividends",
                    "params": {"r": 0.05, "q": 0.0, "sigma": 0.2},
                    "dividends": [[0.0, {"cash": 1.0}]],
                },
            },
            "Dividend time",
        ),
        (
            {
                **_GBM_SPEC,
                "process": {"type": "multi_gbm", "assets": [{"r": 0.05, "q": 0.0, "sigma": 0.2}] * 2},
                "initial_state": [100.0, 0.0],
            },
            "strictly positive",
        ),
        ({**_GBM_SPEC, "initial_state": [100.0, 1.0]}, "initial_state"),
        ({**_GBM_SPEC, "num_paths": 0}, "num_paths"),
        (
            {**_GBM_SPEC, "process": {"type": "cir", "kappa": 0.5, "theta": 0.04, "sigma": 0.1}, "scheme": "exact"},
            "scheme 'exact' is not available for process 'cir'",
        ),
        ("{bad", "invalid PathSimulationSpec: invalid type: string"),
        (42, "invalid PathSimulationSpec"),
    ],
)
def test_simulate_paths_maps_invalid_specs_to_value_error(spec: object, message: str) -> None:
    with pytest.raises(ValueError, match=message):
        simulate_paths(spec)  # type: ignore[arg-type]


def test_lrm_greeks_share_the_plain_asian_price_and_match_independent_scores() -> None:
    pricer = PathDependentPricer(20_000, 7, use_parallel=False, antithetic=False)
    call = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.04,
        "dividend_yield": 0.01,
        "volatility": 0.25,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    greeks = pricer.price_with_lrm_greeks(call, settings=_MONTHLY, currency="USD")

    assert isinstance(greeks, LrmGreeks)
    assert greeks.run["seed"] == "7"
    assert greeks.run["times"][0] == 0
    assert greeks.run["times"][-1] == 1
    with pytest.raises(ValueError, match="explicit"):
        PathDependentPricer()
    assert greeks.price_distribution["population"] == "estimator_groups"
    assert greeks.price_distribution["count"] == greeks.price.num_paths
    assert greeks.price.mean.amount == pricer.price_asian(call, settings=_MONTHLY, currency="USD").estimate.mean.amount
    assert str(greeks.price.mean.currency) == "USD"
    assert greeks.delta.num_paths == greeks.vega.num_paths == 20_000

    expected = json.loads((Path(__file__).parents[1] / "data/monte_carlo_references.json").read_text())["asian_lrm"]
    assert greeks.price.mean.amount == pytest.approx(expected["price"], abs=1e-11)
    assert greeks.delta.mean == pytest.approx(expected["delta"], abs=1e-11)
    assert greeks.delta.stderr == pytest.approx(expected["delta_stderr"], abs=1e-11)
    assert greeks.vega.mean == pytest.approx(expected["vega"], abs=1e-11)
    # NumPy seed-7 replay of 20,000 monthly GBM paths and scores per 1.0 decimal volatility.
    assert greeks.price.stderr == pytest.approx(0.07316955028393826, abs=1e-11)
    assert greeks.vega.stderr == pytest.approx(1.84787817163995900, abs=1e-11)

    put = pricer.price_with_lrm_greeks({**call, "option_type": "put"}, settings=_MONTHLY, currency="EUR")
    assert put.price.mean.amount == pytest.approx(5.221708689671342, abs=1e-11)
    assert put.price.stderr == pytest.approx(0.052560213108688934, abs=1e-11)
    assert put.delta.mean == pytest.approx(expected["put_delta"], abs=1e-11)
    assert put.delta.stderr == pytest.approx(0.010056396970109367, abs=1e-11)
    assert put.vega.mean == pytest.approx(23.32774163289653100, abs=1e-11)
    assert put.vega.stderr == pytest.approx(1.43742657195486700, abs=1e-11)
    assert str(put.price.mean.currency) == "EUR"


def test_lrm_greeks_round_trip_and_tabulate() -> None:
    greeks = PathDependentPricer(2_000, 7, False, False).price_with_lrm_greeks(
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
        currency="USD",
    )

    assert set(json.loads(greeks.to_json())) == {"price", "price_distribution", "delta", "vega", "run"}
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


def test_gbm_preserves_integrated_variance_at_short_expiry() -> None:
    pricer = EuropeanPricer(512, 42, use_parallel=False, antithetic=False)
    base = {**_CALL, "rate": 0.0, "dividend_yield": 0.0, "volatility": 1.0}
    ordinary = pricer.price_gbm(base, _ONE_STEP, currency="USD").estimate
    scaled = {**base, "volatility": 1e155, "time_to_expiry": 1e-310}
    short = pricer.price_gbm(scaled, {**_ONE_STEP, "expiry": 1e-310}, currency="USD").estimate
    assert ordinary.mean.amount == pytest.approx(45.932927434944396, rel=1e-12)
    assert short.mean.amount == pytest.approx(45.932927434944396, rel=1e-12)


def test_asian_flat_geometric_and_signed_historical_fixings() -> None:
    pricer = PathDependentPricer(2, 42, use_parallel=False, antithetic=False)
    base = {**_CALL, "rate": 0.0, "dividend_yield": 0.0, "volatility": 0.0}
    fixed = {**base, "spot": 1e16, "strike": 1e16}
    tied = {**_MONTHLY, "averaging": "geometric", "history": [1e16]}
    assert pricer.price_asian(fixed, tied, currency="USD").estimate.mean.amount == 0.0
    observed = {**_MONTHLY, "fixings": [], "history": [1e16, 1.0, -1e16]}
    price = pricer.price_asian({**base, "strike": 0.2}, observed, currency="USD").estimate
    assert price.mean.amount == pytest.approx(0.13333333333333333)


def test_lrm_streams_more_than_four_million_grid_points() -> None:
    settings = {**_MONTHLY, "time_grid": {**_ONE_STEP, "num_steps": 40}}
    greeks = PathDependentPricer(100_001, 42, False, False).price_with_lrm_greeks(_CALL, settings, "USD")
    assert greeks.price.num_paths == 100_001
    assert 0.0 < greeks.delta.mean < 1.0


@pytest.mark.parametrize(
    ("field", "value"), [("spot", 0.0), ("strike", -1.0), ("volatility", -0.2), ("time_to_expiry", 0.0)]
)
def test_mc_raw_market_validation(field: str, value: float) -> None:
    market = {**_CALL, field: value}
    with pytest.raises(ValueError, match=field):
        EuropeanPricer(500, 42, False, False).price_gbm(market, _ONE_STEP, currency="USD")
    asian = PathDependentPricer(500, 42, False, False)
    for price in (asian.price_asian, asian.price_with_lrm_greeks):
        with pytest.raises(ValueError, match=field):
            price(market, _MONTHLY, "USD")


@pytest.mark.parametrize(
    ("averaging", "payoff", "price"),
    [("arithmetic", 36.666666666666664, 29.159290485900936), ("geometric", 26.96070952851464, 19.035808709781033)],
)
def test_asian_schedule_duplicates_and_history(averaging: str, payoff: float, price: float) -> None:
    """Undiscounted settlement for fixings 100, 200 and 80, strike 90."""
    settings = {
        "time_grid": {"type": "times", "times": [0.0, 0.2, 0.9, 1.0]},
        "averaging": averaging,
        "fixings": [{"step": 2, "multiplier": 1.0}, {"step": 2, "multiplier": 2.0}],
        "history": [80.0],
    }
    pricer = PathDependentPricer(500, 7, use_parallel=False, antithetic=True)
    fixed = {**_CALL, "rate": 0.0, "dividend_yield": 0.0, "volatility": 0.0, "strike": 90.0}
    assert EuropeanPricer(500, 42, False, False).price_gbm(
        fixed, _ONE_STEP, currency="USD"
    ).estimate.mean.amount == pytest.approx(10.0)
    assert pricer.price_asian(fixed, settings, currency="USD").estimate.mean.amount == pytest.approx(payoff, abs=1e-12)
    with pytest.raises(ValueError, match="vol"):
        pricer.price_with_lrm_greeks(fixed, settings, "USD")
    greeks = pricer.price_with_lrm_greeks(_CALL, settings, "USD")
    assert greeks.price.mean.amount == pytest.approx(price, abs=1e-11)
    assert pricer.price_asian(_CALL, settings, currency="USD").estimate.mean.amount == pytest.approx(price, abs=1e-11)
    assert greeks.price.num_paths == greeks.delta.num_paths == greeks.vega.num_paths == 500
    assert greeks.price.num_simulated_paths == 1000
    assert greeks.price.sampling == {"type": "antithetic"}


def test_mc_requires_matching_grid_and_explicit_fixings() -> None:
    short_grid = {"type": "uniform", "expiry": 0.5, "num_steps": 12}
    with pytest.raises(ValueError, match="expiry"):
        EuropeanPricer(500, 42, False, False).price_gbm(_CALL, short_grid, currency="USD")
    asian = PathDependentPricer(500, 42, False, False)
    for price in (asian.price_asian, asian.price_with_lrm_greeks):
        for key in ("time_grid", "averaging", "fixings", "history"):
            with pytest.raises(ValueError, match=key):
                price(_CALL, {k: v for k, v in _MONTHLY.items() if k != key}, "USD")
        with pytest.raises(ValueError, match="expiry"):
            price(_CALL, {**_MONTHLY, "time_grid": short_grid}, "USD")


def test_mc_relative_stderr_handles_zero_and_small_means() -> None:
    pricer = EuropeanPricer(128, seed=17, use_parallel=False, antithetic=False)
    zero = pricer.price_gbm({**_CALL, "spot": 1.0, "volatility": 0.0}, _ONE_STEP, currency="USD").estimate
    assert zero.sampling == {"type": "independent"}
    assert zero.relative_stderr() is None
    assert zero.stderr == zero.ci_lower.amount == zero.ci_upper.amount == 0
    assert type(zero).from_json(zero.to_json()).relative_stderr() is None
    small = pricer.price_gbm({**_CALL, "spot": 1e-11, "strike": 1e-11}, _ONE_STEP, currency="USD").estimate
    assert 0 < small.mean.amount < 1e-10
    # Independent Philox replay of the 128-path estimate at this scale.
    assert small.relative_stderr() == pytest.approx(0.14072226018096137, abs=1e-12)


@pytest.mark.parametrize("construction", ["chronological", "brownian_bridge"])
def test_sobol_profile_and_replicate_spread(construction: str) -> None:
    profile = {"replicates": 3, "points_per_replicate": 4, "construction": construction, "seed": "18446744073709551615"}
    pricer = PathDependentPricer(sobol=profile)
    assert pricer.num_paths == 12
    assert pricer.sobol == profile
    assert not pricer.use_parallel
    assert not pricer.antithetic
    result = pricer.price_asian(_CALL, _MONTHLY, currency="USD").estimate
    assert result.num_paths == 3
    assert result.num_simulated_paths == 12
    assert result.stderr is result.ci_lower is result.ci_upper is result.std_dev is result.relative_stderr() is None
    assert result.sampling["type"] == "sobol"
    assert result.sampling["profile"] == profile
    assert result.sampling["use_parallel"] is False
    assert result.sampling["times"][-1] == 1.0
    assert result.sampling["replicate_std_dev"] > 0
    assert type(result).from_json(result.to_json()).to_json() == result.to_json()
    assert result.to_json() == pricer.price_asian(_CALL, _MONTHLY, currency="USD").estimate.to_json()
    with pytest.raises(ValueError, match="Sobol"):
        pricer.price_with_lrm_greeks(_CALL, _MONTHLY, "USD")
    with pytest.raises(ValueError, match="Sobol"):
        pricer.price_asian(_CALL, {**_MONTHLY, "time_grid": {**_ONE_STEP, "num_steps": 41}}, currency="USD")
    for key in profile:
        with pytest.raises(ValueError, match=key):
            PathDependentPricer(sobol={name: value for name, value in profile.items() if name != key})
    for bad in ({"replicates": 1}, {"replicates": 17}, {"points_per_replicate": 3}, {"points_per_replicate": 2**22}):
        with pytest.raises(ValueError, match="Sobol"):
            PathDependentPricer(sobol={**profile, **bad})
    for conflicts in ({"num_paths": 17}, {"seed": 7}, {"antithetic": True}, {"use_parallel": True}):
        with pytest.raises(ValueError, match="Sobol"):
            PathDependentPricer(sobol=profile, **conflicts)


def test_sobol_restoration_rejects_inconsistent_inference() -> None:
    profile = {"replicates": 2, "points_per_replicate": 1, "construction": "chronological", "seed": "0"}
    pricer = PathDependentPricer(sobol=profile)
    zero = pricer.price_asian({**_CALL, "spot": 1.0, "volatility": 0.0}, _MONTHLY, currency="USD").estimate
    assert zero.sampling["replicate_std_dev"] == 0.0
    assert zero.stderr is zero.ci_lower is zero.ci_upper is None
    result = pricer.price_asian(_CALL, _MONTHLY, currency="USD").estimate
    wire = json.loads(result.to_json())
    for bad in ({"stderr": 0}, {"num_paths": 3}, {"num_simulated_paths": 3}):
        with pytest.raises(ValueError, match="Sobol"):
            type(result).from_json(json.dumps({**wire, **bad}))


def test_money_estimate_rejects_obsolete_retained_path_statistics() -> None:
    result = EuropeanPricer(16, 42, False, False).price_gbm(_CALL, _ONE_STEP, currency="USD").estimate
    wire = json.loads(result.to_json())
    with pytest.raises(ValueError, match="unknown field"):
        type(result).from_json(json.dumps({**wire, "min": 4.0, "median": 3.0}))


def test_mc_rejects_oversized_runs_before_building_the_grid() -> None:
    with pytest.raises(ValueError, match="10000000"):
        EuropeanPricer(10_000_001, 42, False, False).price_gbm(_CALL, _ONE_STEP, currency="USD")
    for name in ("price_asian", "price_with_lrm_greeks"):
        with pytest.raises(ValueError, match="10000000"):
            getattr(PathDependentPricer(10_000_001, 42, False, False), name)(_CALL, _MONTHLY, "USD")
    huge_grid = {**_ONE_STEP, "num_steps": 1_000_000_000}
    with pytest.raises(ValueError, match=r"storage|overflow"):
        EuropeanPricer(2, 42, False, False).price_gbm(_CALL, huge_grid, currency="USD")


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
    ("spot", "bump_fraction", "message"),
    [
        (0.0, 0.01, "spot"),
        # A non-finite float has no JSON form, so the spec itself is rejected.
        (float("nan"), 0.01, "invalid GbmEuropeanFdSpec"),
        (100.0, 0.0, "bump_fraction"),
        (100.0, float("inf"), "invalid GbmEuropeanFdSpec"),
        (1e-8, 2.0, "bump_fraction"),
        (1e9, 1e-18, "collapsed"),
    ],
)
def test_finite_difference_greeks_map_invalid_stencils_to_value_error(
    greek: GreekFunction,
    spot: float,
    bump_fraction: float,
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
            "currency": "USD",
            "seed": "42",
            "antithetic": True,
            "use_parallel": False,
            "bump_fraction": bump_fraction,
        })


def test_paired_finite_difference_geometry_uncertainty_and_work() -> None:
    spec = {
        "spot": float(2**52),
        "strike": 1.0,
        "rate": 0.0,
        "dividend_yield": 0.0,
        "volatility": 0.0,
        "time_to_expiry": 1.0,
        "option_type": "call",
        "currency": "EUR",
        "seed": str(2**64 - 1),
        "num_paths": 3,
        "antithetic": True,
        "use_parallel": False,
        "bump_fraction": 1.3877787807814457e-16,
    }
    delta, gamma = finite_diff_delta(spec), finite_diff_gamma(spec)
    assert delta.grid == [0.0, 1.0]
    assert (delta.down_width, delta.up_width) == (0.5, 1.0)
    assert (delta.ci_lower, delta.ci_upper) == (1.0, 1.0)
    assert (gamma.ci_lower, gamma.ci_upper) == (0.0, 0.0)
    assert (delta.independent_stderr, gamma.independent_stderr) == (0.0, 0.0)
    assert (delta.unit, gamma.unit) == ("currency_per_spot", "currency_per_spot_squared")
    assert (delta.currency, delta.seed) == ("EUR", 2**64 - 1)
    assert (delta.num_paths, delta.num_simulated_paths) == (3, 6)
    assert (delta.num_valuations, gamma.num_valuations) == (12, 18)
    assert FiniteDiffEstimate.from_json(gamma.to_json()).to_json() == gamma.to_json()
    payload = json.loads(gamma.to_json())
    assert payload["seed"] == spec["seed"]
    with pytest.raises(ValueError, match="work counts"):
        FiniteDiffEstimate.from_json(json.dumps(payload | {"num_valuations": 6}))
    for invalid in (
        {"std_dev": 1.0, "stderr": 1.0, "ci_95": [-1.0, 1.0]},
        {"std_dev": 1.7320508075688772, "stderr": 1.0, "ci_95": [-42.0, 42.0]},
    ):
        with pytest.raises(ValueError, match="uncertainty"):
            FiniteDiffEstimate.from_json(json.dumps(payload | invalid))
    for invalid, reason in [
        ({"num_steps": 100_000_000, "num_paths": 1}, "num_steps"),
        ({"num_steps": 1}, "num_steps"),
        ({"num_paths": 1}, "num_paths"),
        ({"strike": 0.0}, "strike"),
        ({"bump_fraction": 1.0}, "bump_fraction"),
    ]:
        with pytest.raises(ValueError, match=reason):
            finite_diff_delta(spec | invalid)
    for field in ("bump_fraction", "currency", "num_paths", "seed", "use_parallel", "antithetic"):
        with pytest.raises(ValueError, match=field):
            finite_diff_gamma({k: v for k, v in spec.items() if k != field})


def test_cheyette_frozen_amplitude_path() -> None:
    """Offline Philox replay with direct OU integrals and a newest-cell RL draw."""
    process = {
        "type": "cheyette_rough",
        "kappa": 0.03,
        "sigma_base": {"interpolation": "linear", "amplitudes": [[0.0, 0.005]]},
        "hurst": {"h": 0.1},
        "eta": 1.2,
        "rho": -0.3,
        "phi_times": [0.0],
        "phi_values": [0.02],
    }
    spec = {
        "process": process,
        "scheme": "cheyette_rough_frozen_amplitude",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [0.0, 0.0],
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 2},
        "num_paths": 1,
        "seed": "7",
    }
    # Absolute tolerance allows elementary-function rounding for decimal rates.
    assert simulate_paths(spec).values == pytest.approx(
        [0.0, 0.0, 0.0042520634729055155, 1.2314361021454926e-05, 0.004452863875280785, 5.299281127558516e-05],
        rel=0,
        abs=1e-16,
    )
    with pytest.raises(ValueError, match="invalid PathSimulationSpec"):
        simulate_paths({**spec, "process": {**process, "sigma_base": {"times": [0.0], "values": [0.04]}}})


def test_rough_heston_moment_matched_path() -> None:
    """Offline Philox replay using gamma weights and conditional QE exponential moments."""
    spec = {
        "process": {
            "type": "rough_heston",
            "r": 0.05,
            "q": 0.02,
            "hurst": {"h": 0.1},
            "kappa": 2.0,
            "theta": 0.04,
            "v0": 0.04,
            "vol_of_vol": 0.3,
            "rho": -0.7,
        },
        "scheme": "rough_heston_hybrid",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0],
        "time_grid": {"type": "uniform", "expiry": 0.02, "num_steps": 2},
        "num_paths": 1,
        "seed": "42",
    }
    assert simulate_paths(spec).values == pytest.approx(
        [100.0, 0.04, 98.28435814479646, 0.04273439750481906, 99.07367968174916, 0.012924464499506226],
        rel=0,
        abs=1e-12,
    )
    with pytest.raises(ValueError, match="one initial_state value"):
        simulate_paths({**spec, "initial_state": [100.0, 0.04]})
