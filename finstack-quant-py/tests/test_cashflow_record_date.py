"""Coupon entitlement and accrued interest share the canonical record boundary."""

import datetime as dt
import json

import pytest

from finstack_quant.cashflows import build_cashflow_schedule
from finstack_quant.cashflows.accrual import AccrualConfig, ExCouponRule, accrued_interest_amount
from finstack_quant.cashflows.builder import CashFlowSchedule


def accrued_interest(schedule_json: str, as_of: object, config_json: str | None = None) -> float:
    """Accrue a schedule JSON payload through the typed accrual engine."""
    config = AccrualConfig.from_json(config_json) if config_json is not None else None
    return accrued_interest_amount(CashFlowSchedule.from_json(schedule_json), as_of, config).amount


def test_ex_coupon_date_window_is_inclusive_of_ex_date() -> None:
    rule = ExCouponRule(7, "gblo")
    payment = dt.date(2025, 7, 1)
    ex_date = dt.date(2025, 6, 20)
    assert rule.ex_date(payment) == ex_date
    assert not rule.is_ex_coupon(payment, dt.date(2025, 6, 19))
    assert rule.is_ex_coupon(payment, ex_date)
    assert rule.is_ex_coupon(payment, dt.date(2025, 6, 23))
    assert not rule.is_ex_coupon(payment, payment)


def test_json_accrual_excludes_coupon_starting_on_ex_date() -> None:
    schedule = json.dumps({
        "flows": [
            {
                "date": "2025-07-01",
                "amount": {"amount": "25000", "currency": "GBP"},
                "kind": "fixed",
                "accrual_factor": 0.5,
                "rate": 0.05,
                "accrual": {
                    "start": "2025-01-01",
                    "end": "2025-07-01",
                    "day_count": "act_act_isma",
                    "context": {
                        "coupon_period": ["2025-01-01", "2025-07-01"],
                        "frequency": {"count": 6, "unit": "months"},
                        "end_is_termination_date": False,
                    },
                },
            }
        ],
        "notional": {
            "initial": {"amount": "1000000", "currency": "GBP"},
            "amort": "none",
        },
        "day_count": "act_act_isma",
        "meta": {"issue_date": "2025-01-01", "calendar_ids": []},
    })
    config = json.dumps({
        "ex_coupon": {"days_before_coupon": 7, "calendar_id": "gblo"},
        "frequency": {"count": 6, "unit": "months"},
    })
    assert accrued_interest(schedule, "2025-06-19", config) == pytest.approx(25_000 * 169 / 181)
    assert accrued_interest(schedule, "2025-06-20", config) < 0
    assert accrued_interest(schedule, "2025-06-23", config) < 0


def test_ex_coupon_rebates_the_whole_coupon_over_its_contractual_period() -> None:
    schedule = build_cashflow_schedule({
        "notional": {"initial": {"amount": "100", "currency": "USD"}, "amort": "none"},
        "issue_date": "2025-01-01",
        "maturity": "2025-07-01",
        "coupon_program": [
            {
                "kind": "fixed",
                "spec": {
                    "coupon_type": "cash",
                    "rate": "0.12",
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "act_360",
                    "business_day_convention": "unadjusted",
                    "calendar_id": "weekends_only",
                    "stub": "short_back",
                },
            }
        ],
        "principal_events": [
            {
                "date": "2025-06-28",
                "payment_date": "2025-06-28",
                "kind": "notional",
                "delta": {"amount": "100", "currency": "USD"},
            }
        ],
    }).to_json()
    config = json.dumps({
        "ex_coupon": {"days_before_coupon": 7, "calendar_id": None},
    })
    # The balance rises on June 28. Both settlement quotes allocate the same
    # cash coupon over the original January 1 to July 1 accrual period.
    coupon = 0.12 * (100 * 178 + 200 * 3) / 360
    assert accrued_interest(schedule, "2025-06-25", config) == pytest.approx(-coupon * 6 / 181)
    assert accrued_interest(schedule, "2025-06-29", config) == pytest.approx(-coupon * 2 / 181)
