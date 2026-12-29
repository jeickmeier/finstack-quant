"""Behavioral tests for direct initial-margin Python bindings."""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path
import struct
import sys

import pytest

from finstack_quant.core.config import FinstackConfig
from finstack_quant.margin import (
    CollateralAssetClass,
    CsaSpec,
    EligibleCollateralSchedule,
    ExcessCollateral,
    Haircut01,
    HaircutImCalculator,
    ImResult,
    MarginFundingCost,
    MarginUtilization,
    OtcMarginSpec,
    ScheduleImCalculator,
    SimmCalculator,
    SimmCurvatureSensitivity,
    SimmSensitivities,
)


def test_simm_calculator_from_sensitivities() -> None:
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "5Y", 25_000.0)
    sens.add_ir_vega("USD", "5Y", 5_000.0)
    sens.add_credit_qualifying_delta("financial", "BANK_A", "5Y", 12_000.0)
    sens.add_credit_non_qualifying_delta("RMBS-1", "5Y", 3_000.0)
    sens.add_equity_delta("SPX", 40_000.0)
    sens.add_fx_delta("EUR", 15_000.0)

    result = SimmCalculator("v2_6").calculate_from_sensitivities(
        sens,
        "USD",
        dt.date(2025, 1, 15),
    )

    assert isinstance(result, ImResult)
    # ISDA SIMM 2.6 sections D–K. IR delta and vega of 1.5m and
    # 1150 plus qualifying 1.08m, residual 3.9m, equity 2m and FX 111k.
    assert result.amount.amount == pytest.approx(6232809.111829111, abs=1e-6)
    assert str(result.amount.currency) == "USD"
    assert str(result.methodology) == "simm"
    assert result.mpor_days == 10
    assert result.as_of == dt.date(2025, 1, 15)
    assert "IR_Delta" in result.breakdown_keys()
    assert result.breakdown_amount("IR_Delta") is not None


def test_ambiguous_credit_delta_methods_are_removed() -> None:
    sensitivities = SimmSensitivities("USD")

    assert not hasattr(sensitivities, "add_credit_delta")
    assert not hasattr(sensitivities, "add_credit_delta_bucketed")


def test_simm_sensitivities_json_round_trip() -> None:
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "2Y", 10_000.0)
    sens.add_fx_vega("EUR", "USD", 2_500.0)
    sens.add_credit_qualifying_delta("sovereign", "GOVT_A", "5Y", 4_000.0)
    sens.add_commodity_delta("Crude", 7_500.0)
    sens.add_curvature(SimmCurvatureSensitivity("equity", "residual", "ACME", "1Y", 1_250.0))

    out = SimmSensitivities.from_json(sens.to_json())
    parsed = json.loads(out.to_json())

    assert parsed["base_currency"] == "USD"
    assert parsed["credit_qualifying_delta"] == [["sovereign", "GOVT_A", "5Y", 4_000.0]]
    assert not out.is_empty()


def test_schedule_im_gross_and_ngr_paths() -> None:
    calc = ScheduleImCalculator.from_registry_id("bcbs_iosco")

    gross = calc.calculate_for_notional(
        100_000_000.0,
        "USD",
        "interest_rate",
        5.0,
        dt.date(2025, 1, 15),
    )
    netted = calc.calculate_netting_set_with_ngr(
        [(2_000_000.0, 100_000_000.0, "interest_rate", 5.0), (-1_500_000.0, 80_000_000.0, "interest_rate", 5.0)],
        "USD",
        dt.date(2025, 1, 15),
    )

    # BCBS-IOSCO long IR bucket 4%, NGR 25%, net charge 55% of
    # 7.2m gross. Cash mismatch adds a flat eight percentage points.
    assert gross.amount.amount == pytest.approx(4_000_000.0)
    assert str(gross.amount.currency) == "USD"
    assert str(gross.methodology) == "schedule"
    assert gross.as_of == dt.date(2025, 1, 15)
    gross_ir = gross.breakdown_amount("interest_rate")
    assert gross_ir is not None
    assert gross_ir.amount == pytest.approx(4_000_000.0)

    assert netted is not None
    assert netted.amount.amount == pytest.approx(3_960_000.0)
    netted_ir = netted.breakdown_amount("interest_rate_ngr")
    assert netted_ir is not None
    assert netted_ir.amount == pytest.approx(3_960_000.0)


