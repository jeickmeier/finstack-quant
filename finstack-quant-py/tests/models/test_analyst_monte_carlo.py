"""Executable financial checks behind analyst lessons 2.6 through 2.8.

Seeded prices and standard errors are independent offline NumPy references.
Philox4x32-10 uses the seed as key, path ID as stream, 52-bit open midpoint
uniforms and Box-Muller normals. References use exact GBM transitions, sample
standard errors across independent groups and the specified fixing schedules.
"""

import datetime
import json
from pathlib import Path

import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.models import asian_option_price, barrier_option_price, bs_price
from finstack_quant.models.monte_carlo import (
    EuropeanPricer,
    LsmcPricer,
    PathDependentPricer,
)
from finstack_quant.valuations.instruments import price_instrument

_AUTOCALLABLE_EXAMPLE = (
    Path(__file__).resolve().parents[3] / "finstack-quant/valuations/tests/instruments/json_examples/autocallable.json"
)


def test_simulation_integer_controls_reject_boolean_counts_and_seeds() -> None:
    for factory in (EuropeanPricer, PathDependentPricer):
        for flag in (True, False, np.bool_(True), np.bool_(False)):
            with pytest.raises(TypeError, match="integer"):
                factory(num_paths=flag, seed=7, use_parallel=False, antithetic=False)
            with pytest.raises(TypeError, match="integer"):
                factory(num_paths=16, seed=flag, use_parallel=False, antithetic=False)
        pricer = factory(num_paths=np.int64(16), seed=np.uint64(7), use_parallel=False, antithetic=False)
        assert (pricer.num_paths, pricer.seed) == (16, 7)
    with pytest.raises(TypeError):
        EuropeanPricer(num_paths=None, seed=None, use_parallel=False, antithetic=False)
    with pytest.raises(ValueError, match="explicit"):
        PathDependentPricer(num_paths=None, seed=None, use_parallel=False, antithetic=False)


def test_european_serial_parallel_and_seed_replay_are_identical() -> None:
    """Both runtime paths return the same estimate, interval, and sample counts."""
    estimates = [
        EuropeanPricer(num_paths=4096, seed=17, use_parallel=parallel, antithetic=False)
        .price_gbm(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.2,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            time_grid={"type": "uniform", "expiry": 1.0, "num_steps": 1},
            currency="USD",
        )
        .estimate
        for parallel in (False, True, False)
    ]
    signatures = [
        (
            item.mean.amount,
            item.stderr,
            item.ci_lower.amount,
            item.ci_upper.amount,
            item.num_paths,
            item.num_simulated_paths,
        )
        for item in estimates
    ]
    assert signatures[0] == signatures[1] == signatures[2]
    assert estimates[0].mean.amount == pytest.approx(10.24827093886066, abs=1e-12)
    assert estimates[0].stderr == pytest.approx(0.23097711330502171, abs=1e-12)
    # Black-Scholes continuous-rate call within four independent Philox sample errors.
    assert estimates[0].mean.amount == pytest.approx(10.450583572185565, abs=0.9239084532200869)


def test_maturity_only_lsmc_counts_pairs_and_uses_pair_mean_standard_error() -> None:
    """N paired estimators and 2N plain estimators have the same path budget."""
    seed = 17
    spot, strike, rate, vol, expiry = 100.0, 100.0, 0.05, 0.2, 1.0
    results = []
    for antithetic, count, expected, stderr in (
        (True, 2048, 5.529363189708743, 0.10283814179697118),
        (False, 4096, 5.694570359909498, 0.1363333245962779),
    ):
        result = (
            LsmcPricer({
                "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 1},
                "exercise_at_start": False,
                "training_paths": 2,
                "num_paths": count,
                "seed": str(seed),
                "antithetic": antithetic,
                "use_parallel": False,
                "basis_degree": 2,
                "rank_tolerance": 1e-10,
                "max_iterations": 100,
                "currency": "USD",
            })
            .price_american({
                "spot": spot,
                "strike": strike,
                "rate": rate,
                "dividend_yield": 0.0,
                "volatility": vol,
                "time_to_expiry": expiry,
                "option_type": "put",
            })
            .estimate
        )
        assert result.num_paths == count
        assert result.num_simulated_paths == 4096
        assert result.mean.amount == pytest.approx(expected, abs=1e-12)
        assert result.stderr == pytest.approx(stderr, abs=1e-12)
        results.append(result)
    # A result for this monotone put payoff, not a guarantee for all payoffs.
    assert results[0].stderr < results[1].stderr


