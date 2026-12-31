"""Credit-model behaviour owned by Rust and shared with the WASM facade.

``finstack-quant-wasm/tests/facade/models_credit_merton.test.mjs`` asserts the
same cases: the seeded path simulation, the FromStr label lists, the
constructors' finiteness checks and the validating spec deserialization all
live in ``finstack_quant_models::credit``.
"""

from __future__ import annotations

import datetime
import json
import math

import pytest

from finstack_quant.core.money import Money
from finstack_quant.models.credit import (
    AssetDynamics,
    CreditState,
    DynamicRecoverySpec,
    EndogenousHazardSpec,
    MertonBarrierType,
    MertonModel,
    ToggleExerciseModel,
    liability_management,
)
from tests.models.credit_snapshots import FACTOR_TABLE

# First path of MertonModel(100, 0.25, 80, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()).simulate_paths(2, 4, 1.0, 7, 0, True).
SEEDED_FIRST_PATH = [100.0, 104.47500656048219, 97.35290598039487, 96.15907125715671, 94.90238477603307]


def test_simulate_paths_is_seeded_in_rust() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    paths = model.simulate_paths(2, 4, 1.0, 7, 0, True)
    assert paths.path(0) == pytest.approx(SEEDED_FIRST_PATH, rel=1e-12)
    assert paths.asset_values == model.simulate_paths(2, 4, 1.0, 7, 0, True).asset_values
    with pytest.raises(TypeError):
        model.simulate_paths(2, 4, 1.0, 7, 0)  # type: ignore[call-arg]
    replay = model.simulate_paths(2, 1, 1.0, 18446744073709551615, 9007199254740993, True)
    assert replay.seed == 18446744073709551615
    assert replay.stream == 9007199254740993
    assert replay.antithetic is True
    with pytest.raises(ValueError, match="complete antithetic pairs"):
        model.simulate_paths(3, 1, 1.0, 7, 0, True)


def test_defaults_rust_leaves_to_the_caller_are_required() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    with pytest.raises(TypeError):
        model.to_hazard_curve("X", datetime.date(2025, 1, 15), [1.0, 5.0], 0.4)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="participation_fraction"):
        liability_management.LmeTerms(
            lme_type="tender_offer", notional=Money(100, "USD"), purchase_price_fraction="0.9"
        )
    with pytest.raises(ValueError, match="minimum_gain"):
        liability_management.analyze_exchange_offer({
            "position_id": "loan-42",
            "valuation_date": "2026-03-31",
            "exchange_type": "discount",
            **{
                name: {"currency": "USD", "amount": "0"}
                for name in ("holdout_pv", "replacement_claims_pv", "tender_cash_pv", "equity_pv")
            },
        })
    lme = liability_management.analyze_lme(
        liability_management.LmeTerms(
            lme_type="tender_offer",
            notional=Money(100, "USD"),
            purchase_price_fraction="0.9",
            participation_fraction="1",
        )
    )
    assert lme.cost == Money(90, "USD")


def test_default_probabilities_follow_the_rust_horizon_rule() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    series = model.default_probabilities([1.0, 0.0])
    assert series.to_list() == pytest.approx([0.16662853244597006, 0.0], abs=1e-13)
    with pytest.raises(ValueError, match="horizon must be finite and non-negative"):
        model.default_probabilities([1.0, 0.0, -1.0])


def test_hazard_evaluation_preserves_high_intensities_and_checks_the_post_pik_ratio() -> None:
    # Credit record 05: authored intensity of 1e8 and a separate 50-to-60
    # PIK accretion example with assets of 100.
    high = EndogenousHazardSpec.tabular([0.0, 1.0, 2.0], [0.03, 1e8, 0.05])
    assert high.hazard_at_leverage(1.0) == 1e8
    spec = EndogenousHazardSpec.power_law(0.03, 0.5, 2.0)
    assert spec.hazard_after_pik_accrual(60.0, 100.0) == pytest.approx(0.0432, abs=1e-16)
    with pytest.raises(ValueError, match="asset value must be finite and positive"):
        spec.hazard_after_pik_accrual(60.0, 0.0)
    with pytest.raises(ValueError, match="hazard leverage must be finite and non-negative"):
        high.hazard_at_leverage(-1.0)


def test_toggle_label_errors_come_from_rust() -> None:
    # Labels parse through the serde names, so the error lists them.
    with pytest.raises(ValueError, match="unknown variant") as variable:
        ToggleExerciseModel.threshold("bogus", 1.0, "above")
    assert str(variable.value).endswith(
        "unknown variant `bogus`, expected one of `hazard_rate`, `distance_to_default`, `leverage`"
    )
    with pytest.raises(ValueError, match="unknown variant") as direction:
        ToggleExerciseModel.threshold("leverage", 1.0, "sideways")
    assert str(direction.value).endswith("unknown variant `sideways`, expected `above` or `below`")


