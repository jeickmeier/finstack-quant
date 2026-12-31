"""Behavioral tests for Python portfolio credit-loss simulation."""

from __future__ import annotations

import json
import math
import sys

import numpy as np
import pytest

from finstack_quant.models.correlation import (
    MAX_PORTFOLIO_LOSS_PATHS,
    CopulaSpec,
    CreditExposure,
    LatentMultiFactor,
    PortfolioLossConfig,
    PortfolioLossResult,
    RecoverySpec,
    simulate_portfolio_loss,
)


def test_portfolio_loss_binding_is_reproducible_and_loss_positive() -> None:
    exposures = [
        CreditExposure("a", 100.0, 0.05, 0.6, [0.3]),
        CreditExposure("b", 80.0, 0.10, 0.5, [0.2]),
    ]
    config = PortfolioLossConfig(2_000, 42, 0.99, CopulaSpec.gaussian())

    first = simulate_portfolio_loss(exposures, config)
    second = simulate_portfolio_loss(exposures, config)

    assert isinstance(first, PortfolioLossResult)
    assert first.losses == second.losses
    # Offline Philox4x32-10 replay, FNV-1a name/role streams. The four
    # loss bins 0/40/60/100 held 1693, 192, 104 and 11 observations.
    assert first.expected_loss == pytest.approx(7.51, abs=1e-12)
    assert second.expected_loss == pytest.approx(7.51, abs=1e-12)
    assert first.var == 60.0
    assert first.expected_shortfall == pytest.approx(82.0, abs=1e-12)
    assert first.expected_shortfall >= first.var >= 0.0
    assert len(first.losses) == config.num_paths
    assert set(json.loads(first.to_json())) == {"losses", "confidence"}
    with pytest.raises(ValueError, match="expected_loss"):
        PortfolioLossResult.from_json('{"losses":[0.0],"confidence":0.75,"expected_loss":0.0}')


def test_portfolio_loss_binding_accepts_canonical_recovery_spec() -> None:
    exposures = [CreditExposure("a", 100.0, 0.10, 0.6, [0.3])]
    config = PortfolioLossConfig(1_000, 7, 0.95, CopulaSpec.gaussian())
    recovery = RecoverySpec.constant(0.4)

    direct = simulate_portfolio_loss(exposures, config)
    with pytest.raises(ValueError, match="severity"):
        simulate_portfolio_loss(exposures, config, recovery)
    modeled = simulate_portfolio_loss([CreditExposure("a", 100.0, 0.10, None, [0.3])], config, recovery)

    assert modeled.losses == direct.losses
    assert direct.expected_loss == pytest.approx(5.58, abs=1e-12)
    assert modeled.expected_loss == pytest.approx(5.58, abs=1e-12)


def test_portfolio_simulation_integer_controls_reject_boolean_coordinates_and_seeds() -> None:
    copula = CopulaSpec.gaussian()
    for flag in (True, False, np.bool_(True), np.bool_(False)):
        with pytest.raises(TypeError, match="integer"):
            PortfolioLossConfig(100, 7, 0.99, copula, recovery_factor_index=flag)
        with pytest.raises(TypeError, match="integer"):
            PortfolioLossConfig(flag, 7, 0.99, copula)
        with pytest.raises(TypeError, match="integer"):
            PortfolioLossConfig(100, flag, 0.99, copula)
    assert PortfolioLossConfig(100, 7, 0.99, copula, None).recovery_factor_index is None
    config = PortfolioLossConfig(np.int64(100), np.uint64(7), 0.99, copula, np.int64(0))
    assert (config.num_paths, config.seed, config.recovery_factor_index) == (100, 7, 0)


def test_recovery_coordinate_survives_json_and_preserves_default_loading_sign() -> None:
    exposures = [CreditExposure("A", 100.0, 0.5, None, [0.0, -1.0])]
    recovery = RecoverySpec.logistic_normal(0.5, 1.0, 1.0)
    config = PortfolioLossConfig(100, 7, 0.99, CopulaSpec.student_t(5.0), recovery_factor_index=1)
    restored = PortfolioLossConfig.from_json(config.to_json())
    assert restored.recovery_factor_index == 1
    # With a zero default threshold only the sign of the systematic draw
    # matters. Independent seed-7 Philox paths and logistic recovery.
    result = simulate_portfolio_loss(exposures, restored, recovery)
    assert result.expected_loss == pytest.approx(20.124945164525684, abs=1e-12)
    # The 99th order statistic is VaR. The remaining top observation is ES.
    assert result.var == pytest.approx(48.07883126089259, abs=1e-12)
    assert result.expected_shortfall == pytest.approx(48.73364055239593, abs=1e-12)
    with pytest.raises(ValueError, match="requires recovery_factor_index"):
        simulate_portfolio_loss(exposures, PortfolioLossConfig(100, 7, 0.99, CopulaSpec.gaussian()), recovery)


