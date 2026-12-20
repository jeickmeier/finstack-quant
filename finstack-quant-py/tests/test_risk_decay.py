"""Independent EW normalization and AR(1) decay controls for the Python surface."""

from __future__ import annotations

import math
import struct
from typing import TYPE_CHECKING

import pytest

from finstack_quant import econ, features

if TYPE_CHECKING:
    from finstack_quant._wire.econ import EvaluateMigrationFit

_OP = "exponential_decay_weights"
# Offline Decimal, 120 and 240 digits, direct geometric sums of 2**(-age/2e16).
# Both precisions gave these binary64 words for the newest weight at counts 1..32.
# One-period decay rounds to 1. A uniform implementation misses the last word by 2 ULP.
_NEAR_UNIFORM = [
    "3ff0000000000000",
    "3fe0000000000000",
    "3fd5555555555556",
    "3fd0000000000000",
    "3fc999999999999a",
    "3fc5555555555556",
    "3fc2492492492493",
    "3fc0000000000001",
    "3fbc71c71c71c71e",
    "3fb999999999999b",
    "3fb745d1745d1747",
    "3fb5555555555556",
    "3fb3b13b13b13b15",
    "3fb2492492492493",
    "3fb1111111111112",
    "3fb0000000000001",
    "3fae1e1e1e1e1e20",
    "3fac71c71c71c71f",
    "3faaf286bca1af2b",
    "3fa999999999999c",
    "3fa861861861861b",
    "3fa745d1745d1748",
    "3fa642c8590b2167",
    "3fa5555555555558",
    "3fa47ae147ae147d",
    "3fa3b13b13b13b16",
    "3fa2f684bda12f6b",
    "3fa2492492492495",
    "3fa1a7b9611a7b98",
    "3fa1111111111113",
    "3fa0842108421087",
    "3fa0000000000002",
]


def _assert_word(value: float | None, target: str, ulps: int) -> None:
    assert value is not None
    assert value > 0
    assert math.isfinite(value)
    bits = int.from_bytes(struct.pack(">d", value), "big")
    assert abs(bits - int(target, 16)) <= ulps, (value, target)


def _routes(
    values: list[float | None], entity: list[str], order: list[str], window: int, half_life: float
) -> tuple[list[float | None], list[float | None]]:
    params = {"window": window, "half_life": half_life}
    direct = features.transform_timeseries(values, entity, order, _OP, params)
    panel = features.transform_panel({
        "values": values,
        "entity": entity,
        "order": order,
        "operations": [{"name": "weight", "family": "timeseries", "op": _OP, "params": params}],
    })
    return direct, panel.get_column("weight")


def test_decay_counts_finite_rows_in_each_sorted_window() -> None:
    # Unit half-life, newest weights 1, 2/3 and 4/7. A missing row still
    # occupies a window position. The second entity has its own history.
    for actual in _routes(
        [8.0, 3.0, 2.0, None, 1.0, 6.0, 0.0],
        ["A", "B", "A", "A", "A", "A", "B"],
        ["5", "2", "2", "4", "1", "3", "1"],
        3,
        1.0,
    ):
        assert actual == [
            0.6666666666666666,
            0.6666666666666666,
            0.6666666666666666,
            None,
            1.0,
            0.5714285714285714,
            1.0,
        ]


def test_decay_remains_nonuniform_and_preserves_extreme_limits() -> None:
    for actual in _routes([0.0] * 32, ["A"] * 32, [f"{i:02}" for i in range(32)], 32, 2e16):
        assert len(actual) == len(_NEAR_UNIFORM) == 32
        for i, (weight, target) in enumerate(zip(actual, _NEAR_UNIFORM, strict=True)):
            # Allow two rounding steps, retaining the Rust W32 bound of <8e-18.
            _assert_word(weight, target, 1 if i == 31 else 2)
    gapped = [0.0] * 16 + [None] + [0.0] * 16
    for actual in _routes(gapped, ["A"] * 33, [f"{i:02}" for i in range(33)], 33, 2e16):
        assert len(actual) == 33
        assert actual[16] is None
        _assert_word(actual[32], "3fa0000000000002", 1)
    for half_life, last in [(1e-300, 1.0), (1e300, 0.5)]:
        for actual in _routes([1.0, None, 0.0], ["A"] * 3, ["1", "2", "3"], 3, half_life):
            assert actual == [1.0, None, last]


@pytest.mark.parametrize(
    ("params", "cause"),
    [
        ({}, "half_life.*finite"),
        ({"half_life": 0.0}, "half_life must be positive"),
        ({"half_life": -1.0}, "half_life must be positive"),
        ({"half_life": math.nan}, "non-finite float"),
        ({"half_life": math.inf}, "non-finite float"),
        ({"half_life": -math.inf}, "non-finite float"),
        ({"window": 0, "half_life": -1.0}, "window.*positive"),
        ({"window": 1.5, "half_life": 1.0}, "window.*integer"),
    ],
)
def test_decay_validates_before_observations(params: dict[str, float], cause: str) -> None:
    with pytest.raises(ValueError, match=cause):
        features.transform_timeseries([], [], [], _OP, params)