def test_constructors_reject_values_json_cannot_carry() -> None:
    with pytest.raises(ValueError, match="non-finite"):
        CreditState({"type": "feature", "variable": "hazard_rate", "basis": "annual", "value": math.nan})
    with pytest.raises(ValueError, match="must be finite"):
        ToggleExerciseModel.threshold("leverage", math.nan, "above")
    with pytest.raises(ValueError, match="must be finite"):
        ToggleExerciseModel.stochastic("leverage", 1.0, math.inf)
    with pytest.raises(ValueError, match="nonnegative"):
        CreditState({"type": "feature", "variable": "leverage", "basis": "debt / assets", "value": -1.0})
    with pytest.raises(ValueError, match="must be finite"):
        EndogenousHazardSpec.power_law(0.05, 1.5, math.nan)


def test_spec_json_goes_through_the_rust_constructors() -> None:
    for payload in (
        '{"base_recovery":1.5,"base_notional":-10.0,"model":"constant"}',
        '{"base_recovery":-0.5,"base_notional":100.0,"model":"inverse_linear"}',
        '{"base_recovery":0.4,"base_notional":7.0,"model":"constant"}',
    ):
        with pytest.raises(ValueError, match="invalid DynamicRecoverySpec JSON"):
            DynamicRecoverySpec.from_json(payload)
    with pytest.raises(ValueError, match="invalid EndogenousHazardSpec JSON"):
        EndogenousHazardSpec.from_json(
            '{"base_hazard_rate":0.05,"base_leverage":1.5,'
            '"leverage_hazard_map":{"tabular":{"leverage_points":[],"hazard_points":[]}}}'
        )
    spec = DynamicRecoverySpec.inverse_linear(0.4, 100.0)
    assert DynamicRecoverySpec.from_json(spec.to_json()).to_json() == spec.to_json()


def test_missing_rating_factor_is_a_lookup_error() -> None:
    from finstack_quant.models.credit import RatingFactorTable

    table = RatingFactorTable.from_json(FACTOR_TABLE)
    for symbol in ("NR", "D"):
        with pytest.raises(KeyError, match="rating factor"):
            table.get_factor(symbol)


def _comparison() -> ToggleExerciseModel:
    return ToggleExerciseModel.equity_comparison({
        "paths": 8,
        "steps": 2,
        "asset_vol": 0.0,
        "risk_free_rate": 0.0,
        "horizon": 1.0,
        "seed": "18446744073709551615",
        "stream": "9007199254740993",
        "work_budget": 16,
    })


def _actions(assets: float, pik: float) -> CreditState:
    return CreditState({
        "type": "equity_comparison",
        "asset_value": assets,
        "debt": 100.0,
        "cash_outflow": 5.0,
        "pik_addition": pik,
    })


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("paths", 0),
        ("steps", 0),
        ("work_budget", 15),
        ("asset_vol", -0.1),
        ("horizon", 0.0),
        ("equity_discount_rate", 0.01),
        ("seed", 1),
        ("stream", "18446744073709551616"),
    ],
)
def test_equity_comparison_json_rejects_invalid_parameters(field: str, value: object) -> None:
    wire = json.loads(_comparison().to_json())
    wire["equity_comparison"][field] = value
    with pytest.raises(ValueError, match="invalid ToggleExerciseModel JSON"):
        ToggleExerciseModel.from_json(json.dumps(wire))


def test_nested_equity_grid_rejects_excessive_storage() -> None:
    wire = json.loads(_comparison().to_json())["equity_comparison"]
    with pytest.raises(ValueError, match="storage"):
        ToggleExerciseModel.equity_comparison({**wire, "paths": 1, "steps": 32_000_000, "work_budget": 32_000_000})


def test_equity_comparison_origin_ties_amounts_and_replay() -> None:
    model = _comparison()
    assert model.kind == "equity_comparison"
    for assets in (104.0, 105.0, math.nextafter(105.0, math.inf)):
        result = model.compare_equity(_actions(assets, 5.0))
        assert result["cash_breached"] == result["pik_breached"] == (assets <= 105.0)
        assert not result["should_pik"]
        assert result["mean_difference"] == 0.0

    state = _actions(104.0, 3.0)
    result = model.compare_equity(state)
    assert result["cash_breached"]
    assert not result["pik_breached"]
    assert result["mean_difference"] == pytest.approx(1.0)
    assert result["should_pik"]
    assert model.should_pik(state)
    assert result["controls"]["seed"] == "18446744073709551615"
    assert result["controls"]["stream"] == "9007199254740993"
    assert ToggleExerciseModel.from_json(model.to_json()).compare_equity(state) == result
    with pytest.raises(ValueError, match="equity comparison"):
        model.should_pik(state, 0.5)


