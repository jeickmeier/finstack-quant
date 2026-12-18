"""Host regressions for structural credit, recovery, and retained MC workloads."""

from __future__ import annotations

import pytest

from finstack_quant.models.correlation import RecoverySpec
from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
from finstack_quant.models.monte_carlo import LsmcPricer, simulate_paths


def test_high_intensity_zero_size_jumps_preserve_gbm_default_probability() -> None:
    diffusion = MertonModel(100.0, 0.20, 80.0, 0.05)
    jumps = MertonModel(
        100.0,
        0.20,
        80.0,
        0.05,
        0.0,
        MertonBarrierType.terminal(),
        AssetDynamics.jump_diffusion(746.0, 0.0, 0.0),
    )

    # Gaussian terminal default probability at the stated 80% debt barrier.
    expected = 0.10280707440266675
    assert diffusion.default_probability(1.0) == pytest.approx(expected, abs=1e-11)
    assert jumps.default_probability(1.0) == pytest.approx(expected, abs=1e-11)


def test_conditional_lgd_keeps_positive_logistic_tail() -> None:
    recovery = RecoverySpec.market_correlated(0.5, 0.25, 1.0).build()
    assert recovery.conditional_lgd(40.0) == pytest.approx(4.248354255291589e-18, rel=1e-14, abs=0.0)


@pytest.mark.parametrize(("mean", "lgd"), [(0.01, 0.99), (0.99, 0.01)])
def test_zero_volatility_recovery_preserves_extreme_location(mean: float, lgd: float) -> None:
    spec = RecoverySpec.market_correlated(mean, 0.0, 0.0)
    recovery = spec.build()

    assert not hasattr(spec, "expected_recovery")
    assert recovery.expected_recovery == pytest.approx(mean, abs=1e-14)
    for factor in [-6.0, 0.0, 6.0]:
        assert recovery.conditional_recovery(factor) == pytest.approx(mean, abs=1e-14)
        assert recovery.conditional_lgd(factor) == pytest.approx(lgd, abs=1e-14)


@pytest.mark.parametrize(("mean", "expected"), [(0.01, 0.4279876161844263), (0.99, 0.5720123838154901)])
def test_recovery_expectation_resolves_steep_near_boundary_curve(mean: float, expected: float) -> None:
    recovery = RecoverySpec.market_correlated(mean, 0.25, 0.4).build()
    assert recovery.expected_recovery == pytest.approx(expected, abs=1e-10)


@pytest.mark.parametrize(
    ("num_paths", "num_steps"),
    [(10_000_001, 1), (1, 100_001)],
)
def test_lsmc_constructor_rejects_oversized_workload(num_paths: int, num_steps: int) -> None:
    with pytest.raises(ValueError, match="LSMC"):
        LsmcPricer({
            "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": num_steps},
            "exercise_at_start": True,
            "training_paths": 2,
            "num_paths": num_paths,
            "seed": "42",
            "antithetic": True,
            "use_parallel": False,
            "basis_degree": 2,
            "rank_tolerance": 1e-10,
            "max_iterations": 100,
            "currency": "USD",
        })


def test_path_simulation_rejects_oversized_output_before_grid_allocation() -> None:
    with pytest.raises(ValueError, match="exceed"):
        simulate_paths({
            "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.20},
            "initial_state": [100.0],
            "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 64_000_000},
            "num_paths": 1,
            "seed": "42",
        })


def test_workout_replay_validates_costs_and_collateral() -> None:
    import json

    from finstack_quant.models.credit.lgd import CollateralPiece, WorkoutCosts, WorkoutLgd

    with pytest.raises(ValueError, match="WorkoutCosts JSON"):
        WorkoutCosts.from_json('{"direct_cost_rate":-1.0,"indirect_cost_rate":0.0}')
    with pytest.raises(ValueError, match="CollateralPiece JSON"):
        CollateralPiece.from_json('{"collateral_type":"cash","book_value":100.0,"haircut":1.1}')
    model = WorkoutLgd.builder().build()
    wire = json.loads(model.to_json())
    wire["costs"]["direct_cost_rate"] = -1.0
    with pytest.raises(ValueError, match="WorkoutLgd JSON"):
        WorkoutLgd.from_json(json.dumps(wire))


def test_migration_rejects_reshaped_nested_matrix() -> None:
    from finstack_quant.models.credit.migration import RatingScale, TransitionMatrix

    scale = RatingScale.custom(["A", "D"])
    with pytest.raises(ValueError, match="rows"):
        TransitionMatrix(scale, [[0.9, 0.1, 0.0, 1.0]], 1.0)
    assert TransitionMatrix(scale, [0.9, 0.1, 0.0, 1.0], 1.0).to_rows() == [
        [0.9, 0.1],
        [0.0, 1.0],
    ]


@pytest.mark.parametrize("volatilities", [[0.2], [0.2, -0.1], [0.2, float("nan")]])
def test_uncorrelated_factors_validate_volatilities(volatilities: list[float]) -> None:
    from finstack_quant.models.correlation import LatentMultiFactor

    with pytest.raises(ValueError, match=r"(?i)volatil"):
        LatentMultiFactor.uncorrelated(2, volatilities)


