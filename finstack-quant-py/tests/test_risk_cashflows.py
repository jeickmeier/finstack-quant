"""Independent cash-flow references shared with the WASM risk_cashflows suite."""

from __future__ import annotations

import json
from pathlib import Path
from typing import TYPE_CHECKING

import pytest

from finstack_quant.cashflows import build_cashflow_schedule
from finstack_quant.cashflows.builder import (
    DefaultModelSpec,
    PrepaymentModelSpec,
    monthly_to_annual,
)
from finstack_quant.core.cashflow import CFKind
from finstack_quant.core.market_data import ForwardCurve, MarketContext, ScalarTimeSeries
from finstack_quant.valuations.instruments import instrument_cashflows, price_instrument

if TYPE_CHECKING:
    from finstack_quant._wire.cashflows import CashflowScheduleBuildSpec

BASE = "2025-01-06"
EXAMPLES = Path(__file__).parents[2] / "finstack-quant/valuations/tests/instruments/json_examples"


def _market() -> MarketContext:
    wire = json.loads((Path(__file__).parent / "fixtures/term_loan_cross_host.json").read_text())["market"]
    return MarketContext.from_json(json.dumps(wire))


def _overnight(start: str, end: str) -> CashflowScheduleBuildSpec:
    return {
        "notional": {"initial": {"amount": "1000000", "currency": "USD"}, "amort": "none", "opening_date": start},
        "principal_exchange": "initial_and_final",
        "issue_date": start,
        "maturity": end,
        "coupon_program": [
            {
                "kind": "floating",
                "spec": {
                    "coupon_type": "cash",
                    "schedule": {
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "act_360",
                        "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only",
                        "stub": "short_back",
                        "grid": "natural",
                        "payment_lag_days": 0,
                        "adjust_accrual_dates": False,
                    },
                    "rate_spec": {
                        "index_id": "TEST-ON",
                        "forward_curve_id": "TEST-ON",
                        "spread_bp": "0",
                        "gearing": "1",
                        "gearing_includes_spread": True,
                        "overnight_index_constraints": "daily",
                        "reset_lag_days": 0,
                        "compounding": "simple_average",
                        "overnight_basis": "act_360",
                    },
                },
            }
        ],
    }


def test_observed_fixings_and_act365f_projection_on_act360() -> None:
    market = MarketContext().insert(ForwardCurve.flat("TEST-ON", BASE, 0.04, "act_365f"))
    with pytest.raises(ValueError, match="FIXING:TEST-ON"):
        build_cashflow_schedule(_overnight("2025-01-03", "2025-01-04"), market, BASE)
    market.insert_series(ScalarTimeSeries("FIXING:TEST-ON", [("2025-01-03", 0.041), (BASE, 0.042)], "step", "error"))
    published = market.with_published_fixings(BASE, ["TEST-ON"])
    # Same daily deposit as Rust overnight_projection_converts_curve_basis_but_preserves_observed_fixings.
    # Only the future observation converts a continuous ACT/365F quote to ACT/360.
    for start, end, rate in [
        ("2025-01-03", "2025-01-04", 0.041),
        (BASE, "2025-01-07", 0.042),
        ("2025-01-07", "2025-01-08", 0.03945421662991808),
    ]:
        schedule = build_cashflow_schedule(_overnight(start, end), published, BASE)
        (coupon,) = [flow for flow in schedule.get_flows() if flow.kind == CFKind.FLOATING]
        assert coupon.date.isoformat() == end
        assert coupon.rate == pytest.approx(rate, abs=1e-12)


# 120-digit Decimal, exact binary64 projection factors on either side of par.
@pytest.mark.parametrize(
    ("factor", "rate"), [(0.9999999999999999, 3.996802888650564e-14), (1.0000000000000002, -7.993605777301126e-14)]
)
def test_adjacent_overnight_factors_and_projection_limit(factor: float, rate: float) -> None:
    curve = ForwardCurve(
        "TEST-ON",
        BASE,
        [(0.0, 1.0), (0.0027397260273972603, factor)],
        day_count="act_365f",
        interp="linear",
        extrapolation="error",
    )
    market = MarketContext().insert(curve)
    # The curve projects the full ACT/360 deposit. Both shortest rates
    # need 29 decimal places, outside the admission domain of CASHFLOWS-007 §8.
    assert curve.rate_between_dates(BASE, "2025-01-07", 0.002777777777777778) == pytest.approx(rate, abs=3e-28)
    with pytest.raises(ValueError, match="overnight input must be finite and representable as Decimal"):
        build_cashflow_schedule(_overnight(BASE, "2025-01-07"), market, BASE)
    with pytest.raises(ValueError, match="exceeds maximum knot"):
        build_cashflow_schedule(_overnight("2025-01-07", "2025-01-08"), market, BASE)


