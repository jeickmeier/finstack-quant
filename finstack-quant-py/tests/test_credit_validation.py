"""Credit APIs reject non-finite inputs without panicking."""

import json
import pickle

import pytest

from finstack_quant.models import credit
from tests.models.credit_snapshots import FACTOR_TABLE


@pytest.mark.parametrize("invalid", [float("nan"), float("inf"), -float("inf")])
def test_credit_non_finite_inputs_raise_value_error(invalid: float) -> None:
    with pytest.raises(ValueError, match=r"(?i)quantile.*finite"):
        credit.lgd.BetaRecovery(0.4, 0.2).quantile(invalid)
    with pytest.raises(ValueError, match=r"(?i)WARF.*range"):
        credit.RatingFactorTable.from_json(FACTOR_TABLE).rating_from_warf(invalid)
    with pytest.raises(ValueError, match=r"(?i)non-finite"):
        credit.pd.ttc_to_pit(0.02, 0.2, invalid)
    with pytest.raises(ValueError, match=r"(?i)non-finite"):
        credit.pd.pit_to_ttc(0.02, 0.2, invalid)


def test_recovery_sampling_extreme_concentration() -> None:
    with pytest.raises(ValueError, match="finite, positive Beta shapes"):
        credit.lgd.BetaRecovery(0.5, 1e-300)
    recovery = credit.lgd.BetaRecovery(0.5, 3e-155)
    assert recovery.sample_seeded(4, 173, 0) == [0.5] * 4


def test_beta_recovery_quantile_includes_only_exact_endpoints() -> None:
    # Beta(2,3) 10th percentile from 100-digit Decimal inversion of its polynomial CDF.
    recovery = credit.lgd.BetaRecovery(0.4, 0.2)
    assert recovery.quantile(0.0) == 0.0
    assert recovery.quantile(1.0) == 1.0
    assert recovery.quantile(0.1) == pytest.approx(0.14255931671003072, abs=1e-12)
    # For the arcsine law near one, no binary64 cell meets the log-tail bound.
    arcsine = credit.lgd.BetaRecovery(0.5, 0.3535533905932738)
    with pytest.raises(RuntimeError, match="log-tail residual"):
        arcsine.quantile(0.999999)


def test_unresolved_recovery_boost_raises_computation_error() -> None:
    # Core's PCG64 seed 42 fixture has cancelling Gamma augmentation terms.
    recovery = credit.lgd.BetaRecovery(0.5425347572686392, 0.49818750930106787)
    with pytest.raises(RuntimeError, match="boost cancellation"):
        recovery.sample_seeded(4, 42, 0)


def test_lgd_typed_surface() -> None:
    stats = credit.lgd.seniority_recovery_stats("senior_secured", "illustrative_recovery_a_v1")
    assert isinstance(stats, credit.lgd.BetaRecovery)
    assert stats.mean == pytest.approx(0.52)
    # Scenario A senior secured moments imply Beta(1.556672, 1.436928).
    # The median comes from independent quadrature of that beta density.
    assert stats.std_dev == pytest.approx(0.25)
    assert stats.mean_lgd == pytest.approx(0.48)
    assert credit.lgd.BetaRecovery.from_json(stats.to_json()).alpha == pytest.approx(1.556672)
    assert pickle.loads(pickle.dumps(stats)).beta_param == pytest.approx(1.436928)  # noqa: S301 - trusted in-process round trip
    explicit = credit.lgd.BetaRecovery(0.52, 0.25)
    assert stats.sample_seeded(3, 42, 0) == explicit.sample_seeded(3, 42, 0)
    assert stats.quantile(0.5) == pytest.approx(0.5249681074088641, abs=1e-10)
    assert explicit.quantile(0.5) == pytest.approx(0.5249681074088641, abs=1e-10)

    wire = {
        "collateral": [{"id": 1, "collateral_type": "real_estate", "book_value": 80.0, "haircut": 0.30}],
        "costs": {"direct_cost_rate": 0.05, "indirect_cost_rate": 0.03},
        "workout_years": 2.0,
        "discount_rate": 0.05,
    }
    model = (
        credit.lgd.WorkoutLgd
        .builder()
        .collateral(credit.lgd.CollateralPiece(1, "real_estate", 80.0, 0.30))
        .workout_years(2.0)
        .discount_rate(0.05)
        .costs(credit.lgd.WorkoutCosts(0.05, 0.03))
        .build()
    )
    assert model.collateral[0].liquidation_value == pytest.approx(56.0)
    # 56 collateral proceeds less 8 costs, collected in two years at 5% annual discount.
    for workout in (
        credit.lgd.WorkoutLgd.from_json(json.dumps(wire)),
        model,
        credit.lgd.WorkoutLgd.from_json(model.to_json()),
    ):
        result = workout.evaluate(100.0)
        assert isinstance(result, credit.lgd.WorkoutLgdResult)
        assert result.net_recovery == pytest.approx(43.537414965986394, abs=1e-12)
        assert result.lgd == pytest.approx(0.564625850340136, abs=1e-12)
        assert result.recovery_rate == pytest.approx(0.43537414965986395, abs=1e-12)
    with pytest.raises(ValueError, match="unknown variant `real-estate`"):
        credit.lgd.CollateralPiece(1, "real-estate", 1.0, 0.0)

    floor = credit.lgd.DownturnLgd.add_on_and_floor(0.05, 0.25)
    assert floor.method == "add_on_and_floor"
    assert floor.adjust(0.10) == pytest.approx(0.25)
    assert credit.lgd.DownturnLgd.add_on_and_floor(0.05, 0.25).method == "add_on_and_floor"
    assert pickle.loads(pickle.dumps(floor)).adjust(0.10) == pytest.approx(0.25)  # noqa: S301 - trusted in-process round trip

    revolver = credit.lgd.EadCalculator(60.0, 40.0, 0.40)
    assert revolver.ead == pytest.approx(76.0)
    assert revolver.utilization == pytest.approx(0.6)
    assert revolver.leq_from_observed_ead(80.0) == pytest.approx(0.5)
    assert credit.lgd.EadCalculator.term_loan(100.0).leq_from_observed_ead(100.0) is None