def test_portfolio_loss_binding_maps_validation_errors() -> None:
    config = PortfolioLossConfig(100, 1, 0.99, CopulaSpec.gaussian())
    invalid = CreditExposure("bad", 100.0, 0.05, 0.6, [0.9, 0.9])

    with pytest.raises(ValueError, match="factor-loading norm"):
        simulate_portfolio_loss([invalid], config)


def test_portfolio_loading_norm_uses_exact_represented_squares() -> None:
    config = PortfolioLossConfig(4, 7, 0.95, CopulaSpec.gaussian())
    for first in (math.nextafter(0.5, 0.0), 0.5):
        name = CreditExposure("unit", 1.0, 0.5, 1.0, [first, -0.5, 0.5, 0.5])
        assert len(simulate_portfolio_loss([name], config).losses) == 4
    for loadings in ([math.nextafter(0.5, 1.0), -0.5, 0.5, 0.5], [0.7071067811865476] * 2):
        name = CreditExposure("over", 1.0, 0.5, 1.0, loadings)
        with pytest.raises(ValueError, match="factor-loading norm"):
            simulate_portfolio_loss([name], config)


def test_portfolio_loss_binding_rejects_paths_above_public_maximum() -> None:
    exposure = CreditExposure("ok", 100.0, 0.05, 0.6, [0.3])
    config = PortfolioLossConfig(
        MAX_PORTFOLIO_LOSS_PATHS + 1,
        1,
        0.99,
        CopulaSpec.gaussian(),
    )

    with pytest.raises(ValueError, match="num_paths must not exceed"):
        simulate_portfolio_loss([exposure], config)


def test_identifiers_and_streams_are_stable_when_the_portfolio_changes() -> None:
    config = PortfolioLossConfig(100, 42, 0.99, CopulaSpec.gaussian())
    a = CreditExposure("A", 1.0, 0.5, 1.0, [0.0])
    b = CreditExposure("B", 10.0, 0.5, 1.0, [0.0])
    zero = CreditExposure("zero", 0.0, 0.5, 1.0, [0.0])
    for names in [[a, a], [CreditExposure(" padded", 0.0, 0.0, 0.0, [0.0])]]:
        with pytest.raises(ValueError, match="exposure id"):
            simulate_portfolio_loss(names, config)
    recovery = RecoverySpec.logistic_normal(0.5, 1.0, 0.0)
    fixed = simulate_portfolio_loss([zero, a], config).losses
    a = CreditExposure("A", 1.0, 0.5, None, [0.0])
    b = CreditExposure("B", 10.0, 0.5, None, [0.0])
    zero = CreditExposure("zero", 0.0, 0.5, None, [0.0])
    first = simulate_portfolio_loss([a, b], config, recovery)
    second = simulate_portfolio_loss([b, zero, a], config, recovery)
    assert first.losses == second.losses
    modeled = simulate_portfolio_loss([zero, a], config, recovery).losses
    assert [x > 0 for x in fixed] == [x > 0 for x in modeled]
    # Seed 42, A recovery stream, path 1. Independent Philox replay gives shock 0.16367000863808448.
    assert modeled[1] == pytest.approx(0.459173594885269, abs=1e-14)


def test_recovery_tail_retains_positive_loss_after_recovery_rounds_to_one() -> None:
    config = PortfolioLossConfig(3, 42, 0.99, CopulaSpec.gaussian())
    exposure = CreditExposure("A", 1e30, 1.0, None, [0.0])
    recovery = RecoverySpec.logistic_normal(0.99, 50.50505050505046, 0.0)
    result = simulate_portfolio_loss([exposure], config, recovery)
    assert result.losses[2] == pytest.approx(886.499318795863, rel=1e-12)


def test_exact_confidence_rank_survives_tranche_and_restoration() -> None:
    for confidence, var, es in [
        (math.nextafter(0.9, 0.0), 0.0, 99.99999999999991),
        (0.9, 100.0, 100.0),
        (math.nextafter(0.9, 1.0), 100.0, 100.0),
        (0.5, 0.0, 20.0),
    ]:
        result = PortfolioLossResult.from_losses([100.0] + [0.0] * 9, confidence)
        restored = PortfolioLossResult.from_json(result.to_json())
        assert (restored.var, restored.expected_shortfall) == (var, es)
        full = result.tranche_loss_statistics(0.0, 100.0, 100.0)
        assert (full.var_amount, full.expected_shortfall_amount) == (var, es)


def test_latent_factor_failures_and_zero_volatility() -> None:
    model = LatentMultiFactor.uncorrelated(["A", "B"], 1e-10, [0.0, 2.0])
    assert model.generate_correlated_factors([1.0, 1.0]) == [0.0, 2.0]
    for bad in (math.nan, math.inf):
        with pytest.raises(ValueError, match="non-finite"):
            model.generate_correlated_factors([1.0, bad])
    with pytest.raises(RuntimeError):
        model.generate_correlated_factors([1.0, sys.float_info.max])
    joint = LatentMultiFactor(["A", "B"], 1e-10, [1.0, 0.0], [1.0, 0.5, 0.5, 1.0])
    with pytest.raises(RuntimeError):
        joint.generate_correlated_factors([sys.float_info.max] * 2)