def test_econ_decay_uses_magnitude_and_distinguishes_unit_roots() -> None:
    # Two adjacent transitions determine the slope exactly. Offline Decimal
    # at 120 and 240 digits, solving |phi|**t = 1/2, gave the words below.
    for levels, phi, target in [
        ([0.0, 1.0, 1.5], 0.5, "3ff0000000000000"),
        ([0.0, 1.0, 0.5], -0.5, "3ff0000000000000"),
        ([0.0, 1.0, 1.9999999999999998], 0.9999999999999998, "43262e42fefa39ef"),
        ([0.0, 1.0, 2.220446049250313e-16], -0.9999999999999998, "43262e42fefa39ef"),
    ]:
        fit = econ.mean_reversion(levels)
        assert fit["phi"] == phi
        _assert_word(fit["half_life"], target, 1)
    for levels in [[1.0, 2.0, 3.0], [1.0, 2.0, 1.0]]:
        assert econ.mean_reversion(levels)["half_life"] is None
    assert econ.mean_reversion([4.0, 6.0, 6.0])["half_life"] == 0.0


def test_tiny_ar1_slope_survives_initial_level_of_one() -> None:
    # Exact slope 2^-60, so the half-life is 1/60 of an observation.
    fit = econ.mean_reversion([1.0, 0.0, -8.673617379884035e-19])
    assert fit["phi"] == 8.673617379884035e-19
    assert fit["intercept"] == -8.673617379884035e-19
    assert fit["equilibrium"] == -8.673617379884035e-19
    _assert_word(fit["half_life"], "3f91111111111111", 1)


def test_ou_decay_in_quarterly_time_units() -> None:
    # NumPy adjacent-pair polyfit controls from econ/tests/persistence.rs.
    levels = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    fit = econ.ou_fit(levels, time_step=0.25)
    assert fit["speed"] == pytest.approx(1.9245418784583195, abs=1e-12, rel=0)
    assert fit["half_life"] == pytest.approx(0.360162170705893, abs=1e-12, rel=0)
    with pytest.raises(ValueError, match="positive time step"):
        econ.ou_fit(levels, time_step=0.0)
    with pytest.raises(ValueError, match="0 < phi < 1"):
        econ.ou_fit([18.0, 6.0, 12.0, 9.0], time_step=1.0)


def test_feature_sharpe_distinguishes_period_reward_from_missing_risk() -> None:
    # Adjacent binary64 endpoints with cash at the first have a two-point
    # sample ratio of 1/sqrt(2), without annualization.
    for cash, above in [(0.01, 0.010000000000000002), (1e16, 10_000_000_000_000_002.0)]:
        result = features.transform_timeseries(
            [cash, above, None], ["A"] * 3, ["1", "2", "3"], "rolling_sharpe", {"window": 2, "risk_free": cash}
        )
        assert len(result) == 3
        assert result[0] is None
        _assert_word(result[1], "3fe6a09e667f3bcd", 1)
        assert result[2] is None
    pair = features.transform_timeseries(
        [0.0, 0.02, 0.05, 0.05],
        ["A", "A", "B", "B"],
        ["1", "2", "1", "2"],
        "rolling_sharpe",
        {"window": 2, "risk_free": 0.01},
    )
    assert pair == [None, 0.0, None, None]
    assert pair[1] is not None
    assert struct.pack(">d", pair[1]) == bytes(8)


def test_rare_non_event_retains_log_loss_below_unit_spacing() -> None:
    # Econ's independent 120-digit Decimal mean negative log likelihood.
    result = econ.evaluate_events({
        "as_of": "2025-01-31",
        "capacity": 1,
        "outcome": "deterioration",
        "rows": [
            {
                "decision": "2025-01-01",
                "maturity": "2025-01-31",
                "segment": "trade",
                "vintage": "2025Q1",
                "entity": "A",
                "probability": 1.0,
                "policy_flag": False,
                "event_date": "2025-01-11",
            },
            {
                "decision": "2025-01-01",
                "maturity": "2025-01-31",
                "segment": "trade",
                "vintage": "2025Q1",
                "entity": "B",
                "probability": 1e-17,
                "policy_flag": True,
            },
        ],
    })
    assert result["overall"]["observed"] == 1
    assert result["overall"]["log_loss"] == 5e-18


def _score_migration(probabilities: list[float]) -> EvaluateMigrationFit:
    return econ.evaluate_migration({
        "grades": ["A", "B"],
        "horizon": 1,
        "as_of": 2,
        "rows": [
            {
                "issuer": "alpha",
                "origin": 1,
                "start": 0,
                "probabilities": probabilities,
                "end": 2,
                "available": 2,
            }
        ],
    })


def test_migration_log_loss_distinguishes_subnormal_and_impossible_predictions() -> None:
    # econ/tests/risk.rs. Exact category Brier score of 3/32 and 120-digit
    # Decimal negative logs of the binary64 probabilities for the observed default.
    ordinary = _score_migration([0.125, 0.125, 0.75])
    assert ordinary["scored_rows"] == [0]
    assert ordinary["observed"] == [[0, 0, 1], [0, 0, 0]]
    assert ordinary["brier"] == 0.09375
    assert ordinary["log_loss"] == 0.2876820724517809
    for probabilities, expected, tolerance in [
        ([1.0, 0.0, 1e-320], 736.8272408909739, 1.14e-13),
        ([1.1102230246251565e-16, 0.0, 0.9999999999999999], 1.1102230246251565e-16, 2.47e-32),
    ]:
        fit = _score_migration(probabilities)
        assert fit["expected"][0] == probabilities
        assert fit["impossible"] == 0
        loss = fit["log_loss"]
        assert loss is not None
        assert abs(loss - expected) <= tolerance
    impossible = _score_migration([1.0, 0.0, 0.0])
    assert impossible["impossible"] == 1
    assert impossible["log_loss"] is None
    assert impossible["brier"] == 2.0
    with pytest.raises(ValueError, match="expected one valid probability per grade"):
        _score_migration([1.0, 0.0, -1e-320])
