"""Explicit Bond.builder() arrangement helpers for Python binding tests.

Pure input-arrangement helpers with zero pricing or domain computation
(ADR 0039): every schedule and settlement field is forwarded explicitly to
``Bond.builder()`` or ``Bond.floating_with_convention()``.
"""

from __future__ import annotations

import datetime
from decimal import Decimal
from typing import Any

from finstack_quant.core.dates import StubKind
from finstack_quant.core.money import Money
from finstack_quant.core.types import Rate
from finstack_quant.valuations.instruments import Bond

_CONVENTIONS: dict[str, dict[str, Any]] = {
    "us_treasury": {
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "act_act_isma",
        "business_day_convention": "following",
        "calendar_id": "usny",
        "quote_compounding": "semi_annual",
        "settlement_convention": {
            "settlement_days": 1,
            "settlement_calendar_id": "ficc_gsd",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "usny",
        },
    },
    "us_agency": {
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "30_360",
        "business_day_convention": "modified_following",
        "calendar_id": "usny",
        "quote_compounding": "semi_annual",
        "settlement_convention": {
            "settlement_days": 1,
            "settlement_calendar_id": "ficc_gsd",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "usny",
        },
    },
    "us_corporate": {
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "30_360",
        "business_day_convention": "modified_following",
        "calendar_id": "usny",
        "quote_compounding": "semi_annual",
        "settlement_convention": {
            "settlement_days": 1,
            "settlement_calendar_id": "usny",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "usny",
        },
    },
    "german_bund": {
        "frequency": {"count": 1, "unit": "years"},
        "day_count": "act_act_isma",
        "business_day_convention": "following",
        "calendar_id": "target2",
        "quote_compounding": "periodic(1)",
        "settlement_convention": {
            "settlement_days": 2,
            "settlement_calendar_id": "target2",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "target2",
        },
    },
    "uk_gilt": {
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "act_act_isma",
        "business_day_convention": "following",
        "calendar_id": "gblo",
        "quote_compounding": "semi_annual",
        "settlement_convention": {
            "settlement_days": 1,
            "settlement_calendar_id": "gblo",
            "ex_coupon_days": 7,
            "ex_coupon_after_record": True,
            "ex_coupon_calendar_id": "gblo",
        },
    },
    "french_oat": {
        "frequency": {"count": 1, "unit": "years"},
        "day_count": "act_act_isma",
        "business_day_convention": "following",
        "calendar_id": "target2",
        "quote_compounding": "periodic(1)",
        "settlement_convention": {
            "settlement_days": 2,
            "settlement_calendar_id": "target2",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "target2",
        },
    },
    "eur_corporate": {
        "frequency": {"count": 1, "unit": "years"},
        "day_count": "act_act_isma",
        "business_day_convention": "modified_following",
        "calendar_id": "target2",
        "quote_compounding": "periodic(1)",
        "settlement_convention": {
            "settlement_days": 2,
            "settlement_calendar_id": "target2",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "target2",
        },
    },
    "jgb": {
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "act_365f",
        "business_day_convention": "following",
        "calendar_id": "jpto",
        "quote_compounding": "semi_annual",
        "settlement_convention": {
            "settlement_days": 2,
            "settlement_calendar_id": "jpto",
            "ex_coupon_days": 0,
            "ex_coupon_after_record": False,
            "ex_coupon_calendar_id": "jpto",
        },
    },
}


def _rate_str(rate: Rate | Decimal | float | str) -> str:
    if isinstance(rate, Rate):
        return str(rate.as_decimal)
    return str(rate)


def _stub_str(stub: StubKind | str) -> str:
    if isinstance(stub, StubKind):
        return str(stub)
    return stub


def make_fixed_bond(
    bond_id: str,
    notional: Money,
    coupon_rate: Rate | Decimal | float | str,
    issue_date: datetime.date | str,
    maturity: datetime.date | str,
    stub: StubKind | str,
    discount_curve_id: str,
    *,
    convention: str = "us_corporate",
    calendar_id: str | None = "usny",
    business_day_convention: str = "modified_following",
) -> Bond:
    """Build a fixed-rate Bond with explicit schedule and settlement fields."""
    conv = _CONVENTIONS[convention]
    spec = {
        "fixed": {
            "coupon_type": "cash",
            "rate": _rate_str(coupon_rate),
            "schedule": {
                "frequency": conv["frequency"],
                "day_count": conv["day_count"],
                "business_day_convention": business_day_convention,
                "calendar_id": calendar_id,
                "stub": _stub_str(stub),
                "grid": "natural",
                "payment_lag_days": 0,
                "adjust_accrual_dates": False,
            },
        }
    }
    return (
        Bond
        .builder()
        .id(bond_id)
        .notional(notional)
        .issue_date(issue_date)
        .maturity(maturity)
        .cashflow_spec(spec)
        .quote_compounding(conv["quote_compounding"])
        .discount_curve_id(discount_curve_id)
        .settlement_convention(conv["settlement_convention"])
        .build()
    )


def make_convention_bond(
    bond_id: str,
    notional: Money,
    coupon_rate: Rate | Decimal | float | str,
    issue_date: datetime.date | str,
    maturity: datetime.date | str,
    convention: str,
    discount_curve_id: str,
    *,
    stub: StubKind | str = "short_front",
) -> Bond:
    """Build a fixed-rate Bond using explicit regional convention terms."""
    conv = _CONVENTIONS[convention]
    return make_fixed_bond(
        bond_id,
        notional,
        coupon_rate,
        issue_date,
        maturity,
        stub,
        discount_curve_id,
        convention=convention,
        calendar_id=conv["calendar_id"],
        business_day_convention=conv["business_day_convention"],
    )
