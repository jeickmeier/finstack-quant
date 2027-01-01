"""Independent 60-digit Python Decimal reference generator for multi-curve amortizing bond ASW.

Generates one `finstack_quant.golden/1` fixture using only Python's standard
library (`datetime`, `calendar`, `decimal`, `json`) — never imports
`finstack_quant`:

- `goldens/data/pricing/published/bond/usd_amortizing_multicurve_asw_ref.json`

Structure:
- 2-year USD amortizing fixed-rate bond (`2025-01-15` to `2027-01-15`),
  original notional USD 1,000, 6% semiannual ACT/365F cash coupons, unadjusted
  `weekends_only` schedule, `LinearTo` USD 400 final notional (four semiannual
  steps: entering balances 1000, 850, 700, 550; repayments 150, 150, 150, 550).
- Quoted at 98.00 clean on `2025-01-15` (`T+0` `weekends_only`, zero accrued,
  dirty price = USD 980.00).
- Multi-curve market:
  - Discount curve `USD-OIS`: flat 3.5% continuously compounded ACT/365F.
  - Forward projection curve `USD-SOFR-3M`: flat 4.2% continuously compounded
    ACT/365F (`index_tenor = 3M`), driving the quarterly ACT/360 floating leg
    with amortizing notional steps aligned to the bond's principal schedule.

References:
- O'Kane, D. (2000). *Introduction to Asset Swaps* (Lehman Brothers Fixed Income
  Research) & VALUATIONS-BONDS-13 (Decision #2 A1/B1): Par (upfront) and Market
  (proceeds) multi-curve amortizing asset-swap spread equations.

Usage:
    uv run --no-sync python goldens/generators/academic/bond_asw_multicurve_reference.py --write
"""

from __future__ import annotations

import argparse
import calendar
from datetime import date
from decimal import Decimal, getcontext
import json
from pathlib import Path

getcontext().prec = 60

ROOT = Path(__file__).resolve().parents[3]
TARGET_PATH = ROOT / "goldens" / "data" / "pricing" / "published" / "bond" / "usd_amortizing_multicurve_asw_ref.json"
TODAY = "2026-12-31"
REGEN_CMD = "uv run --no-sync python goldens/generators/academic/bond_asw_multicurve_reference.py --write"


def add_months(d: date, months: int) -> date:
    """Add whole calendar months to ``d``, clamping to month end."""
    total = d.year * 12 + (d.month - 1) + months
    y, m0 = divmod(total, 12)
    m = m0 + 1
    day = min(d.day, calendar.monthrange(y, m)[1])
    return date(y, m, day)


def df_cont(as_of: date, target: date, rate_cont: Decimal) -> Decimal:
    """Continuous-compounding ACT/365F discount factor."""
    t = Decimal((target - as_of).days) / Decimal(365)
    return (-rate_cont * t).exp()


