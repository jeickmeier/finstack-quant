"""Executable financial checks behind analyst lessons 2.6 through 2.8.

Exact checks cover deterministic replay and payoff identities. Comparisons with
analytical expectations use four sample standard errors, not rounded prices or
an assumption that a particular realization's pricing error decreases.
"""

import datetime
import json
import math
from pathlib import Path
import statistics

import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.models import asian_option_price, barrier_option_price, bs_price
from finstack_quant.models.monte_carlo import (
    EuropeanPricer,
    LsmcPricer,
    PathDependentPricer,
    simulate_paths,
)
from finstack_quant.valuations.instruments import price_instrument


def _gbm_spot_paths(num_steps: int, num_paths: int, seed: int) -> np.ndarray:
    """Exact GBM spot paths (S0=100, r=5%, q=0, vol=20%, T=1) as a paths-by-times array."""
    summary = simulate_paths({
        "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
        "initial_state": [100.0],
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": num_steps},
        "num_paths": num_paths,
        "seed": str(seed),
    })
    return np.asarray(summary.values).reshape(summary.num_simulated_paths, len(summary.times))


def test_european_serial_parallel_and_seed_replay_are_identical() -> None:
    """Both runtime paths return the same estimate, interval, and sample counts."""
    estimates = [
        EuropeanPricer(num_paths=4096, seed=17, use_parallel=parallel).price_gbm(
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
        )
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
    assert (
        abs(
            estimates[0].mean.amount
            - bs_price({
                "spot": 100,
                "strike": 100,
                "rate": 0.05,
                "dividend_yield": 0,
                "volatility": 0.2,
                "time_to_expiry": 1,
                "option_type": "call",
            })
        )
        < 4 * estimates[0].stderr
    )


def test_maturity_only_lsmc_counts_pairs_and_uses_pair_mean_standard_error() -> None:
    """N paired estimators and 2N plain estimators have the same path budget."""
    pairs = 2048
    seed = 17
    spot, strike, rate, vol, expiry = 100.0, 100.0, 0.05, 0.2, 1.0
    terminals = _gbm_spot_paths(1, 2 * pairs, seed)[:, -1].tolist()
    discount = math.exp(-rate * expiry)
    plain_payoffs = [discount * max(strike - terminal, 0.0) for terminal in terminals]
    reflection_product = (spot * math.exp((rate - 0.5 * vol**2) * expiry)) ** 2
    paired_payoffs = [
        0.5 * (plain_payoffs[index] + discount * max(strike - reflection_product / terminal, 0.0))
        for index, terminal in enumerate(terminals[:pairs])
    ]
    results = []
    for antithetic, count, payoffs in ((True, pairs, paired_payoffs), (False, 2 * pairs, plain_payoffs)):
        result = (
            LsmcPricer(num_paths=count, seed=seed, use_parallel=False, num_steps=1, antithetic=antithetic)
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
        assert result.num_simulated_paths == 2 * pairs
        assert result.mean.amount == pytest.approx(statistics.mean(payoffs), abs=1e-12)
        assert result.stderr == pytest.approx(statistics.stdev(payoffs) / math.sqrt(count), abs=1e-12)
        results.append(result)
    # A result for this monotone put payoff, not a guarantee for all payoffs.
    assert results[0].stderr < results[1].stderr


def test_structured_note_redemption_profiles_through_supported_json_route() -> None:
    """Known fixings isolate the three redemption contracts from MC noise."""
    example = (
        Path(__file__).resolve().parents[3]
        / "finstack-quant/valuations/tests/instruments/json_examples/autocallable.json"
    )
    envelope = json.loads(example.read_text())
    spec = envelope["instrument"]["spec"]
    as_of = datetime.date(2026, 1, 1)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.0, "act_365f"))
    market.insert_price("SPX-SPOT", Money(100.0, "USD"))
    spec.update(
        observation_dates=["2025-12-30", "2025-12-31"],
        payment_dates=["2026-01-02", "2026-01-02"],
        expiry="2026-01-02",
        initial_level=100.0,
        autocall_barriers=[3.0, 3.0],
        coupon_barriers=[0.0, 0.0],
        coupons=[0.0, 0.0],
        final_barrier=0.7,
        cap_level=1.5,
        notional={"amount": "1000", "currency": "USD"},
    )
    for terminal in (50.0, 70.0, 90.0, 100.0, 125.0, 160.0):
        spec["past_fixings"] = [["2025-12-30", 100.0], ["2025-12-31", terminal]]
        ratio = terminal / 100.0
        contracts = (
            ({"capital_protection": {"floor": 1.0, "participation_rate": 1.0}}, max(1.0, min(ratio, 1.5))),
            ({"participation": {"participation_rate": 0.5}}, 1.0 + 0.5 * max(min(ratio, 1.5) - 1.0, 0.0)),
            ({"knock_in_put": {"strike_ratio": 1.0}}, ratio if ratio <= 0.7 else 1.0),
        )
        for payoff_type, expected_redemption in contracts:
            spec["final_payoff_type"] = payoff_type
            result = price_instrument(envelope, market, as_of)
            assert result.price == pytest.approx(1000.0 * expected_redemption, abs=1e-10)

    # A prior knock-in with full spot recovery returns principal, not put intrinsic.
    spec["final_payoff_type"] = {"knock_in_put": {"strike_ratio": 1.0}}
    spec["past_fixings"] = [["2025-12-30", 50.0], ["2025-12-31", 100.0]]
    assert price_instrument(envelope, market, as_of).price == pytest.approx(1000.0)