def test_structured_note_redemption_profiles_through_supported_json_route() -> None:
    """Known fixings isolate the three redemption contracts from MC noise."""
    envelope = json.loads(_AUTOCALLABLE_EXAMPLE.read_text())
    spec = envelope["instrument"]["spec"]
    as_of = datetime.date(2026, 1, 1)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.0, "act_365f"))
    market.insert_price("SPX-SPOT", Money(100.0, "USD"))
    spec.update(
        observations=[
            {"date": "2025-12-30", "payment_date": "2026-01-02", "call": 3.0, "coupon": [0.0, 0.0]},
            {"date": "2025-12-31", "payment_date": "2026-01-02", "call": 3.0, "coupon": [0.0, 0.0]},
        ],
        expiry="2026-01-02",
        initial_level=100.0,
        notional={"amount": "1000", "currency": "USD"},
    )
    contracts = (
        {"capital_protection": {"floor": 1.0, "participation_rate": 1.0, "cap_level": 1.5}},
        {"participation": {"participation_rate": 0.5, "cap_level": 1.5}},
        {"knock_in_put": {"strike_ratio": 1.0, "final_barrier": 0.7}},
    )
    # USD term sheet examples in contract order. The 70% barrier is inclusive.
    for terminal, redemptions in (
        (50.0, (1000.0, 1000.0, 500.0)),
        (69.99999999999999, (1000.0, 1000.0, 699.9999999999999)),
        (70.0, (1000.0, 1000.0, 700.0)),
        (70.00000000000001, (1000.0, 1000.0, 1000.0)),
        (90.0, (1000.0, 1000.0, 1000.0)),
        (100.0, (1000.0, 1000.0, 1000.0)),
        (125.0, (1250.0, 1125.0, 1000.0)),
        (160.0, (1500.0, 1250.0, 1000.0)),
    ):
        spec["past_fixings"] = [["2025-12-30", 100.0], ["2025-12-31", terminal]]
        for payoff_type, expected_redemption in zip(contracts, redemptions, strict=True):
            spec["final_payoff_type"] = payoff_type
            result = price_instrument(envelope, market, as_of)
            assert result.price == pytest.approx(expected_redemption, abs=1e-10)

    # A prior knock-in with full spot recovery returns principal, not put intrinsic.
    spec["final_payoff_type"] = {"knock_in_put": {"strike_ratio": 1.0, "final_barrier": 0.7}}
    spec["past_fixings"] = [["2025-12-30", 50.0], ["2025-12-31", 100.0]]
    assert price_instrument(envelope, market, as_of).price == pytest.approx(1000.0)


def test_autocallable_future_coupon_rejects_discharge() -> None:
    """A protected note pays USD 1,020 at zero rates unless its terms contradict settlement."""
    as_of = datetime.date(2025, 1, 1)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.0, "act_365f"))
    market.insert_price("SPX-SPOT", Money(100.0, "USD"))
    envelope = json.loads(_AUTOCALLABLE_EXAMPLE.read_text())
    spec = envelope["instrument"]["spec"]
    spec.update(
        observations=[{"date": "2026-01-01", "payment_date": "2026-01-01", "call": None, "coupon": [0.0, 0.02]}],
        expiry="2026-01-01",
        initial_level=100.0,
        notional={"amount": "1000", "currency": "USD"},
        div_yield_id=None,
        instrument_pricing_overrides={
            "market_quotes": {"implied_volatility": 0.2},
            "model_config": {"mc_paths": 32, "mc_seed_scenario": "base"},
        },
        final_payoff_type={"capital_protection": {"floor": 1.0, "participation_rate": 0.0, "cap_level": 1.0}},
    )
    # Full principal protection, no participation and an unconditional 2% coupon.
    assert price_instrument(envelope, market, as_of).price == 1020.0
    spec["observations"][0]["coupon_status"] = "discharged"
    with pytest.raises(RuntimeError, match="future cash due 2026-01-01 cannot be discharged at 2025-01-01"):
        price_instrument(envelope, market, as_of)