def build_fixture() -> dict:
    """Compute 60-digit Decimal multi-curve amortizing ASW expected values and build fixture."""
    as_of = date(2025, 1, 15)
    maturity = date(2027, 1, 15)
    notional = Decimal("1000")
    final_notional = Decimal("400")
    coupon_rate = Decimal("0.06")
    clean_pct = Decimal("98")
    dirty_price = notional * clean_pct / Decimal("100")

    r_disc = Decimal("0.035")
    r_fwd = Decimal("0.042")

    # Semiannual bond schedule: 4 periods from 2025-01-15 to 2027-01-15 (unadjusted).
    bond_dates = [add_months(as_of, 6 * k) for k in range(5)]
    if bond_dates[-1] != maturity:
        raise ValueError(f"Bond schedule ended on {bond_dates[-1]}, expected {maturity}")

    # LinearTo(400) across 4 periods: 150 amortized on first 3 dates, 550 final redemption.
    step_amort = (notional - final_notional) / Decimal(4)
    balances_entering: list[tuple[date, date, Decimal, Decimal]] = []
    bal = notional
    for i in range(4):
        d_prev, d_curr = bond_dates[i], bond_dates[i + 1]
        repay = step_amort if i < 3 else bal
        balances_entering.append((d_prev, d_curr, bal, repay))
        bal -= repay
    if bal != Decimal("0"):
        raise ValueError(f"Amortizing schedule did not redeem to zero: {bal}")

    coupon_pv = Decimal("0")
    principal_pv = Decimal("0")
    for d_prev, d_curr, b_enter, repay in balances_entering:
        yf = Decimal((d_curr - d_prev).days) / Decimal(365)
        df = df_cont(as_of, d_curr, r_disc)
        coupon_pv += b_enter * coupon_rate * yf * df
        principal_pv += repay * df

    # Quarterly floating leg (USD-SOFR-3M: 3M, ACT/360, ShortBack, Unadjusted).
    float_dates = [add_months(as_of, 3 * k) for k in range(9)]
    if float_dates[-1] != maturity:
        raise ValueError(f"Floating schedule ended on {float_dates[-1]}, expected {maturity}")

    def outstanding_on(d_start: date) -> Decimal:
        out = notional
        for _, d_pay, _, repay in balances_entering:
            if d_pay <= d_start:
                out -= repay
        return out

    float_pv = Decimal("0")
    float_ann = Decimal("0")
    for i in range(len(float_dates) - 1):
        d_prev, d_curr = float_dates[i], float_dates[i + 1]
        b_period = outstanding_on(d_prev)
        days = Decimal((d_curr - d_prev).days)
        yf_360 = days / Decimal(360)
        df_d = df_cont(as_of, d_curr, r_disc)
        # ForwardCurve::flat(0.042, Act365F): rate_between_dates(prev, d, yf_360) * yf_360
        # equals (P_fwd(prev) / P_fwd(d) - 1) = exp(r_fwd * days / 365) - 1.
        fwd_growth = (r_fwd * days / Decimal(365)).exp() - Decimal("1")
        float_pv += b_period * fwd_growth * df_d
        float_ann += b_period * yf_360 * df_d

    # Decision #2 A1 (Par ASW):
    #   (N_0 - P_dirty) + C_pv - F_pv = s_par * A_float
    asw_par = ((notional - dirty_price) + coupon_pv - float_pv) / float_ann

    # Decision #2 B1 (Market / Proceeds ASW):
    #   (P_dirty / N_0) * (F_pv + P_pv + s_mkt * A_float) = C_pv + P_pv
    scale = dirty_price / notional
    asw_market = (coupon_pv + principal_pv - scale * (float_pv + principal_pv)) / (scale * float_ann)

    # Valuation-origin semiannual-compounded OAS s (matching `quote_compounding: periodic(2)`):
    #   z_semi(r) = 2 * (exp(r / 2) - 1),  df(t; r, s) = (1 + (z_semi(r) + s) / 2)^(-2 * t)
    # solved on J(s) = dirty_price, with parallel 1bp central-difference DV01 holding s fixed.
    flows_t: list[tuple[Decimal, Decimal]] = []
    for d_prev, d_curr, b_enter, repay in balances_entering:
        yf = Decimal((d_curr - d_prev).days) / Decimal(365)
        t_cf = Decimal((d_curr - as_of).days) / Decimal(365)
        cf = b_enter * coupon_rate * yf + repay
        flows_t.append((t_cf, cf))

    def pv_at_rate_and_oas(rate_cont: Decimal, oas_semi: Decimal) -> Decimal:
        z_semi = Decimal("2") * ((rate_cont / Decimal("2")).exp() - Decimal("1"))
        base = Decimal("1") + (z_semi + oas_semi) / Decimal("2")
        return sum((cf * (base ** (-Decimal("2") * t_cf)) for t_cf, cf in flows_t), Decimal("0"))

    # Newton-Raphson in 60-digit Decimal for semiannual OAS s.
    oas_semi = Decimal("0.038")
    for _ in range(40):
        f_val = pv_at_rate_and_oas(r_disc, oas_semi) - dirty_price
        z_semi = Decimal("2") * ((r_disc / Decimal("2")).exp() - Decimal("1"))
        base = Decimal("1") + (z_semi + oas_semi) / Decimal("2")
        df_val = sum(
            (-t_cf * cf * (base ** (-Decimal("2") * t_cf - Decimal("1"))) for t_cf, cf in flows_t),
            Decimal("0"),
        )
        oas_semi -= f_val / df_val
    if abs(pv_at_rate_and_oas(r_disc, oas_semi) - dirty_price) >= Decimal("1e-50"):
        raise ArithmeticError("Newton-Raphson failed to converge for semiannual OAS")
    bp = Decimal("0.0001")
    dv01 = (pv_at_rate_and_oas(r_disc + bp, oas_semi) - pv_at_rate_and_oas(r_disc - bp, oas_semi)) / Decimal("2")

    # Discount curve & forward curve knot points (flat continuous ACT/365F).
    disc_knots = [
        [0.0, 1.0],
        [1.0, float((-r_disc * Decimal("1")).exp())],
        [5.0, float((-r_disc * Decimal("5")).exp())],
    ]
    fwd_knots = [
        [0.0, 1.0],
        [1.0, float((-r_fwd * Decimal("1")).exp())],
        [5.0, float((-r_fwd * Decimal("5")).exp())],
    ]

    reason_price = "Exact issue-date settlement dirty/clean quote (T+0, zero accrued) on USD 1,000 par."
    reason_asw = (
        "60-digit Python Decimal multi-curve amortizing Par (A1) and Market (B1) ASW "
        "equations with distinct USD-OIS (3.5%) discount and USD-SOFR-3M (4.2%) quarterly "
        "ACT/360 forward projection; allows 1e-10 decimal (1e-6 bp) IEEE-754 rounding."
    )
    reason_dv01 = (
        "60-digit Python Decimal central 1bp parallel shift of USD-OIS holding valuation-origin "
        "semiannual-compounded OAS fixed; allows 1e-7 USD currency rounding."
    )

    return {
        "schema": "finstack_quant.golden/1",
        "metadata": {
            "name": "usd_amortizing_multicurve_asw_ref",
            "domain": "fixed_income.bond",
            "description": (
                "Independent 60-digit Decimal reference for a 2Y USD amortizing fixed-rate bond "
                "multi-curve Par and Market asset-swap spread (USD-OIS discount vs USD-SOFR-3M forward)."
            ),
            "valuation_date": as_of.isoformat(),
            "source": "formula",
            "source_detail": (
                "Exact 60-digit Python Decimal evaluation of VALUATIONS-BONDS-13 (Decision #2 A1/B1) "
                "amortizing Par and Market ASW spreads on a 2Y 6% semiannual ACT/365F bond linearly "
                "amortizing from 1,000 to 400 (balances 1000/850/700/550), quoted at 98.00 clean "
                "on T+0 weekends_only settlement, discounted at flat 3.5% continuous ACT/365F "
                "(USD-OIS) with quarterly ACT/360 floating leg projected off flat 4.2% continuous "
                "ACT/365F (USD-SOFR-3M)."
            ),
            "captured_by": "finstack-quant",
            "captured_on": TODAY,
            "last_reviewed_by": "finstack-quant",
            "last_reviewed_on": TODAY,
            "review_interval_months": 6,
            "regen_command": REGEN_CMD,
            "screenshots": [],
        },
        "kind": "pricing",
        "model": "discounting",
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": "USD-AMORTIZING-MULTICURVE-ASW-REF",
                    "notional": {"amount": "1000", "currency": "USD"},
                    "issue_date": as_of.isoformat(),
                    "maturity": maturity.isoformat(),
                    "cashflow_spec": {
                        "amortizing": {
                            "base": {
                                "fixed": {
                                    "coupon_type": "cash",
                                    "rate": "0.06",
                                    "schedule": {
                                        "frequency": {"count": 6, "unit": "months"},
                                        "day_count": "act_365f",
                                        "business_day_convention": "unadjusted",
                                        "calendar_id": "weekends_only",
                                        "stub": "none",
                                        "adjust_accrual_dates": False,
                                        "grid": "natural",
                                    },
                                }
                            },
                            "schedule": {"linear_to": {"final_notional": {"amount": "400", "currency": "USD"}}},
                        }
                    },
                    "quote_compounding": {"periodic": 2},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": None,
                    "call_put": None,
                    "settlement_days": 0,
                    "settlement_calendar_id": "weekends_only",
                    "ex_coupon_days": 0,
                    "instrument_pricing_overrides": {
                        "market_quotes": {"quoted_clean_price_pct": 98.0},
                        "model_config": {
                            "asw_forward_curve_id": "USD-SOFR-3M",
                            "asw_index_id": "USD-SOFR-3M",
                        },
                    },
                    "attributes": {"tags": ["golden", "formula", "asw", "amortizing"], "meta": {}},
                },
            },
        },
        "market": {
            "kind": "snapshot",
            "data": {
                "schema_version": 1,
                "curves": [
                    {
                        "type": "discount",
                        "id": "USD-OIS",
                        "base": as_of.isoformat(),
                        "day_count": "act_365f",
                        "interp_style": "log_linear",
                        "extrapolation": "extend",
                        "knot_points": disc_knots,
                        "rate_calibration": None,
                    },
                    {
                        "type": "forward",
                        "id": "USD-SOFR-3M",
                        "base": as_of.isoformat(),
                        "day_count": "act_365f",
                        "index_tenor": {"count": 3, "unit": "months"},
                        "interp_style": "log_linear",
                        "extrapolation": "extend",
                        "knot_points": fwd_knots,
                    },
                ],
                "credit_indices": [],
                "dividends": [],
                "fx": None,
                "fx_delta_vol_surfaces": [],
                "hierarchy": None,
                "inflation_indices": [],
                "prices": {},
                "series": [],
                "surfaces": [],
                "vol_cubes": [],
            },
        },
        "expected": {
            "npv": float(dirty_price),
            "dirty_price": float(dirty_price),
            "clean_price": float(dirty_price),
            "dv01": float(dv01),
            "asw_par": float(asw_par),
            "asw_market": float(asw_market),
        },
        "tolerances": {
            "npv": {"abs": 1e-9, "tolerance_reason": reason_price},
            "dirty_price": {"abs": 1e-9, "tolerance_reason": reason_price},
            "clean_price": {"abs": 1e-9, "tolerance_reason": reason_price},
            "dv01": {"abs": 1e-7, "tolerance_reason": reason_dv01},
            "asw_par": {"abs": 1e-10, "tolerance_reason": reason_asw},
            "asw_market": {"abs": 1e-10, "tolerance_reason": reason_asw},
        },
    }


def main() -> None:
    """Parse CLI flags and print or write the multi-curve amortizing ASW fixture."""
    parser = argparse.ArgumentParser(description="Generate multi-curve amortizing bond ASW golden fixture.")
    parser.add_argument("--write", action="store_true", help="Write fixture JSON to disk.")
    args = parser.parse_args()
    fixture = build_fixture()
    rendered = json.dumps(fixture, indent=2) + "\n"
    if args.write:
        TARGET_PATH.parent.mkdir(parents=True, exist_ok=True)
        TARGET_PATH.write_text(rendered, encoding="utf-8")
        print(f"Wrote {TARGET_PATH}")
        print("expected:", json.dumps(fixture["expected"], indent=2))
    else:
        print(rendered)


if __name__ == "__main__":
    main()
