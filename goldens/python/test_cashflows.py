"""Goldens for ``finstack_quant.cashflows``."""

from __future__ import annotations

import datetime as dt
from decimal import Decimal
import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.cashflows import sculpt_debt
from finstack_quant.cashflows.builder import (
    AmortizationSpec,
    CashFlowSchedule,
    CouponType,
    DefaultModelSpec,
    FeeSpec,
    FixedCouponSpec,
    PrepaymentModelSpec,
    PrincipalExchange,
    RecoveryModelSpec,
    StepUpCouponSpec,
)
from finstack_quant.core.money import Money

from .fixtures import load

REFERENCES = load("cashflows/cashflows_independent.json")
SCULPTED = load("cashflows/sculpting_references.json")
SCULPTING_REQUESTS = json.loads(
    (Path(__file__).resolve().parents[2] / "finstack-quant-wasm/tests/facade/parity/sculpting_requests.json").read_text(
        encoding="utf-8"
    )
)

ISSUE = dt.date(2025, 1, 15)
SWITCH = dt.date(2026, 1, 15)
MATURITY = dt.date(2027, 1, 15)
SCHEDULE = {
    "frequency": {"count": 6, "unit": "months"},
    "day_count": "30_360",
    "business_day_convention": "following",
    "calendar_id": "weekends_only",
    "stub": "none",
    "grid": "natural",
    "adjust_accrual_dates": False,
    "payment_lag_days": 0,
}


def _usd(amount: float) -> Money:
    return Money(amount, "USD")


def _fixed(rate: str = "0.06") -> FixedCouponSpec:
    return FixedCouponSpec.from_json(json.dumps({"schedule": SCHEDULE, "coupon_type": "cash", "rate": rate}))