def test_logistic_draw_and_selected_feature_are_required() -> None:
    rule = ToggleExerciseModel.stochastic("leverage", -1000.0, 0.0)
    state = CreditState({"type": "feature", "variable": "leverage", "basis": "debt / assets", "value": 0.8})
    assert rule.should_pik(state, 0.0)
    for draw in (None, -1.0, 1.0, math.nan):
        with pytest.raises(ValueError, match="uniform"):
            rule.should_pik(state, draw)
    with pytest.raises(ValueError, match="required toggle feature"):
        rule.should_pik(_actions(104.0, 3.0), 0.1)


def test_recovery_relative_sensitivity_and_single_point_hazard() -> None:
    spec = DynamicRecoverySpec.linear_decline(0.4, 100.0, sensitivity=0.5, floor=0.1)
    assert spec.recovery_at_notional(120.0) == pytest.approx(0.36)
    with pytest.raises(TypeError):
        DynamicRecoverySpec.linear_decline(0.4, 100.0, slope=0.5, floor=0.1)  # type: ignore[call-arg]
    table = EndogenousHazardSpec.tabular([2.0], [0.01])
    for leverage in (0.0, 2.0, 8.0):
        assert table.hazard_at_leverage(leverage) == 0.01


def test_simulated_path_dataframe_uses_validated_times() -> None:
    from finstack_quant.models.credit import SimulatedPaths

    paths = MertonModel(
        100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ).simulate_paths(2, 4, 1.0, 7, 0, True)
    frame = paths.to_pandas()
    assert frame["time"].to_list() == paths.times * 2
    wire = json.loads(paths.to_json())
    wire["times"].pop()
    with pytest.raises(ValueError, match="times length"):
        SimulatedPaths.from_json(json.dumps(wire))


def test_lme_checks_gross_debt_even_without_retirement() -> None:
    terms = liability_management.LmeTerms(
        lme_type="tender_offer",
        notional=Money(100, "USD"),
        participation_fraction="0",
        purchase_price_fraction="1",
        gross_debt=Money(400, "USD"),
        ebitda=Money(50, "USD"),
    )
    result = liability_management.analyze_lme(terms)
    assert result.terms == terms
    assert result.remaining_target_par == Money(100, "USD")
    assert result.participating_par == Money(0, "USD")
    assert result.leverage_impact is not None
    assert result.leverage_impact.post_total_debt == Money(400, "USD")
    assert result.leverage_impact.post_leverage == 8.0
    for change in (
        {"gross_debt": None},
        {"gross_debt": {"amount": "99", "currency": "USD"}},
        {"ebitda": {"amount": "50", "currency": "EUR"}},
        {"participation_fraction": "0.00000000000000000000000000001"},
        {"purchase_price_fraction": 1.0},
    ):
        with pytest.raises(ValueError, match=r"gross_debt|currency|Currency|decimal|string|precision|scale"):
            liability_management.analyze_lme(json.loads(terms.to_json()) | change)


def test_lme_terms_are_transaction_specific_fractions() -> None:
    extension = liability_management.LmeTerms(
        lme_type="amend_and_extend", notional=Money(500, "USD"), participation_fraction="0.75", fee_fraction="0.02"
    )
    assert extension.fee_fraction == "0.02"
    assert extension.purchase_price_fraction is None
    restored = liability_management.LmeTerms.from_json(extension.to_json())
    result = liability_management.analyze_lme(restored)
    assert result == liability_management.analyze_lme(json.loads(extension.to_json()))
    assert result.cost == Money(7.5, "USD")
    assert result.discount_capture is None
    assert result.discount_capture_fraction is None
    assert json.loads(result.to_json())["discount_capture_fraction"] is None
    dropdown = liability_management.LmeTerms(
        lme_type="dropdown", currency="USD", asset_basis="IP rights", transfer_fraction="0.35"
    )
    assert dropdown.participation_fraction is None
    assert liability_management.analyze_lme(dropdown).transfer_fraction == "0.35"
    invalid = json.loads(extension.to_json()) | {"fee_fraction": "-0.02"}
    with pytest.raises(ValueError, match="fee_fraction"):
        liability_management.analyze_lme(invalid)
    with pytest.raises(ValueError, match="fee_fraction"):
        liability_management.LmeTerms.from_json(json.dumps(invalid))
    for bad in ["repurchase_price_pct", "opt_acceptance_pct", "purchase_price_fraction"]:
        fields = json.loads(extension.to_json()) | {bad: 0.3}
        with pytest.raises(ValueError, match=bad):
            liability_management.LmeTerms(**fields)
        with pytest.raises(ValueError, match=bad):
            liability_management.LmeTerms.from_json(json.dumps(fields))