def test_structural_spec_constructors_and_equality() -> None:
    inverse = credit.DynamicRecoverySpec.inverse_linear(0.4, 100.0)
    assert inverse.kind == "inverse_linear"
    assert inverse.recovery_at_notional(200.0) == pytest.approx(0.2)
    assert credit.DynamicRecoverySpec.floored_inverse(0.4, 100.0, 0.3).recovery_at_notional(400.0) == pytest.approx(0.3)
    assert credit.DynamicRecoverySpec.linear_decline(0.4, 100.0, 0.1, 0.2).kind == "linear_decline"
    assert credit.DynamicRecoverySpec.inverse_power(0.4, 100.0, 1.0) != inverse
    constant, same_constant = credit.DynamicRecoverySpec.constant(0.4), credit.DynamicRecoverySpec.constant(0.4)
    assert constant == same_constant

    tabular = credit.EndogenousHazardSpec.tabular([2.0, 6.0], [0.01, 0.05])
    assert tabular.kind == "tabular"
    assert tabular.hazard_at_leverage(4.0) == pytest.approx(0.03)
    assert credit.EndogenousHazardSpec.exponential(0.02, 4.0, 0.5).hazard_at_leverage(4.0) == pytest.approx(0.02)

    def state(value: float) -> credit.CreditState:
        return credit.CreditState({"type": "feature", "variable": "leverage", "basis": "debt / assets", "value": value})

    rule = credit.ToggleExerciseModel.stochastic("leverage", 100.0, 0.0)
    assert rule.kind == "stochastic"
    assert rule.should_pik(state(5.0), 0.5)
    threshold = credit.ToggleExerciseModel.threshold("leverage", 5.0, "above")
    assert threshold.should_pik(state(6.0), 0.0)
    assert not threshold.should_pik(state(4.0), 0.0)
    with pytest.raises(ValueError, match="expected one of `hazard_rate`, `distance_to_default`, `leverage`"):
        credit.ToggleExerciseModel.threshold("ebitda", 1.0, "above")

    terminal, same_terminal = credit.MertonBarrierType.terminal(), credit.MertonBarrierType.terminal()
    assert terminal == same_terminal
    assert repr(credit.MertonBarrierType.terminal()) == "MertonBarrierType.terminal()"
    assert (
        repr(credit.MertonBarrierType.first_passage(0.02))
        == "MertonBarrierType.first_passage(barrier_growth_rate=0.02)"
    )
    model = credit.MertonModel(
        100.0, 0.25, 80.0, 0.05, 0.0, credit.MertonBarrierType.terminal(), credit.AssetDynamics.geometric_brownian()
    )
    assert model == credit.MertonModel.from_json(model.to_json())
    series = model.default_probabilities([1.0, 2.0])
    assert series.index == ["1", "2"]
    # Terminal lognormal default probabilities, using NormalDist for each horizon.
    probabilities = [0.16662853244597006, 0.23049693425568518]
    assert series.to_list() == pytest.approx(probabilities)
    assert series.to_pandas().tolist() == pytest.approx(probabilities)
    assert model.default_probability(1.0) == pytest.approx(probabilities[0])
    assert model.default_probability(2.0) == pytest.approx(probabilities[1])
    paths = model.simulate_paths(3, 4, 1.0, 7, 0, False)
    assert paths.values_per_path == 5
    frame = paths.to_pandas()
    assert list(frame.columns) == ["path", "time", "asset_value"]
    assert len(frame) == 15

    table = credit.RatingFactorTable.from_json(FACTOR_TABLE)
    assert table.get_factor("B") == 2720.0
    assert table.rating_from_warf(485.0) == "BBB-"
    assert credit.RatingFactorTable.from_json(table.to_json()).snapshot_id == "example_factors"


def test_generator_matrix_exposes_extraction_diagnostics() -> None:
    scale = credit.migration.RatingScale.custom(["A", "D"], "D")
    direct = credit.migration.GeneratorMatrix(scale, [-0.1, 0.1, 0.0, 0.0])
    assert direct.removed_mass is None
    assert direct.residual is None

    transition = credit.migration.TransitionMatrix(scale, [0.9, 0.1, 0.0, 1.0], 1.0)
    extracted = credit.migration.GeneratorMatrix.from_transition_matrix(transition, "strict_principal", 1e-12, 1e-12)
    # For the two-state absorbing chain the intensity is minus log of annual survival.
    assert extracted.intensity("A", "D") == pytest.approx(0.10536051565782628, abs=1e-12)
    assert extracted.removed_mass == pytest.approx(0.0, abs=1e-12)
    assert extracted.residual == pytest.approx(0.0, abs=1e-12)


def test_credit_registry_ids_are_exact_and_recovery_calibration_is_explicit() -> None:
    assert credit.RatingFactorTable.from_json(FACTOR_TABLE).get_factor("B") == 2720.0
    for rejected in ["moodys", "sp", "s_p", "SP_RECOVERY_HISTORICAL", "illustrative_recovery_b_v1 "]:
        with pytest.raises(KeyError):
            credit.lgd.seniority_recovery_stats("senior_secured", rejected)
    with pytest.raises(TypeError):
        credit.lgd.seniority_recovery_stats("senior_secured")
    with pytest.raises(KeyError):
        credit.RatingFactorTable.from_json(FACTOR_TABLE).get_factor("NR")
