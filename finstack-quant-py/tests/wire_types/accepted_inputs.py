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
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.money import Money

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import CashflowSpec, ConventionSwapParams, InstrumentPricingOverrides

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
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "30_360",
        "business_day_convention": "following",
        "calendar_id": "weekends_only",
    }
}

# The same union with host objects for the decimal rate, the tenor and the day count.
CASHFLOW_HOST_LEAVES: CashflowSpec = {
    "fixed": {
        "rate": Decimal("0.05"),
        "frequency": Tenor.parse("6M"),
        "day_count": DayCount.THIRTY_360,
        "business_day_convention": "following",
        "calendar_id": "weekends_only",
    }
}

# The same union with a host class as the variant's payload.
CASHFLOW_HOST_VARIANT: CashflowSpec = {
    "fixed": FixedCouponSpec.from_json(
        json.dumps({
            "rate": "0.05",
            "frequency": {"count": 6, "unit": "months"},
            "day_count": "30_360",
            "business_day_convention": "following",
            "calendar_id": "weekends_only",
        })
    )
}

# Every key optional, with nested objects.
OVERRIDES: InstrumentPricingOverrides = {
    "market_quotes": {"quoted_clean_price_pct": 99.5},
    "model_config": {"tree_steps": 100, "tree_model": "hull_white"},
}
NO_OVERRIDES: InstrumentPricingOverrides = {}
