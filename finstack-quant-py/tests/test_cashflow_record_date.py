"""Coupon entitlement and accrued interest share the canonical record boundary."""

import datetime as dt
import json

import pytest

from finstack_quant.cashflows import build_cashflow_schedule
from finstack_quant.cashflows.accrual import AccrualIndex, accrued_interest
from finstack_quant.cashflows.builder import CashFlowSchedule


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
        "opening": None,
        "meta": {"representation": "contractual", "issue_date": "2025-01-01", "calendar_ids": []},
    })
    index = AccrualIndex.build(CashFlowSchedule.from_json(schedule), "GBP", [dt.date(2025, 6, 20)])
    assert index.get_accrued("2025-06-19").amount == pytest.approx(23_342.54143646409)
    assert index.get_accrued("2025-06-20").amount < 0
    assert index.get_accrued("2025-06-23").amount < 0
    assert index.get_accrued("2025-07-01").amount == 0


def test_ex_coupon_rebates_the_whole_coupon_over_its_contractual_period() -> None:
    schedule = build_cashflow_schedule({
        "notional": {"initial": {"amount": "100", "currency": "USD"}, "amort": "none", "opening_date": "2025-01-01"},
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-01",
        "maturity": "2025-07-01",
        "coupon_program": [
            {
                "kind": "fixed",
                "spec": {
                    "coupon_type": "cash",
                    "rate": "0.12",
                    "schedule": {
                        "frequency": {"count": 6, "unit": "months"},
                        "day_count": "act_360",
                        "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only",
                        "stub": "short_back",
                        "grid": "natural",
                        "adjust_accrual_dates": False,
                    },
                },
            }
        ],
        "principal_events": [
            {
                "date": "2025-06-28",
                "payment_date": "2025-06-28",
                "kind": "notional",
                "delta": {"amount": "100", "currency": "USD"},
                "cash": {"amount": "-100", "currency": "USD"},
            }
        ],
    })
    # The balance rises on June 28. Both settlement quotes allocate the same
    # cash coupon over the original January 1 to July 1 accrual period.
    # ACT/360 coupon with 178 days at 100 then 3 days at 200, 6 and 2 days ex.
    assert accrued_interest(schedule, "2025-06-25", "USD", ["2025-06-24"]).amount == pytest.approx(-0.20331491712707184)
    assert accrued_interest(schedule, "2025-06-29", "USD", ["2025-06-24"]).amount == pytest.approx(-0.06777163904235728)
