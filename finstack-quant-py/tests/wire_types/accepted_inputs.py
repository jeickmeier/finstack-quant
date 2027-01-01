"""Inputs the bindings accept. The generated wire types must accept every one of them.

`tests/test_wire_types.py` type-checks this file (no diagnostic allowed) and then passes each value to the
binding that takes it. The wire modules are stubs, so they are imported for type checking only.
"""

from __future__ import annotations

import datetime
from decimal import Decimal
import json
from typing import TYPE_CHECKING

from finstack_quant.cashflows.builder import FixedCouponSpec
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.money import Money

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import (
        CashflowSpec,
        CdsTradeParams,
        ConventionSwapParams,
        FloatingBondParams,
        FxForwardTradeDateParams,
        FxOptionParams,
        InstrumentPricingOverrides,
    )

# A flat params object with host objects in its keys: a `Money` and two dates.
SWAP_HOST: ConventionSwapParams = {
    "id": "IRS-5Y",
    "notional": Money(10_000_000, "USD"),
    "side": "pay",
    "fixed_rate": 0.04,
    "start_date": datetime.date(2024, 1, 4),
    "maturity": datetime.date(2029, 1, 4),
    "index_id": "USD-SOFR-3M",
    "discount_curve_id": "USD-OIS",
    "forward_curve_id": "USD-SOFR-3M",
}

# The same params in pure wire form.
SWAP_WIRE: ConventionSwapParams = {
    "id": "IRS-5Y",
    "notional": {"amount": "10000000", "currency": "USD"},
    "side": "receive",
    "fixed_rate": 0.04,
    "start_date": "2024-01-04",
    "maturity": "2029-01-04",
    "index_id": "USD-SOFR-3M",
    "discount_curve_id": "USD-OIS",
    "forward_curve_id": "USD-SOFR-3M",
}

# A tagged union in pure wire form.
CASHFLOW_WIRE: CashflowSpec = {
    "fixed": {
        "rate": "0.05",
        "coupon_type": "cash",
        "schedule": {
            "frequency": {"count": 6, "unit": "months"},
            "day_count": "30_360",
            "business_day_convention": "following",
            "calendar_id": "weekends_only",
            "stub": "short_front",
            "grid": "natural",
            "adjust_accrual_dates": False,
        },
    }
}

# The same union with host objects for the decimal rate, the tenor and the day count.
CASHFLOW_HOST_LEAVES: CashflowSpec = {
    "fixed": {
        "rate": Decimal("0.05"),
        "coupon_type": "cash",
        "schedule": {
            "frequency": Tenor.parse("6M"),
            "day_count": DayCount.THIRTY_360,
            "business_day_convention": "following",
            "calendar_id": "weekends_only",
            "stub": "short_front",
            "grid": "natural",
            "adjust_accrual_dates": False,
        },
    }
}

# The same union with a host class as the variant's payload.
CASHFLOW_HOST_VARIANT: CashflowSpec = {
    "fixed": FixedCouponSpec.from_json(
        json.dumps({
            "rate": "0.05",
            "coupon_type": "cash",
            "schedule": {
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "following",
                "calendar_id": "weekends_only",
                "stub": "short_front",
                "grid": "natural",
                "adjust_accrual_dates": False,
            },
        })
    )
}

# Every key optional, with nested objects.
OVERRIDES: InstrumentPricingOverrides = {
    "market_quotes": {"quoted_clean_price_pct": 99.5},
    "model_config": {"tree_steps": 100, "tree_model": "hull_white"},
}
NO_OVERRIDES: InstrumentPricingOverrides = {}

# The documented example of `FxForward.from_trade_date`.
FX_FORWARD_DOCUMENTED: FxForwardTradeDateParams = {
    "id": "EURUSD-3M",
    "base_currency": "EUR",
    "quote_currency": "USD",
    "trade_date": "2025-01-15",
    "tenor": Tenor.parse("3M"),
    "notional": Money(1_000_000.0, "EUR"),
    "contract_rate": 1.10,
    "domestic_discount_curve_id": "USD-OIS",
    "foreign_discount_curve_id": "EUR-OIS",
    "base_calendar_id": "target2",
    "quote_calendar_id": "usny",
    "settlement_days": 2,
    "business_day_convention": "modified_following",
    "preserve_business_eom": False,
}

# The documented example of `FxOption.european`.
FX_OPTION_DOCUMENTED: FxOptionParams = {
    "id": "EURUSD-CALL",
    "base_currency": "EUR",
    "quote_currency": "USD",
    "strike": 1.12,
    "expiry": "2025-06-15",
    "notional": Money(1_000_000.0, "EUR"),
    "domestic_discount_curve_id": "USD-OIS",
    "foreign_discount_curve_id": "EUR-OIS",
    "vol_surface_id": "EURUSD-VOL",
    "option_type": "call",
    "spot_basis": {"type": "cash"},
    "delivery": {"type": "cash_at_expiry"},
    "delta_convention": {"premium_currency": "USD"},
}

# The documented example of `CdsIndex.from_preset` (its `params` argument).
CDS_INDEX_DOCUMENTED: CdsTradeParams = {
    "id": "CDX-42-5Y",
    "notional": Money(10_000_000.0, Currency("USD")),
    "side": "pay",
    "start": "2024-03-20",
    "end": "2029-06-20",
    "recovery_rate": 0.4,
    "discount_curve_id": "USD-OIS",
    "include_valuation_date_cashflows": False,
    "credit_curve_id": "CDX.NA.IG.HAZARD",
}

# The documented example of `CreditDefaultSwap.from_convention` (its `params` argument).
CDS_CONVENTION_DOCUMENTED: CdsTradeParams = {
    "id": "CDS-CORP-5Y",
    "notional": Money(10_000_000.0, Currency("USD")),
    "side": "pay",
    "start": "2024-03-20",
    "end": "2029-06-20",
    "recovery_rate": 0.4,
    "discount_curve_id": "USD-OIS",
    "include_valuation_date_cashflows": False,
    "credit_curve_id": "CORP-HAZARD",
}


def _floating_bond(spread_bp: Decimal | str) -> FloatingBondParams:
    """Representative `FloatingBondParams` payload with the spread given in one of the kinds it accepts."""
    return {
        "id": "FRN",
        "notional": Money(1000.0, "USD"),
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": spread_bp,
        "issue_date": "2024-01-01",
        "maturity": "2029-01-01",
        "frequency": Tenor.quarterly(),
        "day_count": DayCount.ACT_360,
        "quote_compounding": {"periodic": 4},
        "discount_curve_id": "USD-OIS",
    }


BOND_FLOATING_DECIMAL: FloatingBondParams = _floating_bond(Decimal("125"))
BOND_FLOATING_TEXT: FloatingBondParams = _floating_bond("125")
