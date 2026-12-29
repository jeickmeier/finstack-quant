"""Reference checks on the individual rows of margin reports.

Covers the audit detail exported on ``VmResult`` (threshold, MTA, rounding and
collateral steps), ``ImResult.simm_detail``, the per-bucket ``XvaResult`` rows
and ``FrtbSbaResult.scenario_breakdown``.
"""

from __future__ import annotations

import datetime as dt
import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, HazardCurve
from finstack_quant.margin import (
    CsaSpec,
    ExposureProfile,
    FrtbSbaEngine,
    FrtbSensitivities,
    FundingConfig,
    ImResult,
    ScheduleImCalculator,
    SimmCalculator,
    SimmSensitivities,
    VmCalculator,
    compute_bilateral_xva,
)


def _csa() -> CsaSpec:
    spec = json.loads(CsaSpec.usd_regulatory("USD-OIS").to_json())
    spec["id"] = "USD-AUDIT-CSA"
    spec["vm_params"]["threshold"]["amount"] = "300000"
    spec["vm_params"]["independent_amount"]["amount"] = "100000"
    spec["vm_params"]["mta"]["amount"] = "50000"
    spec["vm_params"]["rounding"]["amount"] = "10000"
    return CsaSpec.from_json(json.dumps(spec))


@pytest.mark.parametrize(
    ("exposure", "collateral", "expected_net", "expected_unrounded", "collect", "post"),
    [
        # 1,004,567 - 300,000 + 100,000 = 804,567 required; delivery rounds up.
        (1_004_567.0, 250_000.0, 804567.0, 554567.0, 560000.0, 0.0),
        # Same requirement against 1,200,000 held; the return rounds down.
        (1_004_567.0, 1_200_000.0, 804567.0, -395433.0, 0.0, 390000.0),
        # 20,000 short of the requirement is below the 50,000 MTA.
        (1_000_000.0, 780000.0, 800000.0, 20000.0, 0.0, 0.0),
    ],
)
def test_vm_result_exposes_every_step_of_the_call(
    exposure: float, collateral: float, expected_net: float, expected_unrounded: float, collect: float, post: float
) -> None:
    result = VmCalculator(_csa()).calculate(exposure, collateral, "USD", "2025-06-30")

    assert result.threshold.amount == pytest.approx(300_000.0)
    assert result.independent_amount.amount == pytest.approx(100_000.0)
    assert result.mta.amount == pytest.approx(50_000.0)
    assert result.rounding_increment.amount == pytest.approx(10_000.0)
    assert result.collateral_balance.amount == pytest.approx(collateral)

    assert result.gross_exposure.amount == pytest.approx(exposure)
    assert result.net_exposure.amount == pytest.approx(expected_net)
    assert result.unrounded_call.amount == pytest.approx(expected_unrounded)
    assert result.collect_amount.amount == pytest.approx(collect)
    assert result.post_amount.amount == pytest.approx(post)

    row = result.to_pandas().iloc[0]
    for name, expected in {
        "threshold": 300000.0,
        "independent_amount": 100000.0,
        "collateral_balance": collateral,
        "unrounded_call": expected_unrounded,
        "mta": 50000.0,
        "rounding_increment": 10000.0,
    }.items():
        assert row[name] == pytest.approx(expected)


def _simm_result() -> ImResult:
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "5Y", 100_000.0)
    sens.add_ir_delta("USD", "10Y", -60_000.0)
    sens.add_ir_delta("EUR", "5Y", 40_000.0)
    sens.add_equity_delta("AAPL", 250_000.0)
    sens.add_fx_delta("EUR", 75_000.0)
    return SimmCalculator("v2_6").calculate_from_sensitivities(sens, "USD", "2025-06-30")