def test_haircut_im_calculator_applies_fx_addon() -> None:
    calc = HaircutImCalculator.from_schedule(EligibleCollateralSchedule.bcbs_standard())
    cash = CollateralAssetClass.CASH

    no_fx = calc.calculate_for_collateral(
        10_000_000.0,
        "USD",
        cash,
        False,
        dt.date(2025, 1, 15),
    )
    with_fx = calc.calculate_for_collateral(
        10_000_000.0,
        "USD",
        cash,
        True,
        dt.date(2025, 1, 15),
    )

    assert str(no_fx.methodology) == "haircut"
    assert no_fx.amount.amount == pytest.approx(0.0)
    assert with_fx.amount.amount == pytest.approx(800_000.0)
    cash_breakdown = with_fx.breakdown_amount(str(cash))
    assert cash_breakdown is not None
    assert cash_breakdown.amount == pytest.approx(800_000.0)


def test_simm_rejects_unknown_tenor_instead_of_pricing_zero() -> None:
    """A mistyped tenor used to price silently to zero IM."""
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "7Y", 50_000.0)

    with pytest.raises(ValueError, match="7Y"):
        sens.validate()
    with pytest.raises(ValueError, match="7Y"):
        SimmCalculator().calculate_from_sensitivities(sens, "USD", "2025-01-15")

    bad_bucket = SimmSensitivities("USD")
    bad_bucket.add_commodity_delta("bucket 18", 1.0)
    with pytest.raises(ValueError, match="bucket"):
        bad_bucket.validate()


def test_simm_sensitivities_dataframe_round_trip_and_helpers() -> None:
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "5Y", 25_000.0)
    sens.add_ir_vega("USD", "5Y", 5_000.0)
    sens.add_credit_qualifying_delta("financial", "BANK_A", "5Y", 12_000.0)
    sens.add_credit_qualifying_vega("financial", "BANK_A", "5Y", 1_000.0)
    sens.add_credit_non_qualifying_vega("RMBS-1", "5Y", 300.0)
    sens.add_equity_delta("SPX", 40_000.0)
    sens.add_fx_vega("EUR", "USD", 2_500.0)
    sens.add_commodity_delta("Crude", 7_500.0)
    sens.add_commodity_vega("Crude", 750.0)
    sens.add_curvature(SimmCurvatureSensitivity("equity", "residual", "ACME", "1Y", 1_250.0))

    restored = SimmSensitivities.from_dataframe(sens.to_arrow(), "USD")
    assert json.loads(restored.to_json()) == json.loads(sens.to_json())

    assert sens.total_ir_delta() == pytest.approx(25_000.0)
    assert sens.total_equity_delta() == pytest.approx(40_000.0)
    assert sens.scaled(-2.0).total_ir_delta() == pytest.approx(-50_000.0)
    eur = sens.scaled_to_currency("EUR", 0.9)
    assert eur.base_currency == "EUR"
    assert eur.total_ir_delta() == pytest.approx(22_500.0)

    merged = SimmSensitivities("USD")
    merged.merge(sens)
    merged.merge(sens)
    assert merged.total_ir_delta() == pytest.approx(50_000.0)
    with pytest.raises(ValueError, match="scaled_to_currency"):
        merged.merge(eur)
    assert "ir_delta=1" in repr(sens)


def test_simm_dataframe_requires_and_keeps_the_base_currency() -> None:
    """MSAF-002/004: no invented USD; the Rust ``from_rows`` decodes the frame."""
    with pytest.raises(TypeError):
        SimmSensitivities()  # type: ignore[call-arg]
    sens = SimmSensitivities("EUR")
    sens.add_ir_delta("EUR", "5Y", 1_000.0)
    sens.add_fx_vega("EUR", "USD", 2.0)
    with pytest.raises(TypeError):
        SimmSensitivities.from_dataframe(sens.to_pandas())  # type: ignore[call-arg]
    restored = SimmSensitivities.from_dataframe(sens.to_pandas(), "EUR")
    assert restored.base_currency == "EUR"
    assert json.loads(restored.to_json()) == json.loads(sens.to_json())
    with pytest.raises(ValueError, match="unsupported SIMM"):
        SimmSensitivities.from_dataframe(sens.to_pandas().assign(kind="gamma"), "EUR")


def _margin_overlay(overlay: dict[str, object]) -> FinstackConfig:
    config = FinstackConfig()
    config.set_extension("margin.registry.v1", overlay)
    return config


