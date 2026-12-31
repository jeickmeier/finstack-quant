"""Inputs the bindings reject. The generated wire types must flag every one of them.

`tests/test_wire_types.py` type-checks this file (each assignment must draw a diagnostic) and then confirms
that the binding raises for each value. The wire modules are stubs, so they are imported for type checking
only.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import CashflowSpec, ConventionSwapParams, InstrumentPricingOverrides

# A misspelt key, which also leaves a required key missing.
SWAP_MISSPELT_KEY: ConventionSwapParams = {
    "id": "IRS-5Y",
    "notional": {"amount": "10000000", "currency": "USD"},
    "side": "pay",
    "fixed_rate": 0.04,
    "start_date": "2024-01-04",
    "maturty": "2029-01-04",
    "index_id": "USD-SOFR-3M",
    "discount_curve_id": "USD-OIS",
    "forward_curve_id": "USD-SOFR-3M",
}

# A label outside the vocabulary.
SWAP_UNKNOWN_LABEL: ConventionSwapParams = {
    "id": "IRS-5Y",
    "notional": {"amount": "10000000", "currency": "USD"},
    "side": "payer",
    "fixed_rate": 0.04,
    "start_date": "2024-01-04",
    "maturity": "2029-01-04",
    "index_id": "USD-SOFR-3M",
    "discount_curve_id": "USD-OIS",
    "forward_curve_id": "USD-SOFR-3M",
}

# A label in another letter case: the dict path is case-sensitive.
SWAP_UPPERCASE_LABEL: ConventionSwapParams = {
    "id": "IRS-5Y",
    "notional": {"amount": "10000000", "currency": "USD"},
    "side": "PAY",
    "fixed_rate": 0.04,
    "start_date": "2024-01-04",
    "maturity": "2029-01-04",
    "index_id": "USD-SOFR-3M",
    "discount_curve_id": "USD-OIS",
    "forward_curve_id": "USD-SOFR-3M",
}

# A missing required key.
SWAP_MISSING_KEY: ConventionSwapParams = {
    "id": "IRS-5Y",
    "notional": {"amount": "10000000", "currency": "USD"},
    "side": "pay",
    "fixed_rate": 0.04,
    "start_date": "2024-01-04",
    "maturity": "2029-01-04",
    "discount_curve_id": "USD-OIS",
    "forward_curve_id": "USD-SOFR-3M",
}

# A key of the variant's payload used as the variant tag.
CASHFLOW_UNKNOWN_TAG: CashflowSpec = {"coupon_type": "cash"}

# A tenor label where the wire form is a struct.
CASHFLOW_TENOR_LABEL: CashflowSpec = {
    "fixed": {
        "rate": "0.05",
        "coupon_type": "cash",
        "schedule": {
            "frequency": "6M",
            "day_count": "30_360",
            "business_day_convention": "following",
            "calendar_id": "weekends_only",
            "stub": "short_front",
            "grid": "natural",
            "adjust_accrual_dates": False,
        },
    }
}

# A JSON number where the wire form is exact decimal text.
CASHFLOW_NUMBER_FOR_DECIMAL: CashflowSpec = {
    "fixed": {
        "rate": 0.05,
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

# A misspelt nested key.
OVERRIDES_MISSPELT_KEY: InstrumentPricingOverrides = {"market_quotes": {"quoted_clean_prce_pct": 99.5}}