def test_nested_barrier_monitoring_prices() -> None:
    """Price quarterly, monthly, daily and continuous monitoring with the real contract."""
    case = json.loads((Path(__file__).parents[1] / "data/analyst_barrier.json").read_text())
    market = MarketContext.from_json(json.dumps(case["market"]))
    as_of = datetime.date.fromisoformat(case["as_of"])
    envelope = case["instrument"]
    spec = envelope["instrument"]["spec"]
    prices = []
    for schedule in case["schedules"]:
        spec["monitoring"] = {"type": "discrete", "observation_dates": schedule["dates"]}
        actual = price_instrument(envelope, market, as_of, "monte_carlo_gbm")
        assert actual.price == pytest.approx(schedule["price"], abs=1e-10)
        prices.append(actual.price)

    spec["monitoring"] = {"type": "continuous"}
    spec["monitoring_start_date"] = case["as_of"]
    analytical = price_instrument(envelope, market, as_of, "barrier_bs_continuous")
    assert analytical.price == pytest.approx(1.1760653996503567, abs=1e-10)
    continuous = barrier_option_price(
        {
            "spot": 100,
            "strike": 100,
            "rate": 0.05,
            "dividend_yield": 0.0,
            "volatility": 0.2,
            "time_to_expiry": 1.0,
            "option_type": "call",
        },
        120,
        "up",
        "out",
    )
    assert continuous == pytest.approx(1.1760653996503567, abs=1e-10)
    assert prices[0] > prices[1] > prices[2] > continuous


def test_asian_exact_one_fixing_and_geometric_benchmark() -> None:
    """One terminal fixing reduces to Black–Scholes under either averaging law."""
    call = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    assert bs_price(call) == pytest.approx(10.450583572185565, abs=1e-12)
    # Monthly forwards and payment discount factor from the continuous 5% curve.
    projected_fixings = [
        {"time": 0.08333333333333333, "forward": 100.41753592911185},
        {"time": 0.16666666666666666, "forward": 100.8368152207447},
        {"time": 0.25, "forward": 101.25784515406345},
        {"time": 0.3333333333333333, "forward": 101.68063303862608},
        {"time": 0.4166666666666667, "forward": 102.10518621451075},
        {"time": 0.5, "forward": 102.53151205244289},
        {"time": 0.5833333333333334, "forward": 102.95961795392347},
        {"time": 0.6666666666666666, "forward": 103.38951135135741},
        {"time": 0.75, "forward": 103.8211997081825},
        {"time": 0.8333333333333334, "forward": 104.25469051899914},
        {"time": 0.9166666666666666, "forward": 104.68999130970033},
        {"time": 1.0, "forward": 105.12710963760242},
    ]
    asian_call = {
        "strike": 100.0,
        "option_type": "call",
        "volatility": 0.2,
        "payment_time": 1.0,
        "payment_df": 0.951229424500714,
        "observed_fixings": [],
    }
    for convention in ("arithmetic", "geometric"):
        actual = asian_option_price({
            **asian_call,
            "averaging": convention,
            "projected_fixings": projected_fixings[-1:],
        })
        assert actual == pytest.approx(10.450583572185565, abs=1e-12)
    time_grid = {"type": "uniform", "expiry": 1.0, "num_steps": 1}
    european = EuropeanPricer(4096, 17, False, False).price_gbm(call, time_grid, currency="USD").estimate
    asian = (
        PathDependentPricer(4096, 17, False, False)
        .price_asian(
            call,
            {
                "time_grid": time_grid,
                "averaging": "arithmetic",
                "fixings": [{"step": 1, "multiplier": 1.0}],
                "history": [],
            },
            currency="USD",
        )
        .estimate
    )
    for estimate in (asian, european):
        assert estimate.mean.amount == pytest.approx(10.24827093886066, abs=1e-12)
        assert estimate.stderr == pytest.approx(0.23097711330502171, abs=1e-12)

    # Closed form using the lognormal law of the twelve-fixing geometric mean.
    exact = asian_option_price({**asian_call, "averaging": "geometric", "projected_fixings": projected_fixings})
    assert exact == pytest.approx(5.9402002216334795, abs=1e-12)
    captured = []
    for averaging, expected, stderr in (
        ("arithmetic", 5.992498065614443, 0.12757914297469303),
        ("geometric", 5.784932565185743, 0.12381280196257571),
    ):
        result = PathDependentPricer(4096, 17, False, False).price_asian(
            call,
            {
                "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
                "averaging": averaging,
                "fixings": [{"step": step, "multiplier": 1.0} for step in range(1, 13)],
                "history": [],
            },
            capture={"mode": "all"},
            currency="USD",
        )
        assert result.estimate.mean.amount == pytest.approx(expected, abs=1e-12)
        assert result.estimate.stderr == pytest.approx(stderr, abs=1e-12)
        captured.append(result.capture.paths.outcomes_table().to_pandas())
    assert captured[0].path_id.equals(captured[1].path_id)
    assert (captured[0].pv >= captured[1].pv).all()