def test_margin_constructors_apply_a_finstack_config_registry_overlay() -> None:
    """MSAF-007: the FinstackConfig registry-overlay constructors are bound."""
    empty = FinstackConfig()
    assert SimmCalculator.from_finstack_config("v2_6", empty).mpor_days == SimmCalculator("v2_6").mpor_days
    with pytest.raises(ValueError, match="not_a_section"):
        SimmCalculator.from_finstack_config("v2_6", _margin_overlay({"simm": {"not_a_section": 1}}))

    vm = _margin_overlay({"defaults": {"defaults": {"vm": {"mta": 250_000.0}}}})
    configured = json.loads(CsaSpec.regulatory("USD", "CSA-1", "USD-OIS", vm).to_json())
    embedded = json.loads(CsaSpec.regulatory("USD", "CSA-1", "USD-OIS").to_json())
    assert configured["vm_params"]["mta"]["amount"] == "250000"
    assert configured["vm_params"]["mta"] != embedded["vm_params"]["mta"]

    desk = _margin_overlay({
        "collateral_schedules": {
            "entries": [
                {
                    "ids": ["desk_cash"],
                    "record": {
                        "eligible": [{"asset_class": "cash", "haircut": 0.01, "fx_haircut_addon": 0.0}],
                        "default_haircut": None,
                    },
                }
            ]
        }
    })
    schedule = EligibleCollateralSchedule.from_finstack_config(desk, "desk_cash")
    assert schedule.haircut_for("cash") == pytest.approx(0.01)
    with pytest.raises(ValueError, match="not found"):
        EligibleCollateralSchedule.from_finstack_config(empty, "desk_cash")

    grid = _margin_overlay({
        "schedule_im": {
            "entries": [
                {
                    "ids": ["bcbs_iosco"],
                    "record": {
                        "bucket_boundaries_years": {"short_to_medium": 2.0, "medium_to_long": 5.0},
                        "default_rate": 0.15,
                        "default_asset_class": "interest_rate",
                        "default_maturity_years": 5.0,
                        "mpor_days": 7,
                        "rates": [{"asset_class": "interest_rate", "bucket": "short", "rate": 0.03}],
                    },
                }
            ]
        }
    })
    assert ScheduleImCalculator.from_finstack_config(grid).mpor_days == 7
    assert (
        ScheduleImCalculator.from_finstack_config(empty).mpor_days
        == ScheduleImCalculator.from_registry_id("bcbs_iosco").mpor_days
    )