def test_canonical_recovery_sample_mean_and_invalid_factors() -> None:
    model = RecoverySpec.market_correlated(0.4, 0.25, 0.4).build()
    assert model.sample_recovery(0.0, 0.0) == 0.4
    assert model.has_idiosyncratic_dispersion
    assert model.expected_recovery == pytest.approx(0.41793410996246017, abs=1e-11)
    assert model.conditional_recovery(0.0) != pytest.approx(0.4, abs=1e-3)
    # Logistic recovery references for 40% location, 25% dispersion and
    # systematic loading 0.4, evaluated offline for explicit factor shocks.
    for z, e, expected in [
        (-2.0, 1.0, 0.4294500774294832),
        (0.0, -1.0, 0.20421293782795824),
        (2.0, -0.5, 0.4876316712460496),
    ]:
        assert model.sample_recovery(z, e) == pytest.approx(expected, abs=1e-14)
    for spec in [RecoverySpec.constant(0.4), RecoverySpec.market_correlated(0.4, 0.25, 0.4)]:
        model = spec.build()
        for bad in [float("nan"), float("inf"), -float("inf")]:
            with pytest.raises(ValueError, match="finite"):
                model.conditional_recovery(bad)
            with pytest.raises(ValueError, match="finite"):
                model.sample_recovery(0.0, bad)


@pytest.mark.parametrize(("intensity", "mark"), [(0.0, 1000.0), (1e100, 0.0)])
def test_inactive_jumps_preserve_seeded_paths(intensity: float, mark: float) -> None:
    diffusion = MertonModel(100.0, 0.20, 80.0, 0.05)
    jumps = MertonModel(
        100.0, 0.20, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.jump_diffusion(intensity, mark, 0.0)
    )
    assert jumps.default_probability(1.0) == diffusion.default_probability(1.0)
    for paired in (False, True):
        assert (
            jumps.simulate_paths(4, 8, 1.0, 42, paired).to_json()
            == diffusion.simulate_paths(4, 8, 1.0, 42, paired).to_json()
        )


def test_merton_rejects_indistinguishable_time_knots() -> None:
    with pytest.raises(ValueError, match="time grid"):
        MertonModel(100.0, 0.2, 80.0, 0.04).simulate_paths(1, 4, 1.5e-323, 1, False)


def test_unrepresentable_jump_compensation_fails_for_paths_and_probabilities() -> None:
    jumps = MertonModel(
        100.0, 0.20, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.jump_diffusion(1.0, 1000.0, 0.0)
    )
    with pytest.raises(ValueError, match="drift"):
        jumps.simulate_paths(2, 8, 1.0, 42, True)
    with pytest.raises(ValueError, match="drift"):
        jumps.default_probability(1.0)
    with pytest.raises(ValueError, match="drift"):
        jumps.distance_to_default(1.0)


def test_exposure_amounts_and_ratios_fail_independently() -> None:
    from finstack_quant.models.credit.lgd import EadCalculator

    large = EadCalculator.from_json(EadCalculator(1e308, 1e308, 1.0).to_json())
    assert large.utilization == 0.5
    with pytest.raises(ValueError, match="finite"):
        _ = large.total_commitment
    with pytest.raises(ValueError, match="finite"):
        _ = large.ead
    empty = EadCalculator(0.0, 0.0, 0.0)
    assert empty.ead == 0.0
    assert empty.utilization is None
    assert empty.leq_from_observed_ead(0.0) is None
    with pytest.raises(ValueError, match="observed_ead"):
        empty.leq_from_observed_ead(-1.0)


def test_resolved_holder_exchange_enforces_exact_hurdle_and_checked_restore() -> None:
    from datetime import date
    from decimal import Decimal
    import json

    from finstack_quant.core.money import Money
    from finstack_quant.models.credit import liability_management as lm

    terms = lm.ExchangeOffer(
        position_id="loan-42",
        valuation_date=date(2026, 3, 31),
        exchange_type="discount",
        holdout_pv=Money(60, "USD"),
        replacement_claims_pv=Money(75, "USD"),
        tender_cash_pv=Money.from_decimal(Decimal("2.00000000000000000001"), "USD"),
        equity_pv=Money(3, "USD"),
        minimum_gain=Money(20, "USD"),
        old_par=Money(50, "USD"),
    )
    assert terms.valuation_date == date(2026, 3, 31)
    result = lm.analyze_exchange_offer(terms)
    assert result.offer == terms
    assert result.clears_hurdle
    assert result.pv_gain.amount_decimal == Decimal("20.00000000000000000001")
    assert result.tender_pv_per_old_par == 1.6
    wire = json.loads(terms.to_json())
    assert lm.analyze_exchange_offer(wire) == result
    assert lm.ExchangeOfferAnalysis.from_json(result.to_json()) == result
    for invalid in [
        {"old_pv": 60},
        {"minimum_gain": {"currency": "EUR", "amount": "20"}},
        {"old_par": {"currency": "USD", "amount": "0"}},
        {"equity_pv": {"currency": "USD", "amount": "79228162514264337593543950335"}},
    ]:
        with pytest.raises(ValueError, match=r"(?i)exchange|currency|old_par|overflow|field"):
            lm.analyze_exchange_offer({**wire, **invalid})
        with pytest.raises(ValueError, match=r"(?i)exchange|currency|old_par|overflow|field"):
            lm.ExchangeOffer.from_json(json.dumps({**wire, **invalid}))
