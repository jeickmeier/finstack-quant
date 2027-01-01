"""Compare a bond's key-rate risk and native cashflows."""

from __future__ import annotations

from datetime import date

import matplotlib.pyplot as plt

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.valuations.instruments import instrument_cashflows, price_instrument


def main() -> None:
    bond = {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "bond",
            "spec": {
                "id": "ACME 4.25% 2034",
                "notional": {"amount": "10000000", "currency": "USD"},
                "issue_date": "2024-03-15",
                "maturity": "2034-03-15",
                "cashflow_spec": {
                    "fixed": {
                        "coupon_type": "cash",
                        "rate": "0.0425",
                        "schedule": {
                            "frequency": {"count": 6, "unit": "months"},
                            "day_count": "30_360",
                            "business_day_convention": "following",
                            "calendar_id": "weekends_only",
                            "stub": "none",
                            "grid": "natural",
                            "payment_lag_days": 0,
                            "adjust_accrual_dates": False,
                        },
                    }
                },
                "quote_compounding": {"periodic": 2},
                "discount_curve_id": "USD-OIS",
                "call_put": None,
                "attributes": {"tags": [], "meta": {}},
            },
        },
    }

    # Standard-tenor curve so key-rate (bucketed) DV01 buckets are populated.
    mc = MarketContext().insert(
        DiscountCurve(
            "USD-OIS",
            date(2026, 6, 19),
            [
                (0.0, 1.0),
                (0.25, 0.989),
                (0.5, 0.978),
                (1.0, 0.956),
                (2.0, 0.912),
                (3.0, 0.868),
                (5.0, 0.79),
                (7.0, 0.715),
                (10.0, 0.64),
                (15.0, 0.52),
                (20.0, 0.43),
                (30.0, 0.30),
            ],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    as_of = "2026-06-19"

    metrics = ["dirty_price", "clean_price", "accrued", "ytm", "duration_mod", "dv01", "bucketed_dv01"]
    result = price_instrument(bond, mc, as_of, model="discounting", metrics=metrics)
    cashflows = instrument_cashflows(bond, mc, as_of, "discounting")
    fig, (left, right) = plt.subplots(1, 2, figsize=(12, 4), layout="constrained")
    result.plot.key_rate_dv01(ax=left)
    cashflows.plot.ladder(ax=right)
    fig.savefig("instrument.png", dpi=150)


if __name__ == "__main__":
    main()