def test_slice3_collateral_csa_simm_and_overlay_validation_boundaries() -> None:
    # B6: split-lot aggregation, NaN/negative rejection.
    schedule = EligibleCollateralSchedule.from_json(
        json.dumps({
            "eligible": [
                {"asset_class": "cash", "haircut": 0.0, "fx_haircut_addon": 0.08},
                {
                    "asset_class": "corporate_bonds",
                    "min_rating": "BBB",
                    "haircut": 0.04,
                    "fx_haircut_addon": 0.08,
                    "concentration_limit": 0.30,
                },
            ],
            "default_haircut": None,
        })
    )
    breaches = schedule.check_concentration_limits([
        ("corporate_bonds", 25.0),
        ("cash", 50.0),
        ("corporate_bonds", 25.0),
    ])
    assert len(breaches) == 1
    assert breaches.to_pandas()["fraction"].iloc[0] == pytest.approx(0.50, abs=1e-12)
    for bad_amt in (float("nan"), float("inf"), -1.0):
        with pytest.raises(ValueError, match="finite and non-negative"):
            schedule.check_concentration_limits([("cash", 100.0), ("corporate_bonds", bad_amt)])
    for overflow_allocations in (
        [("cash", 1e308), ("corporate_bonds", 1e308)],
        [("corporate_bonds", 1e308), ("corporate_bonds", 1e308)],
    ):
        with pytest.raises(ValueError, match="overflow"):
            schedule.check_concentration_limits(overflow_allocations)

    # H15: MaturityConstraints rejects inverted min > max on wire & NaN/negative remaining_years.
    assert schedule.haircut_for_maturity("cash", float("nan")) is None
    assert schedule.haircut_for_maturity("cash", -1e-6) is None
    with pytest.raises(ValueError, match="min_remaining_years"):
        EligibleCollateralSchedule.from_json(
            json.dumps({
                "eligible": [
                    {
                        "asset_class": "government_bonds",
                        "maturity_constraints": {"min_remaining_years": 5.0, "max_remaining_years": 1.0},
                        "haircut": 0.02,
                        "fx_haircut_addon": 0.08,
                    }
                ],
                "default_haircut": None,
            })
        )

    # H6: OtcMarginSpec.cleared has zero VM MTA & rejects blank ccp / blank curve; JPY CSA scaled.
    cleared = json.loads(OtcMarginSpec.cleared("LCH", "USD", "USD-OIS").to_json())
    assert cleared["csa"]["vm_params"]["mta"]["amount"] == "0"
    with pytest.raises(ValueError, match="CCP"):
        OtcMarginSpec.cleared("", "USD", "USD-OIS")
    with pytest.raises(ValueError, match="curve"):
        OtcMarginSpec.cleared("LCH", "USD", "")

    jpy = json.loads(CsaSpec.regulatory("JPY", "JPY-CSA", "JPY-TONA").to_json())
    assert jpy["vm_params"]["mta"]["amount"] == "70000000"
    assert jpy["vm_params"]["rounding"]["amount"] == "1000000"
    assert jpy["im_params"]["threshold"]["amount"] == "7000000000"

    # H9: Credit tenors restricted to 5 points and fx_vega rejects same-currency pairs.
    for bad_tenor in ("2W", "6M", "15Y", "30Y"):
        s = SimmSensitivities("USD")
        s.add_credit_qualifying_delta("financial", "BANK_A", bad_tenor, 100.0)
        with pytest.raises(ValueError, match="credit_qualifying"):
            s.validate()
    same_fx = SimmSensitivities("USD")
    same_fx.add_fx_vega("USD", "USD", 100.0)
    with pytest.raises(ValueError, match="fx_vega"):
        same_fx.validate()

    # H9 + B8: Overlay rejects unknown top-level section, zero schedule mpor_days, and zero CQ threshold.
    with pytest.raises(ValueError, match="unknown_section"):
        SimmCalculator.from_finstack_config("v2_6", _margin_overlay({"unknown_section": {}}))
    simm_path = Path(__file__).resolve().parents[2] / "finstack-quant/margin/data/margin/simm.v1.json"
    simm_section = json.loads(simm_path.read_text(encoding="utf-8"))
    simm_section["entries"][0]["record"]["cq_concentration_thresholds"]["financial"] = 0.0
    with pytest.raises(ValueError, match="cq_concentration_thresholds"):
        SimmCalculator.from_finstack_config("v2_6", _margin_overlay({"simm": simm_section}))
    with pytest.raises(ValueError, match=r"defaults\.vm\.mta"):
        CsaSpec.regulatory(
            "USD",
            "CSA-BAD",
            "USD-OIS",
            _margin_overlay({"defaults": {"defaults": {"vm": {"mta": -1.0}}}}),
        )


def test_schedule_im_half_ulp_permutation_determinism() -> None:
    """H2: Schedule IM gross_by_class and NGR MtM reductions are exact across permutations."""
    calc = ScheduleImCalculator.from_registry_id("bcbs_iosco")
    as_of = dt.date(2025, 1, 15)
    # Gross-by-class exact Decimal sum (precomputed 10Y IR notionals; 4% weight, NGR = 1.0 -> 9007199254740993).
    gross_notionals = [225_179_981_368_524_800.0, 25.0, *([2.5e-15] * 6)]
    gross_positions = [(100.0, notional, "interest_rate", 10.0) for notional in gross_notionals]
    gross_fwd = calc.calculate_netting_set_with_ngr(gross_positions, "USD", as_of)
    gross_rev = calc.calculate_netting_set_with_ngr(list(reversed(gross_positions)), "USD", as_of)
    assert gross_fwd is not None
    assert gross_rev is not None
    assert json.loads(gross_fwd.to_json())["amount"]["amount"] == "9007199254740993"
    assert gross_fwd.to_json() == gross_rev.to_json()

    # mtms / positive_mtms exact Decimal via NGR (9 equity positions at 15% => 135_000 gross, NGR = 0.5 => 94_500).
    ngr_positive_mtms = [9_007_199_254_740_992.0, 2.0, *([1e-16] * 6)]
    ngr_positions = [
        *((v, 100_000.0, "equity", 1.0) for v in ngr_positive_mtms),
        (-4_503_599_627_370_497.0, 100_000.0, "equity", 1.0),
    ]
    ngr_fwd = calc.calculate_netting_set_with_ngr(ngr_positions, "USD", as_of)
    ngr_rev = calc.calculate_netting_set_with_ngr(list(reversed(ngr_positions)), "USD", as_of)
    assert ngr_fwd is not None
    assert ngr_rev is not None
    assert json.loads(ngr_fwd.to_json())["amount"]["amount"] == "94500"
    assert ngr_fwd.to_json() == ngr_rev.to_json()