def _builder(amortization: AmortizationSpec = AmortizationSpec.NONE) -> Any:
    return (
        CashFlowSchedule
        .builder()
        .principal(_usd(1_000_000), ISSUE, ISSUE, MATURITY)
        .principal_exchange(PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(amortization)
    )


def _step_up() -> Any:
    spec = {
        "schedule": SCHEDULE,
        "coupon_type": "cash",
        "initial_rate": "0.05",
        "step_schedule": [["2026-01-15", "0.07"]],
    }
    return _builder().step_up_cf(StepUpCouponSpec.from_json(json.dumps(spec)))


def _windows() -> Any:
    return (
        _builder()
        .add_fixed_window(ISSUE, SWITCH, _fixed("0.04"))
        .add_fixed_window(SWITCH, MATURITY, _fixed("0.08"))
        .payment_splits_until([(SWITCH, CouponType.PIK), (MATURITY, CouponType.split("0.5"))])
    )


def _amortizing() -> Any:
    return (
        _builder(AmortizationSpec.linear_to(_usd(400_000)))
        .fixed_cf(_fixed())
        .fee(FeeSpec.fixed(dt.date(2025, 7, 15), _usd(2500)))
        .add_principal_event({
            "date": "2025-10-15",
            "payment_date": "2025-10-17",
            "delta": _usd(-100_000),
            "cash": _usd(100_000),
            "kind": "amortization",
        })
    )


CONTRACTS = {
    "builder.fixed_bond": lambda: _builder().fixed_cf(_fixed()),
    "builder.step_up": _step_up,
    "builder.windows_and_pik_program": _windows,
    "builder.payment_window": lambda: _builder().fixed_cf(_fixed()).add_payment_window(ISSUE, SWITCH, CouponType.PIK),
    "builder.amortizing_with_fee_and_event": _amortizing,
}


def _flows(schedule: CashFlowSchedule) -> list[dict[str, Any]]:
    return json.loads(schedule.to_json())["flows"]


@pytest.mark.parametrize("name", sorted(REFERENCES["amounts"]))
def test_contractual_schedule_amounts(name: str) -> None:
    flows = _flows(CONTRACTS[name]().build())
    assert [row["amount"]["amount"] for row in flows] == REFERENCES["amounts"][name]


def _prepayment_builder() -> Any:
    return _builder(AmortizationSpec.custom_principal([(dt.date(2025, 7, 15), _usd(250_000))])).add_principal_event({
        "date": "2025-04-15",
        "payment_date": "2025-04-17",
        "kind": "pre_payment",
        "delta": _usd(-100_000),
        "cash": _usd(100_000),
        "application_order": "forward_order",
    })


def test_prepayments_reduce_later_principal() -> None:
    schedule = (
        _prepayment_builder()
        .add_principal_event({
            "date": "2025-10-15",
            "payment_date": "2025-10-17",
            "kind": "pre_payment",
            "delta": _usd(-750_000),
            "cash": _usd(750_000),
        })
        .build()
    )
    rows = [
        [f["kind"], f["principal_date"], f["date"], f["principal_delta"]["amount"], f["amount"]["amount"]]
        for f in _flows(schedule)
    ]
    assert rows == REFERENCES["prepayments"]


def test_oversized_prepayment_is_rejected() -> None:
    builder = _prepayment_builder().add_principal_event({
        "date": "2025-10-15",
        "payment_date": "2025-10-17",
        "kind": "pre_payment",
        "delta": _usd(-900_000),
        "cash": _usd(900_000),
    })
    with pytest.raises(ValueError, match="outstanding balance negative"):
        builder.build()


def test_calendar_year_ladder_of_the_fixed_bond() -> None:
    rows = _builder().fixed_cf(_fixed()).build().calendar_year_ladder().to_records()
    assert len(rows) == len(REFERENCES["ladder"])
    for row, expected in zip(rows, REFERENCES["ladder"], strict=True):
        assert row["year"] == expected["year"]
        for column in ("principal_cash", "other_cash"):
            assert row["currency"] == expected[column]["currency"]
            assert row[column] == expected[column]["amount"]


DEFAULT_MODELS = [
    DefaultModelSpec.constant_cdr(0.03),
    DefaultModelSpec.sda_age(1.5),
    DefaultModelSpec.constant_cdr(0.02),
    DefaultModelSpec.vector([0.01, 0.02, 0.04]),
    DefaultModelSpec.cumulative_loss([0.5, 1.5, 2.0], 0.4),
    DefaultModelSpec.timing(0.1, [15, 30, 30, 15, 10]),
]
PREPAYMENT_MODELS = [
    PrepaymentModelSpec.constant_cpr(0.06),
    PrepaymentModelSpec.psa(1.5),
    PrepaymentModelSpec.psa(1.0),
    PrepaymentModelSpec.lockout(60, 0.1),
    PrepaymentModelSpec.abs(0.015),
    PrepaymentModelSpec.vector([0.02, 0.05, 0.08]),
]
FLAT_RECOVERY = RecoveryModelSpec.from_json(json.dumps({"curve": "constant", "rate": 0.4, "lag_months": 6}))
RECOVERY_MODELS = [FLAT_RECOVERY, RecoveryModelSpec.vector([0.7, 0.6, 0.55], 6)]


@pytest.mark.parametrize(
    ("models", "field", "months"),
    [
        (DEFAULT_MODELS, "mdr", (1, 12, 31, 90)),
        (PREPAYMENT_MODELS, "smm", (1, 12, 31, 90)),
        (RECOVERY_MODELS, "recovery_rate", (1, 2, 3, 12)),
    ],
    ids=["default", "prepayment", "recovery"],
)
def test_monthly_rates(models: list[Any], field: str, months: tuple[int, ...]) -> None:
    for i, (model, expected) in enumerate(zip(models, REFERENCES[field], strict=True)):
        if field == "mdr":
            # Original-par exposure at each fixture month, from the independent ledger.
            available = {4: (1.0, 0.95, 0.95, 0.95), 5: (1.0, 0.98625, 0.94, 0.9)}.get(i, (None, None, None, None))
            actual = [model.mdr(month, capacity) for month, capacity in zip(months, available, strict=True)]
        elif field == "recovery_rate":
            actual = [model.get_rate(month) for month in months]
        else:
            actual = [model.smm(month) for month in months]
        assert actual == pytest.approx(expected, abs=REFERENCES["rate_abs_tol"])


@pytest.mark.parametrize(("case", "tolerance"), [("lagged", 1e-9), ("tied", 1e-9), ("capitalizing", 1e-12)])
def test_sculpted_debt_service(case: str, tolerance: float) -> None:
    periods = sculpt_debt(SCULPTING_REQUESTS[case]).periods
    for actual, expected in zip(periods, SCULPTED[case], strict=True):
        assert actual["accrual_end"] == expected["end"]
        for field in expected.keys() - {"end"}:
            assert Decimal(actual[field]["amount"]) == pytest.approx(
                Decimal(str(expected[field])), abs=Decimal(str(tolerance))
            )


def test_business_252_coupons_match_quantlib() -> None:
    suite = load("cashflows/business_252.json")
    tolerance = suite["meta"]["extra"]["tolerance"]
    (case,) = suite["cases"]
    terms = {
        **SCHEDULE,
        "frequency": {"count": 1, "unit": "months"},
        "day_count": "bus_252",
        "business_day_convention": "modified_following",
        "calendar_id": "usny",
    }
    spec = {"schedule": terms, "coupon_type": "cash", "rate": "0.06"}
    schedule = (
        CashFlowSchedule
        .builder()
        .principal(_usd(1_000_000), ISSUE, ISSUE, dt.date(2055, 1, 15))
        .principal_exchange(PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(AmortizationSpec.NONE)
        .fixed_cf(FixedCouponSpec.from_json(json.dumps(spec)))
        .build()
    )
    coupons = schedule.coupons()
    assert [coupon.date.isoformat() for coupon in coupons] == [row["payment_date"] for row in case["coupons"]]
    for name, actual in (
        ("accrual_factor", [coupon.accrual_factor for coupon in coupons]),
        ("amount", [coupon.amount.amount for coupon in coupons]),
    ):
        assert actual == pytest.approx([row[name] for row in case["coupons"]], rel=0, abs=tolerance[name])