def test_lsmc_holdout_stream_is_independent_and_replayable() -> None:
    """Two-pass pricing rejects reuse of training shocks and replays held-out runs."""
    put = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.3,
        "time_to_expiry": 1.0,
        "option_type": "put",
    }
    pricer = LsmcPricer({
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 20},
        "exercise_at_start": True,
        "training_paths": 2048,
        "num_paths": 2048,
        "seed": "17",
        "antithetic": True,
        "use_parallel": False,
        "basis_degree": 3,
        "rank_tolerance": 1e-10,
        "max_iterations": 100,
        "currency": "USD",
    })
    for flag in (True, np.bool_(False)):
        with pytest.raises(TypeError, match="integer"):
            pricer.price_american_unbiased(put, pricing_start=flag)
    with pytest.raises(ValueError, match="pricing_start"):
        pricer.price_american_unbiased(put, pricing_start=17)
    result = pricer.price_american_unbiased(put, pricing_start=4096)
    assert result.training_groups == 2048
    assert result.training_simulated_paths == 4096
    assert result.pricing_start == 4096
    # Offline NumPy cubic least squares on 2,048 seed-17 pairs and three
    # disjoint evaluation blocks. Tolerances allow binary64 solver and sum order.
    first_block = pricer.price_american(put)
    assert first_block.pricing_start == 2048
    assert first_block.estimate.mean.amount == pytest.approx(9.79244072496168, abs=1e-11)
    assert first_block.estimate.stderr == pytest.approx(0.091834531607196, abs=1e-12)
    first = result.estimate
    observed = pricer.price_american_unbiased(
        put, pricing_start=4096, capture={"mode": "sample", "count": 128, "seed": "19"}
    )
    second = observed.estimate
    assert result.capture is None
    assert observed.capture.error is None
    assert observed.pricing_start == result.pricing_start
    assert [point.to_json() for point in observed.exercise_boundary] == [
        point.to_json() for point in result.exercise_boundary
    ]
    paths = observed.capture.paths
    assert paths.num_paths_total == first.num_simulated_paths
    mask = paths.mask()
    assert mask.shape == (128, 21)
    assert mask[:, 0].all()
    assert not mask[:, -1].all()
    assert np.array_equal(~mask, np.isnan(paths.to_numpy()[:, :, 0]))
    decisions = paths.events_table().to_pandas()
    assert set(decisions.kind) == {"exercise", "continue", "settlement"}
    exercise = decisions[decisions.kind == "exercise"]
    assert (exercise.exercise > exercise.continuation).all()
    assert paths.cashflows_table().num_rows == 128
    assert type(observed).from_json(observed.to_json()).capture.paths.to_json() == paths.to_json()
    assert first.mean.amount == second.mean.amount
    assert first.stderr == second.stderr
    assert first.num_paths == 2048
    assert first.num_simulated_paths == 4096
    points = result.exercise_boundary
    assert type(result).from_json(result.to_json()).to_json() == result.to_json()
    point = points[0]
    assert not point.continue_only
    # First exercise observation in the independent seed-17 training replay.
    assert point.itm_groups == point.itm_paths == 2039
    assert result.basis_degree == 3
    assert len(point.column_scales) == len(point.continuation_coeffs) == 4
    assert point.rank_ratio is not None
    assert point.rank_ratio > result.rank_tolerance
    assert type(point).from_json(point.to_json()).to_json() == point.to_json()
    malformed = json.loads(result.to_json())
    invalid_point = malformed["exercise_boundary"][0]
    invalid_point["continuation_coeffs"] = []
    with pytest.raises(ValueError, match="LSMC"):
        type(point).from_json(json.dumps(invalid_point))
    with pytest.raises(ValueError, match="LSMC"):
        type(result).from_json(json.dumps(malformed))
    malformed = json.loads(result.to_json())
    malformed["exercise_boundary"][0]["rank_ratio"] = result.rank_tolerance
    with pytest.raises(ValueError, match="LSMC"):
        type(result).from_json(json.dumps(malformed))
    for key, value in (("std_dev", 0.0), ("stderr", 1e-200)):
        malformed = json.loads(result.to_json())
        malformed["estimate"][key] = value
        with pytest.raises(ValueError, match="standard error"):
            type(result).from_json(json.dumps(malformed))
    assert [point.step for point in points] == list(range(1, 20))
    assert all(point.itm_paths >= point.exercised_paths for point in points)
    assert all(point.critical_spot is None or 0 < point.critical_spot < put["strike"] for point in points)
    # The independent pricing sample cannot alter the training diagnostics.
    final_block = pricer.price_american_unbiased(put, pricing_start=8192)
    assert [point.critical_spot for point in final_block.exercise_boundary] == [point.critical_spot for point in points]
    assert final_block.estimate.mean.amount == pytest.approx(9.69557811719017, abs=1e-11)
    assert final_block.estimate.stderr == pytest.approx(0.09515993335644418, abs=1e-12)
    for estimate in (first, second):
        assert estimate.mean.amount == pytest.approx(9.865486113706849, abs=1e-11)
        assert estimate.stderr == pytest.approx(0.09401850834420417, abs=1e-12)

    deterministic = pricer.price_american({**put, "volatility": 0.0, "rate": 0.0, "spot": 80.0})
    assert deterministic.deterministic_step == 20
    assert not deterministic.exercised_at_start
    assert deterministic.training_groups == deterministic.estimate.num_paths == 0
    assert deterministic.pricing_start is None
    assert deterministic.estimate.stderr is None
    assert deterministic.estimate.mean.amount == 20
    restored = type(deterministic).from_json(deterministic.to_json())
    assert restored.deterministic_step == 20


def test_lsmc_settings_need_only_the_contract_terms() -> None:
    contract = {
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 50},
        "exercise_at_start": True,
        "currency": "USD",
    }
    pricer = LsmcPricer(contract)
    assert (pricer.training_paths, pricer.num_paths, pricer.seed) == (20_000, 20_000, 42)
    assert (pricer.antithetic, pricer.use_parallel, pricer.basis_degree) == (True, True, 3)
    for term in contract:
        with pytest.raises(ValueError, match=term):
            LsmcPricer({key: value for key, value in contract.items() if key != term})