def test_collateral_concentration_half_ulp_split_lot_and_overflow_validation() -> None:
    """H2/B6: split-lot collateral concentration is bit-invariant and maps overflows to ValueError."""
    terms = [1.0, 2.0**-53, 2.0**-106, 2.0**-106, 2.0**-106]
    fwd = [*[("corporate_bonds", val) for val in terms], ("cash", 1.0)]
    rev = list(reversed(fwd))
    expected_fraction_bits = 0x3FE0000000000001

    def _f64_bits(value: float) -> int:
        return int(struct.unpack("!Q", struct.pack("!d", value))[0])

    for limit in (0.50, 0.30):
        schedule = EligibleCollateralSchedule.from_json(
            json.dumps({
                "eligible": [
                    {"asset_class": "cash", "haircut": 0.0, "fx_haircut_addon": 0.08},
                    {
                        "asset_class": "corporate_bonds",
                        "min_rating": "BBB",
                        "haircut": 0.04,
                        "fx_haircut_addon": 0.08,
                        "concentration_limit": limit,
                    },
                ],
                "default_haircut": None,
            })
        )
        fwd_rows = schedule.check_concentration_limits(fwd).to_records()
        rev_rows = schedule.check_concentration_limits(rev).to_records()
        assert len(fwd_rows) == 1
        assert len(rev_rows) == 1
        assert fwd_rows[0]["asset_class"] == "corporate_bonds"
        assert _f64_bits(float(fwd_rows[0]["fraction"])) == expected_fraction_bits
        assert _f64_bits(float(rev_rows[0]["fraction"])) == expected_fraction_bits

    f64_max = sys.float_info.max
    overflow_schedule = EligibleCollateralSchedule.from_json(
        json.dumps({
            "eligible": [
                {"asset_class": "cash", "haircut": 0.0, "fx_haircut_addon": 0.08},
                {
                    "asset_class": "corporate_bonds",
                    "min_rating": "BBB",
                    "haircut": 0.04,
                    "fx_haircut_addon": 0.08,
                    "concentration_limit": 0.50,
                },
            ],
            "default_haircut": None,
        })
    )
    for overflow_allocations in (
        [("corporate_bonds", f64_max), ("corporate_bonds", 1e292)],
        [("corporate_bonds", f64_max), ("corporate_bonds", 5e291), ("corporate_bonds", 5e291)],
        [("cash", f64_max), ("corporate_bonds", 1e292)],
        [("cash", f64_max), ("corporate_bonds", 5e291), ("corporate_bonds", 5e291)],
    ):
        with pytest.raises(ValueError, match="overflow") as exc_info:
            overflow_schedule.check_concentration_limits(overflow_allocations)
        assert type(exc_info.value) is ValueError