# Decimal(120) on the exact binary64 factors, one ACT/360 day. These small
# discounts and premiums have an admissible growth and quote. Four binary64
# ulps cover division and annualization at this rate magnitude.
@pytest.mark.parametrize(
    ("factor", "rate"), [(0.999999999999, 3.5999203618111624e-10), (1.000000000001, -3.600320042092827e-10)]
)
def test_near_par_overnight_factors_reach_the_coupon(factor: float, rate: float) -> None:
    curve = ForwardCurve(
        "TEST-ON",
        BASE,
        [(0.0, 1.0), (0.0027397260273972603, factor)],
        day_count="act_365f",
        interp="linear",
        extrapolation="error",
    )
    schedule = build_cashflow_schedule(_overnight(BASE, "2025-01-07"), MarketContext().insert(curve), BASE)
    (coupon,) = [flow for flow in schedule.get_flows() if flow.kind == CFKind.FLOATING]
    assert coupon.date.isoformat() == "2025-01-07"
    assert coupon.rate == pytest.approx(rate, abs=2.1e-25)


def _level_payment(rate: str, periods: int) -> CashflowScheduleBuildSpec:
    return {
        "notional": {
            "opening_date": "2025-01-15",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": {"level_payment": {"amortization_periods": periods}},
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2025-04-15",
        "coupon_program": [
            {
                "kind": "fixed",
                "spec": {
                    "coupon_type": "cash",
                    "rate": rate,
                    "schedule": {
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "act_360",
                        "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only",
                        "stub": "short_back",
                        "grid": "natural",
                        "payment_lag_days": 0,
                        "adjust_accrual_dates": False,
                    },
                },
            }
        ],
    }


# Independent 120-digit annuity over the 20 ACT/360 quarters from January 15, 2025.
@pytest.mark.parametrize(
    ("rate", "interest", "principal", "balloon"),
    [
        ("0", 0.0, 50000.0, 950000.0),
        ("0.000000000002", 0.0000005, 49999.99999976601, 950000.000000234),
        ("0.05", 12500.0, 44414.71783344695, 955585.2821665531),
    ],
)
def test_synthetic_tail_service(rate: str, interest: float, principal: float, balloon: float) -> None:
    funding, coupon, amortization, redemption = build_cashflow_schedule(_level_payment(rate, 20)).get_flows()
    for flow, kind, day, amount in [
        (funding, CFKind.NOTIONAL, "2025-01-15", -1000000.0),
        (coupon, CFKind.FIXED, "2025-04-15", interest),
        (amortization, CFKind.AMORTIZATION, "2025-04-15", principal),
        (redemption, CFKind.NOTIONAL, "2025-04-15", balloon),
    ]:
        assert flow.kind == kind
        assert flow.date.isoformat() == day
        assert flow.amount.amount == pytest.approx(amount, rel=2e-15, abs=0.0)


def test_level_payment_rejects_zero_periods() -> None:
    with pytest.raises(ValueError, match="amortization_periods must be strictly positive"):
        build_cashflow_schedule(_level_payment("0.05", 0))


def _loan_measures(face: str, coupon: str, fee: str) -> dict[str, float]:
    loan = json.loads((EXAMPLES / "term_loan.json").read_text())
    loan["instrument"]["spec"].update({
        "issue_date": "2024-01-01",
        "maturity": "2025-01-01",
        "frequency": {"count": 6, "unit": "months"},
        "business_day_convention": "unadjusted",
        "yield_basis": "act_365f",
        "day_count": "act_365f",
        "amortization": "none",
        "notional_limit": {"amount": face, "currency": "USD"},
        "rate": {"fixed": {"rate": coupon}},
        "upfront_fee": {"amount": {"amount": fee, "currency": "USD"}},
        "oid_eir": {"integral_fees": ["upfront_and_origination"]},
    })
    result = price_instrument(
        loan,
        _market(),
        "2024-01-01",
        "discounting",
        ["oid_eir_rate", "effective_interest_adjustment"],
    )
    return json.loads(result.to_json())["measures"]


def test_effective_interest_uses_net_funding_and_dated_carrying_amounts() -> None:
    # Offline Decimal(120) bisection on USD 980k funded, coupons for 182 and
    # 184 ACT/365F days. USD tolerances propagate the 1e-12 log-root budget.
    measures = _loan_measures("1000000", "0.04", "20000")
    assert measures["oid_eir_rate"] == pytest.approx(0.061786388820620215, abs=1e-12)
    assert measures["effective_interest_adjustment"] == pytest.approx(20000.0, abs=1e-6)
    assert measures["effective_interest_adjustment::2024-07-01"] == pytest.approx(9793.456312223128, abs=1e-6)
    assert measures["effective_interest_adjustment::2025-01-01"] == pytest.approx(10206.543687776872, abs=1e-6)
    assert measures["oid_eir_carrying_value::2024-07-01"] == pytest.approx(989793.4563122231, abs=1e-6)
    assert measures["oid_eir_carrying_value::2025-01-01"] == pytest.approx(0.0, abs=1e-6)


def test_tiny_discount_keeps_both_interest_income_rows() -> None:
    # A zero coupon isolates interest income. Net funding is one binary64
    # step below USD 2^20. Decimal(120) powers use the 182/366 and 184/366 spans.
    measures = _loan_measures("1048576", "0", "0.00000000011641532182693481")
    assert measures["oid_eir_rate"] == pytest.approx(1.1071896283830114e-16, abs=4e-31)
    assert measures["effective_interest_adjustment"] == pytest.approx(1.1641532182693481e-10, abs=4e-25)
    assert measures["effective_interest_adjustment::2024-07-01"] == pytest.approx(5.788958626366704e-11, abs=2e-25)
    assert measures["effective_interest_adjustment::2025-01-01"] == pytest.approx(5.852573556326778e-11, abs=2e-25)
    assert measures["oid_eir_carrying_value::2024-07-01"] == 1048575.9999999999
    assert measures["oid_eir_carrying_value::2025-01-01"] == 0.0


# Rust monthly_principal_matches_independent_annuity_balances, 85-digit
# balances on USD 100m. Zero CPR isolates scheduled principal in the ledger.
@pytest.mark.parametrize(
    ("wac", "principal"),
    [
        (0.045, 131685.3098258807),
        (0.0, 277777.77777777775),
        (1.2e-14, 277777.7777777279),
    ],
)
def test_mortgage_first_scheduled_principal(wac: float, principal: float) -> None:
    pool = json.loads((EXAMPLES / "agency_mbs_passthrough.json").read_text())
    pool["instrument"]["spec"].pop("last_paid_accrual_end", None)
    pool["instrument"]["spec"].pop("factor_vintage", None)
    pool["instrument"]["spec"].update({
        "original_face": {"amount": "100000000", "currency": "USD"},
        "current_face": {"amount": "100000000", "currency": "USD"},
        "issue_date": "2024-01-01",
        "maturity": "2054-01-01",
        "wam_months": 360,
        "prepayment_spec": {"curve": "constant", "cpr": 0.0},
        "payment_rule": {
            "month_offset": 1,
            "payment_day": {"exact_day": 25},
            "business_day_convention": "following",
            "calendar_id": "usny",
        },
        "servicing_fee_bp": 0.0,
        "guarantee_fee_bp": 0.0,
        "coupon": wac,
        "wac": wac,
    })
    schedule = instrument_cashflows(pool, _market(), "2024-01-01", "discounting")
    first = next(row for row in schedule.flows if row["kind"] == "amortization")
    assert first["date"] == "2024-02-26"
    assert first["prepayment_smm"] == 0.0
    assert first["amount"] == pytest.approx(principal, abs=1e-8)


# Decimal(120) survival roots from exact binary64 probabilities, no round trips.
@pytest.mark.parametrize(("annual", "monthly"), [(0.06, 0.005143012831822946), (1.2e-19, 1.0000000000000001e-20)])
def test_monthly_default_and_prepayment_rates(annual: float, monthly: float) -> None:
    assert DefaultModelSpec.constant_cdr(annual).mdr(1, None) == pytest.approx(monthly, rel=2e-15, abs=0.0)
    assert PrepaymentModelSpec.constant_cpr(annual).smm(1) == pytest.approx(monthly, rel=2e-15, abs=0.0)


def test_annual_survival() -> None:
    assert monthly_to_annual(0.005) == pytest.approx(0.05837719308562418, abs=1e-16)
    assert monthly_to_annual(1e-20) == pytest.approx(1.1999999999999999e-19, abs=2e-34)