def test_nested_barrier_monitoring_on_identical_paths_has_pathwise_order() -> None:
    """Quarterly, monthly, daily monitoring reuse one captured fine path set."""
    paths = _gbm_spot_paths(252, 4096, 17)
    terminal_payoff = math.exp(-0.05) * np.maximum(paths[:, -1] - 100.0, 0.0)
    monitored = [
        terminal_payoff * (np.max(paths[:, :: 252 // observations], axis=1) < 120.0) for observations in (4, 12, 252)
    ]
    assert np.all(monitored[0] >= monitored[1])
    assert np.all(monitored[1] >= monitored[2])
    assert monitored[0].mean() > monitored[2].mean()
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
    assert (
        0
        < continuous
        < bs_price({
            "spot": 100,
            "strike": 100,
            "rate": 0.05,
            "dividend_yield": 0.0,
            "volatility": 0.2,
            "time_to_expiry": 1.0,
            "option_type": "call",
        })
    )
    fine_se = monitored[-1].std(ddof=1) / math.sqrt(len(paths))
    # Continuous <= discrete is an expectation ordering; allow sampling error.
    assert monitored[-1].mean() + 4 * fine_se >= continuous


def test_asian_exact_one_fixing_and_geometric_benchmark() -> None:
    """Arithmetic TW is approximate; one terminal fixing reduces exactly to BS."""
    call = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    vanilla = bs_price(call)
    for convention in ("arithmetic", "geometric"):
        assert asian_option_price(call, 1, convention) == pytest.approx(vanilla, abs=1e-12)
    time_grid = {"type": "uniform", "expiry": 1.0, "num_steps": 1}
    european = EuropeanPricer(4096, 17, False).price_gbm(call, time_grid)
    asian = PathDependentPricer(4096, 17, False, False).price_asian(
        call,
        {
            "time_grid": time_grid,
            "averaging": "arithmetic",
            "fixings": [{"step": 1, "multiplier": 1.0}],
            "history": [],
        },
    )
    # The two payoff reducers sum in different orders, so their sample mean and
    # variance may differ by a few ulps; Money keeps each mean's shortest
    # round-trip text instead of rounding both to 15 significant digits.
    assert asian.mean.amount == pytest.approx(european.mean.amount, abs=1e-14)
    assert asian.stderr == pytest.approx(european.stderr, abs=1e-14)

    paths = _gbm_spot_paths(12, 4096, 17)
    fixings = paths[:, 1:]  # Observations at T/12, ..., T; the initial spot is excluded.
    arithmetic = math.exp(-0.05) * np.maximum(fixings.mean(axis=1) - 100, 0)
    geometric = math.exp(-0.05) * np.maximum(np.exp(np.log(fixings).mean(axis=1)) - 100, 0)
    assert np.all(arithmetic + 1e-12 >= geometric)
    exact_geometric = asian_option_price(call, 12, "geometric")
    geometric_se = geometric.std(ddof=1) / math.sqrt(len(paths))
    assert abs(geometric.mean() - exact_geometric) < 4 * geometric_se


def test_lsmc_holdout_seed_is_independent_and_replayable() -> None:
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
    pricer = LsmcPricer(2048, 17, False, 20, "polynomial", 3, True)
    with pytest.raises(ValueError, match="pricing_seed"):
        pricer.price_american_unbiased(put, pricing_seed=17)
    result = pricer.price_american_unbiased(put, pricing_seed=1017)
    first = result.estimate
    second = pricer.price_american_unbiased(put, pricing_seed=1017).estimate
    assert first.mean.amount == second.mean.amount
    assert first.stderr == second.stderr
    assert first.num_paths == 2048
    assert first.num_simulated_paths == 4096
    points = result.exercise_boundary
    assert type(result).from_json(result.to_json()).to_json() == result.to_json()
    point = points[0]
    assert type(point).from_json(point.to_json()).to_json() == point.to_json()
    assert [point.step for point in points] == list(range(1, 20))
    assert all(point.itm_paths >= point.exercised_paths for point in points)
    assert all(point.critical_spot is None or 0 < point.critical_spot < put["strike"] for point in points)
    # The independent pricing sample cannot alter the training diagnostics.
    same_policy = pricer.price_american_unbiased(put, pricing_seed=2017).exercise_boundary
    assert [point.critical_spot for point in same_policy] == [point.critical_spot for point in points]
    assert 0 < first.mean.amount < 100
    assert math.isfinite(first.stderr)
    assert first.stderr > 0
    # No requirement that a fitted policy's finite-sample price exceeds BS,
    # or that a held-out realization is below its in-sample realization.