def test_slice5_metrics_wire_precision_and_combined_collateral_haircuts() -> None:
    """Slice 5 (H10, H4, H5): metric strict wire/bounds, exact Decimal at 1e16+0.01, and combined haircut <= 1.0."""
    # H4: exact Decimal precision at $1e16 + $0.01 via JSON wire constructors.
    util = MarginUtilization.from_json(
        json.dumps({
            "posted": {"amount": "10000000000000000.00", "currency": "USD"},
            "required": {"amount": "10000000000000000.01", "currency": "USD"},
        })
    )
    assert not util.is_adequate()
    assert json.loads(util.shortfall().to_json()) == {"amount": "0.01", "currency": "USD"}

    excess_1e16 = ExcessCollateral.from_json(
        json.dumps({
            "collateral_value": {"amount": "10000000000000000.01", "currency": "USD"},
            "required_value": {"amount": "10000000000000000.00", "currency": "USD"},
            "excess": {"amount": "0.01", "currency": "USD"},
        })
    )
    assert excess_1e16.has_excess()
    assert not excess_1e16.has_shortfall()
    assert json.loads(excess_1e16.excess.to_json()) == {"amount": "0.01", "currency": "USD"}

    # H4: constructor input validation on ExcessCollateral, MarginFundingCost, Haircut01.
    with pytest.raises(ValueError, match="nonnegative"):
        ExcessCollateral(-1.0, 100.0, "USD")
    with pytest.raises(ValueError, match="nonnegative"):
        ExcessCollateral(100.0, -1.0, "USD")
    with pytest.raises(ValueError, match="nonnegative"):
        MarginFundingCost(-1.0, 0.05, 0.03, "USD")
    with pytest.raises(ValueError, match="funding_rate"):
        MarginFundingCost(100.0, float("nan"), 0.03, "USD")
    with pytest.raises(ValueError, match="year_fraction"):
        MarginFundingCost(100.0, 0.05, 0.03, "USD").cost_for_period(-0.5)
    with pytest.raises(ValueError, match="nonnegative"):
        Haircut01(-1.0, 0.02, "USD")
    for bad_hc in (-0.01, 1.01, float("nan"), float("inf")):
        with pytest.raises(ValueError, match="current_haircut"):
            Haircut01(100.0, bad_hc, "USD")

    # H10: unknown fields and tampered derived fields rejected on ExcessCollateral, MarginFundingCost, Haircut01.
    ex_wire = json.loads(ExcessCollateral(120.0, 100.0, "USD").to_json())
    with pytest.raises(ValueError, match="unknown field"):
        ExcessCollateral.from_json(json.dumps(ex_wire | {"extra": 1}))
    with pytest.raises(ValueError, match="excess"):
        ExcessCollateral.from_json(json.dumps(ex_wire | {"excess": {"amount": "21", "currency": "USD"}}))

    fc_wire = json.loads(MarginFundingCost(10_000_000.0, 0.05, 0.03, "USD").to_json())
    with pytest.raises(ValueError, match="unknown field"):
        MarginFundingCost.from_json(json.dumps(fc_wire | {"extra": 1}))
    with pytest.raises(ValueError, match="annual_cost"):
        MarginFundingCost.from_json(json.dumps(fc_wire | {"annual_cost": {"amount": "199999", "currency": "USD"}}))

    h01_wire = json.loads(Haircut01(5_000_000.0, 0.02, "USD").to_json())
    with pytest.raises(ValueError, match="unknown field"):
        Haircut01.from_json(json.dumps(h01_wire | {"extra": 1}))
    with pytest.raises(ValueError, match="pv_change"):
        Haircut01.from_json(json.dumps(h01_wire | {"pv_change": {"amount": "501", "currency": "USD"}}))

    # H5: combined haircut 0.92 + 0.08 accepted, 0.95 + 0.08 rejected across schedule & CSA.
    boundary_schedule = EligibleCollateralSchedule.from_json(
        json.dumps({
            "eligible": [{"asset_class": "government_bonds", "haircut": 0.92, "fx_haircut_addon": 0.08}],
            "default_haircut": None,
        })
    )
    assert boundary_schedule.haircut_for(CollateralAssetClass.GOVERNMENT_BONDS) == 0.92

    bad_schedule_payload = {
        "eligible": [{"asset_class": "government_bonds", "haircut": 0.95, "fx_haircut_addon": 0.08}],
        "default_haircut": None,
    }
    with pytest.raises(ValueError, match="fx_haircut_addon"):
        EligibleCollateralSchedule.from_json(json.dumps(bad_schedule_payload))

    csa_wire = json.loads(CsaSpec.usd_regulatory("USD-OIS").to_json())
    csa_wire["eligible_collateral"] = bad_schedule_payload
    with pytest.raises(ValueError, match="fx_haircut_addon"):
        CsaSpec.from_json(json.dumps(csa_wire))

    # H5 (CH2-1): monotonic combined-haircut validation for scale > 28 f64 operands.
    for haircut, fx_addon in (
        (0.9999999999999999, 2.220446049250313e-16),
        (2.220446049250313e-16, 0.9999999999999999),
        (0.9999999999999999, 1.5000000000000002e-16),
        (1.0 - 2.0**-52, 3.0 * 2.0**-53),
        (1.0 - 2.0**-44, 2.0**-44 + 2.0**-53),
        (0.9999999999999999, 1.1102230246251568e-16),
    ):
        payload = {
            "eligible": [
                {
                    "asset_class": "government_bonds",
                    "haircut": haircut,
                    "fx_haircut_addon": fx_addon,
                }
            ],
            "default_haircut": None,
        }
        with pytest.raises(ValueError, match="fx_haircut_addon"):
            EligibleCollateralSchedule.from_json(json.dumps(payload))
        csa_wire["eligible_collateral"] = payload
        with pytest.raises(ValueError, match="fx_haircut_addon"):
            CsaSpec.from_json(json.dumps(csa_wire))

    for haircut, fx_addon in (
        (0.9999999999999999, 1e-16),
        (0.9999999999999999, 9.999999999999999e-17),
        (0.5, 1e-30),
    ):
        payload = {
            "eligible": [
                {
                    "asset_class": "government_bonds",
                    "haircut": haircut,
                    "fx_haircut_addon": fx_addon,
                }
            ],
            "default_haircut": None,
        }
        accepted_schedule = EligibleCollateralSchedule.from_json(json.dumps(payload))
        assert accepted_schedule.haircut_for(CollateralAssetClass.GOVERNMENT_BONDS) == haircut
        csa_wire["eligible_collateral"] = payload
        accepted_csa = CsaSpec.from_json(json.dumps(csa_wire))
        assert accepted_csa.validate() is None