def test_simm_detail_matches_independent_class_and_bucket_controls() -> None:
    result = _simm_result()
    detail = result.simm_detail

    assert detail is not None
    components = {c["component"]: c for c in detail["components"]}
    # ISDA SIMM 2.6 sections D, G, I and K. 5Y/10Y rho .95,
    # inter-currency .32 and IR/equity, IR/FX, equity/FX .07, .14, .39.
    expected = {"IR_Delta": 4167301.28500448, "Equity_Delta": 12500000.0, "FX_Delta": 555000.0}
    assert sorted(components) == result.breakdown_keys() == sorted(expected)
    assert result.amount.amount == pytest.approx(13684884.028315606, abs=1e-6)
    assert detail["mpor_scale"] == 1.0
    buckets = {
        "USD": (2814249.45589406, 2400000.0),
        "EUR": (2400000.0, 2400000.0),
        "fx": (555000.0, 555000.0),
        "AAPL": (12500000.0, 12500000.0),
    }
    rows = {
        ("USD", "5Y"): (100000.0, 60.0, 6000000.0),
        ("USD", "10Y"): (-60000.0, 60.0, -3600000.0),
        ("EUR", "5Y"): (40000.0, 60.0, 2400000.0),
        ("EUR", None): (75000.0, 7.4, 555000.0),
        ("AAPL", None): (250000.0, 50.0, 12500000.0),
    }
    actual_rows = {}
    actual_buckets = {}
    for label, component in components.items():
        breakdown = result.breakdown_amount(label)
        assert breakdown is not None
        assert breakdown.amount == pytest.approx(expected[label], abs=1e-6)
        assert component["margin"] == pytest.approx(expected[label], abs=1e-6)
        assert component["historical_volatility_ratio"] == 1.0
        for bucket in component["buckets"]:
            key = bucket["bucket"]
            assert key not in actual_buckets
            actual_buckets[key] = (bucket["k"], bucket["signed_sum"])
            assert actual_buckets[key] == pytest.approx(buckets[key], abs=1e-6)
            for row in bucket["weighted_sensitivities"]:
                factor = (row["risk_factor"], row.get("tenor"))
                assert factor not in actual_rows
                actual_rows[factor] = (row["sensitivity"], row["risk_weight"], row["weighted_sensitivity"])
                assert row["concentration_factor"] == 1.0
                assert actual_rows[factor] == pytest.approx(rows[factor], rel=1e-12)
    assert actual_rows.keys() == rows.keys()
    assert actual_buckets.keys() == buckets.keys()

    # Two currencies, with both USD tenors in the USD bucket.
    ir = components["IR_Delta"]
    assert sorted(b["bucket"] for b in ir["buckets"]) == ["EUR", "USD"]
    usd = next(b for b in ir["buckets"] if b["bucket"] == "USD")
    assert sorted(row["tenor"] for row in usd["weighted_sensitivities"]) == ["10Y", "5Y"]

    assert detail["risk_class_margins"] == pytest.approx(
        {"interest_rate": 4167301.28500448, "equity": 12500000.0, "fx": 555000.0}, rel=1e-12
    )


def test_simm_detail_is_absent_for_schedule_im() -> None:
    schedule = ScheduleImCalculator.from_registry_id("bcbs_iosco").calculate_for_notional(
        1_000_000, "USD", "interest_rate", 5.0, "2025-01-15"
    )
    assert schedule.simm_detail is None
    assert "simm_detail" not in json.loads(schedule.to_json())