def test_slice7_schedule_im_ngr_simm_scaled_to_currency_and_fx_vega_overlay() -> None:
    """Slice 7 (B5, H7, M1): Schedule NGR=1 on zero positive MtM, strict scaled_to_currency, fx_vega_correlation overlay."""
    as_of = dt.date(2025, 1, 15)

    # B5: Schedule IM retains 100% gross IM when positive_mtm == 0 (all-negative or all-zero),
    # while net-negative books WITH a positive mark still apply NGR = 0 (40% gross IM).
    sched = ScheduleImCalculator.from_registry_id("bcbs_iosco")
    for marks, expected in [
        ((-100.0, -60.0), 160_000.0),
        ((0.0, 0.0), 160_000.0),
        ((100.0, -200.0), 64_000.0),
        ((100.0, -60.0), 102_400.0),
    ]:
        res = sched.calculate_netting_set_with_ngr(
            [(marks[0], 1_000_000.0, "interest_rate", 1.0), (marks[1], 1_000_000.0, "equity", 1.0)],
            "USD",
            as_of,
        )
        assert res is not None
        assert res.amount.amount == pytest.approx(expected, abs=1e-6)

    # H7: SimmSensitivities.scaled_to_currency strict validation and cross-currency fx_delta rejection.
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "5Y", 1_000.0)
    sens.add_curvature(SimmCurvatureSensitivity("equity", "residual", "AAPL", "1Y", 200.0))
    scaled = sens.scaled_to_currency("EUR", 0.9)
    assert scaled.base_currency == "EUR"
    assert scaled.total_ir_delta() == pytest.approx(900.0, abs=1e-12)

    with_fx = SimmSensitivities("USD")
    with_fx.add_ir_delta("USD", "5Y", 1_000.0)
    with_fx.add_fx_delta("EUR", 500.0)
    same = with_fx.scaled_to_currency("USD", 1.0)
    assert same.base_currency == "USD"
    assert same.total_ir_delta() == pytest.approx(1_000.0, abs=1e-12)

    with pytest.raises(ValueError, match="fx_delta"):
        with_fx.scaled_to_currency("EUR", 0.9)
    with pytest.raises(ValueError, match=r"fx_rate == 1\.0"):
        with_fx.scaled_to_currency("USD", 999.0)
    for bad_rate in (0.0, -1.0, float("nan"), float("inf")):
        with pytest.raises(ValueError, match="finite and positive"):
            sens.scaled_to_currency("EUR", bad_rate)

    ovf = SimmSensitivities("USD")
    ovf.add_ir_delta("USD", "5Y", 1e308)
    with pytest.raises(ValueError, match="overflow"):
        ovf.scaled_to_currency("EUR", 2.0)

    udf = SimmSensitivities("USD")
    udf.add_ir_delta("USD", "5Y", 1e-300)
    with pytest.raises(ValueError, match="underflow"):
        udf.scaled_to_currency("EUR", 1e-30)

    # M1: Overlay-parameterizable fx_vega_correlation controls FX vega & curvature independently of FX delta.
    simm_path = Path(__file__).resolve().parents[2] / "finstack-quant/margin/data/margin/simm.v1.json"
    base_simm = json.loads(simm_path.read_text(encoding="utf-8"))

    def _overlay_calc(fx_vega_rho: float, fx_delta_rho: float = 0.50) -> SimmCalculator:
        sec = json.loads(json.dumps(base_simm))
        sec["entries"][0]["record"]["fx_vega_correlation"] = fx_vega_rho
        sec["entries"][0]["record"]["fx_intra_bucket_correlation"] = fx_delta_rho
        return SimmCalculator.from_finstack_config("v2_6", _margin_overlay({"simm": sec}))

    fx_vega = SimmSensitivities("USD")
    fx_vega.add_fx_vega("EUR", "USD", 100_000.0)
    fx_vega.add_fx_vega("USD", "JPY", 100_000.0)
    assert SimmCalculator("v2_6").calculate_from_sensitivities(fx_vega, "USD", as_of).amount.amount == pytest.approx(
        47_388.91009508447, abs=1e-6
    )
    assert _overlay_calc(0.80).calculate_from_sensitivities(fx_vega, "USD", as_of).amount.amount == pytest.approx(
        51_911.950069324106, abs=1e-6
    )
    assert _overlay_calc(0.00).calculate_from_sensitivities(fx_vega, "USD", as_of).amount.amount == pytest.approx(
        38_692.88306652787, abs=1e-6
    )
    assert _overlay_calc(-0.75).calculate_from_sensitivities(fx_vega, "USD", as_of).amount.amount == pytest.approx(
        19_346.441533263933, abs=1e-6
    )

    three_pairs = SimmSensitivities("USD")
    three_pairs.add_fx_vega("EUR", "USD", 100_000.0)
    three_pairs.add_fx_vega("USD", "JPY", 100_000.0)
    three_pairs.add_fx_vega("GBP", "USD", 100_000.0)
    with pytest.raises(ValueError, match="positive semi-definite"):
        _overlay_calc(-0.75).calculate_from_sensitivities(three_pairs, "USD", as_of)

    fx_curv = SimmSensitivities("USD")
    fx_curv.add_curvature(SimmCurvatureSensitivity("fx", "fx", "EUR/USD", "2W", 1_000.0))
    fx_curv.add_curvature(SimmCurvatureSensitivity("fx", "fx", "USD/JPY", "2W", 1_000.0))
    assert _overlay_calc(0.80).calculate_from_sensitivities(fx_curv, "USD", as_of).amount.amount == pytest.approx(
        6_102.615893582854, abs=1e-6
    )

    # Decoupling: fx_vega_correlation overlay leaves FX_Delta unchanged (740.0).
    fx_delta = SimmSensitivities("USD")
    fx_delta.add_fx_delta("EUR", 100.0)
    fx_delta.add_fx_delta("JPY", -100.0)
    assert _overlay_calc(0.80, 0.50).calculate_from_sensitivities(
        fx_delta, "USD", as_of
    ).amount.amount == pytest.approx(740.0, abs=1e-8)
    assert _overlay_calc(0.50, 0.20).calculate_from_sensitivities(fx_vega, "USD", as_of).amount.amount == pytest.approx(
        47_388.91009508447, abs=1e-6
    )

    with pytest.raises(ValueError, match="fx_vega_correlation"):
        _overlay_calc(1.5)
    missing_sec = json.loads(json.dumps(base_simm))
    del missing_sec["entries"][0]["record"]["fx_vega_correlation"]
    with pytest.raises(ValueError, match="fx_vega_correlation"):
        SimmCalculator.from_finstack_config("v2_6", _margin_overlay({"simm": missing_sec}))