def test_xva_rows_and_totals_against_endpoint_controls() -> None:
    base = dt.date(2025, 1, 1)
    discount = DiscountCurve(
        "USD-OIS",
        base,
        [(0.0, 1.0), (4.0, 0.8521437889662113)],
        interp="log_linear",
        extrapolation="extend",
        day_count="act_365f",
    )
    counterparty = HazardCurve("CPTY", base, [(1.0, 0.02), (30.0, 0.02)], recovery_rate=0.40, day_count="act_365f")
    own = HazardCurve("OWN", base, [(1.0, 0.03), (30.0, 0.03)], recovery_rate=0.40, day_count="act_365f")
    times = [0.0, 182.0 / 365.0, 1.0, 2.0, 3.0]
    profile = ExposureProfile(
        as_of=base,
        currency="USD",
        basis={"kind": "external", "source_id": "audit-row-check", "policy_id": "unsecured"},
        dates=["2025-01-01", "2025-07-02", "2026-01-01", "2027-01-01", "2028-01-01"],
        times=times,
        mtm_values=[5e5, 5e5, 4e5, 3e5, 2e5],
        epe=[8e5, 8e5, 7e5, 6e5, 5e5],
        ene=[3e5] * 5,
        diagnostics={"market_roll_failures": 0, "valuation_failures": 0, "total_time_points": 5},
    )

    result = compute_bilateral_xva(profile, counterparty, own, discount, 0.40, 0.35, FundingConfig(50.0, 30.0))

    # Curves use ACT/365F (Jul 2 at 182 days), funding uses the explicit time grid.
    # Flat 4% continuous discounting, 2%/3% independent hazards,
    # arithmetic endpoint averages and 50/30 bp funding in decimal units.
    # Relative tolerance covers binary64 discount interpolation.
    reference = {
        "cva": {
            "exposure_mid": [800000.0, 800000.0, 750000.0, 650000.0, 550000.0],
            "survival_probability": [
                1.0,
                0.9900769587737215,
                0.9801986733067553,
                0.9607894391523232,
                0.9417645335842487,
            ],
            "marginal_default_probability": [
                0.0,
                0.009923041226278517,
                0.00987828546696623,
                0.019409234154432076,
                0.019024905568074457,
            ],
            "discount_factor_mid": [
                1.0,
                0.9901261921473107,
                0.9705209117234723,
                0.9419528927694795,
                0.9050183915518966,
            ],
            "survival_weight": [1.0, 0.9925762122436252, 0.9777989790178794, 0.9561050335663784, 0.9278478594277384],
            "contribution": [0.0, 4681.01944383049, 4218.407817890711, 6817.227625990705, 5271.942013026138],
        },
        "dva": {
            "exposure_mid": [300000.0, 300000.0, 300000.0, 300000.0, 300000.0],
            "survival_probability": [
                1.0,
                0.9851524244872506,
                0.9704455335485082,
                0.9417645335842487,
                0.9139311852712282,
            ],
            "marginal_default_probability": [
                0.0,
                0.0148475755127494,
                0.014706890938742445,
                0.028680999964259435,
                0.027833348313020534,
            ],
            "discount_factor_mid": [
                1.0,
                0.9901261921473107,
                0.9705209117234723,
                0.9419528927694795,
                0.9050183915518966,
            ],
            "survival_weight": [1.0, 0.9950384793868607, 0.9851378160402384, 0.9704940562295392, 0.951276986368286],
            "contribution": [0.0, 2852.466673382783, 2741.936363471266, 5112.707701721526, 4672.663009779699],
        },
        "fva": {
            "dt": [0.0, 182.0 / 365.0, 183.0 / 365.0, 1.0, 1.0],
            "epe_mid": [800000.0, 800000.0, 750000.0, 650000.0, 550000.0],
            "ene_mid": [300000.0, 300000.0, 300000.0, 300000.0, 300000.0],
            "joint_survival_mid": [1.0, 0.9876515249064668, 0.9632667507160486, 0.9278942522073144, 0.882640315524684],
            "discount_factor_mid": [
                1.0,
                0.9901261921473107,
                0.9705209117234723,
                0.9419528927694795,
                0.9050183915518966,
            ],
            "contribution": [
                0.0,
                1511.5917229487977,
                1335.8403353031335,
                2053.976786369504,
                1477.7905795487648,
            ],
        },
    }
    assert result.dva_rows is not None
    assert result.fva_rows is not None
    for name, rows in (("cva", result.cva_rows), ("dva", result.dva_rows), ("fva", result.fva_rows)):
        assert [row["time"] for row in rows] == times
        for column, values in reference[name].items():
            assert [row[column] for row in rows] == pytest.approx(values, rel=1e-12, abs=1e-12)
    assert [row["loss_given_default"] for row in result.cva_rows] == [0.6] * 5
    assert [row["loss_given_default"] for row in result.dva_rows] == [0.65] * 5
    assert [row["funding_spread"] for row in result.fva_rows] == [0.005] * 5
    assert [row["funding_benefit_spread"] for row in result.fva_rows] == [0.003] * 5
    assert result.cva == pytest.approx(20988.596900738044, rel=1e-12)
    assert result.dva == pytest.approx(15379.773748355274, rel=1e-12)
    assert result.fva == pytest.approx(6379.1994241702, rel=1e-12)


def test_frtb_scenario_breakdown_covers_every_scenario() -> None:
    sens = FrtbSensitivities("USD")
    sens.add_girr_delta("USD", "USD-OIS", "5Y", 25_000.0)
    sens.add_girr_delta("USD", "USD-OIS", "10Y", -15_000.0)
    sens.add_equity_delta("ACME", 1, 12_000.0)

    result = FrtbSbaEngine().calculate(sens)
    breakdown = result.scenario_breakdown

    assert sorted(breakdown) == sorted(result.scenario_charges) == ["high", "low", "medium"]
    # MAR21.46 tenor correlation exp(-0.03), GIRR 1.1 and equity 55.
    for scenario, girr, total in [
        ("low", 13215.194157085158, 673215.1941570852),
        ("medium", 12158.152750509793, 672158.1527505098),
        ("high", 11000.0, 671000.0),
    ]:
        rows = breakdown[scenario]
        assert rows["delta_by_risk_class"] == pytest.approx({"girr": girr, "equity": 660000.0}, rel=1e-12)
        assert result.scenario_charges[scenario] == pytest.approx(total, rel=1e-12)
    assert result.binding_scenario == "low"
    assert result.delta_by_risk_class == pytest.approx({"girr": 13215.194157085158, "equity": 660000.0}, rel=1e-12)