def test_schedule_im_from_registry_id_unknown_raises_key_error() -> None:
    with pytest.raises(KeyError):
        ScheduleImCalculator.from_registry_id("nope")


def test_simm_all_six_risk_class_curvature_breakdown_keys() -> None:
    sens = SimmSensitivities("USD")
    sens.add_curvature(SimmCurvatureSensitivity("interest_rate", "USD", "OIS", "1Y", 1_000.0, risk_tenor="5Y"))
    sens.add_curvature(
        SimmCurvatureSensitivity("credit_qualifying", "sovereign", "ACME", "1Y", 1_000.0, risk_tenor="5Y")
    )
    sens.add_curvature(
        SimmCurvatureSensitivity("credit_non_qualifying", "residual", "RMBS", "1Y", 1_000.0, risk_tenor="5Y")
    )
    sens.add_curvature(SimmCurvatureSensitivity("equity", "residual", "AAPL", "1Y", 1_000.0))
    sens.add_curvature(SimmCurvatureSensitivity("fx", "fx", "EUR/USD", "1Y", 1_000.0))
    sens.add_curvature(SimmCurvatureSensitivity("commodity", "1", "CL", "1Y", 1_000.0))

    result = SimmCalculator("v2_6").calculate_from_sensitivities(sens, "USD", dt.date(2025, 1, 15))
    expected_keys = [
        "Commodity_Curvature",
        "Credit_NonQualifying_Curvature",
        "Credit_Qualifying_Curvature",
        "Equity_Curvature",
        "FX_Curvature",
        "IR_Curvature",
    ]
    assert result.breakdown_keys() == expected_keys
    assert result.simm_detail is not None
    detail_components = sorted(component["component"] for component in result.simm_detail["components"])
    assert detail_components == expected_keys
    for key in expected_keys:
        component_im = result.breakdown_amount(key)
        assert component_im is not None
        assert component_im.amount > 0.0
        assert str(component_im.currency) == "USD"
