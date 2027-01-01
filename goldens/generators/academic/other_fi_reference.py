"""Independent pure-Python reference generator for Other-FI pricing goldens.

Generates four `finstack_quant.golden/1` fixtures using only Python's standard
library (`datetime`, `calendar`, `math`, `decimal`, `json`) — never imports
`finstack_quant`:

- `goldens/data/pricing/published/revolving_credit/usd_rcf_fixed_1y_ref.json`
- `goldens/data/pricing/published/mbs_passthrough/fnma_30y_4pct_0cpr_ref.json`
- `goldens/data/pricing/published/tba/fnma_30y_4pct_tba_ref.json`
- `goldens/data/pricing/published/dollar_roll/fnma_30y_4pct_roll_ref.json`

References:
- Fabozzi, F. J. (2012). *The Handbook of Fixed Income Securities* (8th ed.).
  Level-payment mortgage amortization, pass-through delay, TBA forward
  settlement, and dollar-roll implied financing rate formulas.
- Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.).
  Continuous-compounding discount factors and forward present-value identities.

Usage:
    uv run --no-sync python goldens/generators/academic/other_fi_reference.py --write
"""

from __future__ import annotations

import argparse
import calendar
from datetime import date, timedelta
import itertools
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
PUBLISHED_DIR = ROOT / "goldens" / "data" / "pricing" / "published"
TODAY = "2026-12-31"
REGEN_CMD = "uv run --no-sync python goldens/generators/academic/other_fi_reference.py --write"


def is_usny_holiday(d: date) -> bool:
    """Return True if ``d`` is a weekend or USNY bank holiday."""
    if d.weekday() >= 5:
        return True
    m, day, wd = d.month, d.day, d.weekday()
    fixed = {(1, 1), (6, 19), (7, 4), (11, 11), (12, 25)}
    observed = (
        (m, day) in fixed
        or (wd == 4 and ((m, day + 1) in fixed or (m, day) == (12, 31)))
        or (wd == 0 and (m, day - 1) in fixed)
    )
    floating = (
        (m == 1 and wd == 0 and 15 <= day <= 21)
        or (m == 2 and wd == 0 and 15 <= day <= 21)
        or (m == 5 and wd == 0 and day >= 25)
        or (m == 9 and wd == 0 and day <= 7)
        or (m == 10 and wd == 0 and 8 <= day <= 14)
        or (m == 11 and wd == 3 and 22 <= day <= 28)
    )
    return observed or floating


def following_usny(d: date) -> date:
    """Roll ``d`` forward to the next USNY business day."""
    while is_usny_holiday(d):
        d += timedelta(days=1)
    return d


def mod_following_weekends(d: date) -> date:
    """Roll ``d`` with modified-following convention using weekends only."""
    orig_m = d.month
    adj = d
    while adj.weekday() >= 5:
        adj += timedelta(days=1)
    if adj.month != orig_m:
        adj = d
        while adj.weekday() >= 5:
            adj -= timedelta(days=1)
    return adj


def add_months(d: date, months: int) -> date:
    """Add whole calendar months to ``d``, clamping to month end."""
    total = d.year * 12 + (d.month - 1) + months
    y, m0 = divmod(total, 12)
    m = m0 + 1
    day = min(d.day, calendar.monthrange(y, m)[1])
    return date(y, m, day)


def flat_discount_curve(curve_id: str, base: str, rate_cont: float) -> dict:
    """Build a flat continuous ACT/365F discount curve snapshot dict."""
    return {
        "base": base,
        "day_count": "act_365f",
        "extrapolation": "extend",
        "id": curve_id,
        "interp_style": "log_linear",
        "knot_points": [
            [0.0, 1.0],
            [1.0, math.exp(-rate_cont * 1.0)],
            [35.0, math.exp(-rate_cont * 35.0)],
        ],
        "rate_calibration": None,
        "type": "discount",
    }


def df_cont(as_of: date, target: date, rate_cont: float) -> float:
    """Continuous-compounding ACT/365F discount factor from ``as_of`` to ``target``."""
    return math.exp(-rate_cont * (target - as_of).days / 365.0)


def yf_30360(d1: date, d2: date) -> float:
    """Compute the 30/360 US year fraction between ``d1`` and ``d2``."""
    y1, m1, da1 = d1.year, d1.month, min(d1.day, 30)
    y2, m2, da2 = d2.year, d2.month, d2.day
    if da2 == 31 and da1 == 30:
        da2 = 30
    return (360 * (y2 - y1) + 30 * (m2 - m1) + (da2 - da1)) / 360.0


def build_revolving_credit_golden() -> dict:
    """Build the pure-Python reference golden for the fixed 1Y RCF."""
    as_of = date(2025, 1, 1)
    mat = date(2026, 1, 1)
    commitment = 10_000_000.0
    drawn = 5_000_000.0
    undrawn = commitment - drawn
    r_fix = 0.05
    r_disc = 0.04
    comm_fee = 0.0025
    usage_fee = 0.0010
    fac_fee = 0.0005

    # Quarterly schedule, ModifiedFollowing on weekends_only, short_front from 2026-01-01.
    dates = [
        mod_following_weekends(date(2025, 1, 1)),
        mod_following_weekends(date(2025, 4, 1)),
        mod_following_weekends(date(2025, 7, 1)),
        mod_following_weekends(date(2025, 10, 1)),
        mod_following_weekends(mat),
    ]

    def rcf_pv(rate_d: float) -> float:
        total = 0.0
        for s, e in itertools.pairwise(dates):
            yf = (e - s).days / 360.0
            cf = drawn * r_fix * yf + undrawn * comm_fee * yf + drawn * usage_fee * yf + commitment * fac_fee * yf
            total += cf * df_cont(as_of, e, rate_d)
        total += drawn * df_cont(as_of, dates[-1], rate_d)
        return total

    pv = rcf_pv(r_disc)
    dv01 = (rcf_pv(r_disc + 1e-4) - rcf_pv(r_disc - 1e-4)) / 2.0

    return {
        "schema": "finstack_quant.golden/1",
        "metadata": {
            "name": "usd_rcf_fixed_1y_ref",
            "domain": "fixed_income.revolving_credit",
            "description": "Deterministic 1Y quarterly fixed-rate revolving credit facility with flat commitment, usage, and facility fees discounted on a flat 4% continuous ACT/365F curve.",
            "valuation_date": as_of.isoformat(),
            "source": "formula",
            "source_detail": "Exact quarterly ACT/360 discounted cashflow sum of drawn interest (5%), undrawn commitment fee (25 bp), drawn usage fee (10 bp), facility fee (5 bp), and maturity principal repayment on ModifiedFollowing weekends_only dates, discounted at flat 4% continuous ACT/365F.",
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
                "type": "revolving_credit",
                "spec": {
                    "id": "RCF-FIXED-1Y-REF",
                    "commitment": {"amount": "10000000", "currency": "USD"},
                    "drawn": {"amount": "5000000", "currency": "USD"},
                    "issue_date": as_of.isoformat(),
                    "maturity": mat.isoformat(),
                    "rate": {"fixed": {"rate": "0.05"}},
                    "day_count": "act_360",
                    "yield_basis": "act_360",
                    "frequency": {"count": 3, "unit": "months"},
                    "quote_compounding": {"periodic": 4},
                    "business_day_convention": "modified_following",
                    "calendar_id": "weekends_only",
                    "stub": "short_front",
                    "payment_lag_days": 0,
                    "settlement_days": 0,
                    "fees": {
                        "upfront_fee": None,
                        "commitment_fee_tiers": [{"threshold": "0", "bp": "25"}],
                        "usage_fee_tiers": [{"threshold": "0", "bp": "10"}],
                        "facility_fee_bp": 5.0,
                        "steps": [],
                    },
                    "draw_repay_spec": {"deterministic": []},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": None,
                    "recovery_rate": 0.0,
                    "leq": 0.0,
                    "commitment_steps": [],
                    "margin_steps": [],
                    "scheduled_fees": [],
                    "lc": None,
                    "oid_eir": None,
                    "attributes": {"meta": {}, "tags": ["golden", "formula"]},
                },
            },
        },
        "market": {
            "kind": "snapshot",
            "data": {
                "schema_version": 1,
                "curves": [flat_discount_curve("USD-OIS", as_of.isoformat(), r_disc)],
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
        "expected": {"npv": pv, "dv01": dv01},
        "tolerances": {
            "npv": {
                "abs": 0.01,
                "tolerance_reason": "Exact closed-form quarterly ACT/360 DCF on flat continuous ACT/365F discount curve; allows 1 cent rounding across Decimal/f64 boundaries.",
            },
            "dv01": {
                "abs": 0.01,
                "tolerance_reason": "Central +/-1 bp continuous parallel shift on the flat ACT/365F discount curve.",
            },
        },
    }


def mbs_0cpr_cashflows(face: float, wac: float, net_coupon: float, issue: date, wam: int):
    """Compute monthly level-payment MBS cashflows at 0% CPR."""
    r_m = wac / 12.0
    pmt = face * r_m / (1.0 - (1.0 + r_m) ** (-wam))
    bal = face
    flows = []
    for m in range(wam):
        p_start = add_months(issue, m)
        p_end_excl = add_months(issue, m + 1)
        p_end = p_end_excl - timedelta(days=1)
        # FNMA payment date: 25th of M+1, adjusted Following on USNY.
        pay_raw = date(p_end_excl.year, p_end_excl.month, 25)
        pay_date = following_usny(pay_raw)
        gross_int = bal * r_m
        sched_prin = pmt - gross_int if m < wam - 1 else bal
        net_int = bal * net_coupon * yf_30360(p_start, p_end_excl)
        flows.append((p_start, p_end, pay_date, bal, net_int, sched_prin))
        bal = max(0.0, bal - sched_prin)
    return flows


def mbs_spec(pool_id: str, face_str: str) -> dict:
    """Build the instrument spec for the 0% CPR FNMA 30Y reference pool."""
    return {
        "id": pool_id,
        "pool_id": "REF001",
        "agency": "fnma",
        "pool_type": "generic",
        "original_face": {"amount": face_str, "currency": "USD"},
        "current_face": {"amount": face_str, "currency": "USD"},
        "wac": 0.045,
        "coupon": 0.04,
        "servicing_fee_bp": 25.0,
        "guarantee_fee_bp": 25.0,
        "wam_months": 360,
        "issue_loan_age_months": 0,
        "issue_date": "2025-01-01",
        "maturity": "2055-01-01",
        "day_count": "30_360",
        "discount_curve_id": "USD-OIS",
        "prepayment_spec": {"curve": "constant", "cpr": 0.0},
        "attributes": {"meta": {}, "tags": ["golden", "formula"]},
        "payment_rule": {
            "month_offset": 1,
            "payment_day": {"exact_day": 25},
            "business_day_convention": "following",
            "calendar_id": "usny",
        },
    }


def build_mbs_golden() -> dict:
    """Build the pure-Python reference golden for the 0% CPR FNMA 30Y MBS."""
    as_of = date(2025, 1, 1)
    r_disc = 0.045
    flows = mbs_0cpr_cashflows(1_000_000.0, 0.045, 0.04, as_of, 360)
    pv = sum((ni + sp) * df_cont(as_of, pay, r_disc) for _, _, pay, _, ni, sp in flows)
    pv_up = sum((ni + sp) * df_cont(as_of, pay, r_disc + 1e-4) for _, _, pay, _, ni, sp in flows)
    pv_dn = sum((ni + sp) * df_cont(as_of, pay, r_disc - 1e-4) for _, _, pay, _, ni, sp in flows)
    dv01 = (pv_up - pv_dn) / 2.0
    return {
        "schema": "finstack_quant.golden/1",
        "metadata": {
            "name": "fnma_30y_4pct_0cpr_ref",
            "domain": "fixed_income.mbs_passthrough",
            "description": "Newly issued FNMA 30Y 4.0% pass-through MBS at 0% CPR (exact level-payment amortizing mortgage) discounted on a flat 4.5% continuous ACT/365F curve.",
            "valuation_date": as_of.isoformat(),
            "source": "formula",
            "source_detail": "Textbook 360-month level-payment amortization at WAC 4.5%, net coupon 4.0% (25 bp servicing + 25 bp g-fee), 0% CPR, paid on the 25th of M+1 adjusted Following on USNY, discounted at flat 4.5% continuous ACT/365F.",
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
                "type": "agency_mbs_passthrough",
                "spec": mbs_spec("FNMA-30Y-4PCT-0CPR-REF", "1000000"),
            },
        },
        "market": {
            "kind": "snapshot",
            "data": {
                "schema_version": 1,
                "curves": [flat_discount_curve("USD-OIS", as_of.isoformat(), r_disc)],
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
        "expected": {"npv": pv, "dv01": dv01},
        "tolerances": {
            "npv": {
                "abs": 0.05,
                "tolerance_reason": "Exact 360-month level-payment amortization on USNY Following payment dates; allows 5 cents across float/Decimal rounding.",
            },
            "dv01": {
                "abs": 0.05,
                "tolerance_reason": "Central +/-1 bp continuous parallel shift on the flat ACT/365F discount curve (0% CPR invariant under rate shifts).",
            },
        },
    }


def build_tba_golden() -> dict:
    """Build the pure-Python reference golden for the FNMA 30Y TBA forward."""
    as_of = date(2025, 1, 15)
    settle = date(2025, 8, 14)
    notional = 10_000_000.0
    trade_price = 98.5
    r_disc = 0.045
    flows = mbs_0cpr_cashflows(notional, 0.045, 0.04, date(2025, 8, 1), 360)

    def tba_pv(rate_d: float) -> float:
        pool_pv = sum((ni + sp) * df_cont(settle, pay, rate_d) for _, _, pay, _, ni, sp in flows)
        ai_s = notional * 0.04 * (13.0 / 360.0)
        trade_val = notional * trade_price / 100.0 + ai_s
        return (pool_pv - trade_val) * df_cont(as_of, settle, rate_d)

    pv = tba_pv(r_disc)
    dv01 = (tba_pv(r_disc + 1e-4) - tba_pv(r_disc - 1e-4)) / 2.0

    pool = mbs_spec("FNMA-30Y-4PCT-TBA-POOL", "10000000")
    pool["issue_date"] = "2025-08-01"
    pool["maturity"] = "2055-08-01"

    return {
        "schema": "finstack_quant.golden/1",
        "metadata": {
            "name": "fnma_30y_4pct_tba_ref",
            "domain": "fixed_income.tba",
            "description": "FNMA 30Y 4.0% TBA forward with explicit 0% CPR assumed pool discounted on a flat 4.5% continuous ACT/365F curve.",
            "valuation_date": as_of.isoformat(),
            "source": "formula",
            "source_detail": "Forward NPV = DF(as_of, settle) * (PoolPV(settle) - (trade_price/100 * N + AI(settle))) using explicit 0% CPR FNMA 30Y pool issued 2025-08-01, settling 2025-08-14 with 13/360 accrued interest at flat 4.5% continuous ACT/365F.",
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
                "type": "agency_tba",
                "spec": {
                    "id": "FN30-4.0-202508-REF",
                    "agency": "fnma",
                    "coupon": 0.04,
                    "term": "thirty_year",
                    "settlement_class": "a",
                    "settlement_year": 2025,
                    "settlement_month": 8,
                    "settlement_date": settle.isoformat(),
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "trade_price": trade_price,
                    "discount_curve_id": "USD-OIS",
                    "assumed_pool": pool,
                    "attributes": {"meta": {}, "tags": ["golden", "formula"]},
                },
            },
        },
        "market": {
            "kind": "snapshot",
            "data": {
                "schema_version": 1,
                "curves": [flat_discount_curve("USD-OIS", as_of.isoformat(), r_disc)],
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
        "expected": {"npv": pv, "dv01": dv01},
        "tolerances": {
            "npv": {
                "abs": 0.50,
                "tolerance_reason": "Exact forward pool PV less trade invoice discounted to as_of on flat continuous ACT/365F curve; allows 50 cents on $10M notional.",
            },
            "dv01": {
                "abs": 0.50,
                "tolerance_reason": "Central +/-1 bp continuous parallel shift on the flat ACT/365F discount curve (0% CPR invariant under rate shifts).",
            },
        },
    }


def build_dollar_roll_golden() -> dict:
    """Build the pure-Python reference golden for the FNMA 30Y dollar roll."""
    as_of = date(2025, 1, 15)
    front = date(2025, 8, 14)
    back = date(2025, 9, 11)
    front_px = 98.5
    back_px = 98.0
    r_disc = 0.045
    r_repo = 0.040
    days = (back - front).days  # 28 days

    # Generic assumed pool created at front_settle (2025-08-01), 0% CPR, 360 months, WAC=4.5%, net coupon=4.0%.
    # Accepted Other-FI Rec 15 §5 surviving-face financing rate:
    #   F * (1 + r * roll_days / 360) = B* + W
    # where F = front_dirty, B* = (100 - paydown) * back_dirty / 100, and W is
    # each foregone P&I cashflow (boundary <= back) transported to back settlement
    # on the carry/repo curve.
    flows = mbs_0cpr_cashflows(100.0, 0.045, 0.04, date(2025, 8, 1), 360)
    paydown = 0.0
    transported_w = 0.0
    for _p_start, p_end, pay, _beg_bal, ni, sp in flows:
        boundary = p_end + timedelta(days=1)
        if boundary <= back:
            paydown += sp
            cf_total = ni + sp
            if pay < back:
                transported_w += cf_total / df_cont(pay, back, r_repo)
            elif pay == back:
                transported_w += cf_total
            else:
                transported_w += cf_total * df_cont(back, pay, r_repo)
    front_ai = 100.0 * 0.04 * ((front.day - 1) / 360.0)
    back_ai = 100.0 * 0.04 * ((back.day - 1) / 360.0)
    dirty_front = front_px + front_ai
    dirty_back = back_px + back_ai
    surviving_face_pct = 100.0 - paydown
    b_star = surviving_face_pct * dirty_back / 100.0
    implied_rate = ((b_star + transported_w - dirty_front) / dirty_front) * (360.0 / days)
    df_repo = df_cont(front, back, r_repo)
    repo_rate = math.expm1(-math.log(df_repo)) / (days / 360.0)
    specialness_bp = (repo_rate - implied_rate) * 10_000.0

    notional = 10_000_000.0
    front_flows = mbs_0cpr_cashflows(notional, 0.045, 0.04, date(2025, 8, 1), 360)
    back_flows = mbs_0cpr_cashflows(notional, 0.045, 0.04, date(2025, 9, 1), 360)

    def leg_pv(leg_flows, settle: date, px: float, rate_d: float) -> float:
        pool_pv = sum((ni + sp) * df_cont(settle, pay, rate_d) for _, _, pay, _, ni, sp in leg_flows)
        ai = notional * 0.04 * ((settle.day - 1) / 360.0)
        return (pool_pv - (notional * px / 100.0 + ai)) * df_cont(as_of, settle, rate_d)

    def roll_pv(rate_d: float) -> float:
        return leg_pv(back_flows, back, back_px, rate_d) - leg_pv(front_flows, front, front_px, rate_d)

    dv01 = (roll_pv(r_disc + 1e-4) - roll_pv(r_disc - 1e-4)) / 2.0

    return {
        "schema": "finstack_quant.golden/1",
        "metadata": {
            "name": "fnma_30y_4pct_roll_ref",
            "domain": "fixed_income.dollar_roll",
            "description": "FNMA 30Y 4.0% one-month dollar roll at 0% CPR with explicit settlement dates and repo curve verifying implied financing rate and roll specialness.",
            "valuation_date": as_of.isoformat(),
            "source": "formula",
            "source_detail": "Surviving-face implied financing rate (Rec 15 §5): F*(1 + r*roll_days/360) = B* + W with surviving face B* and foregone P&I transported to back settlement on the flat 4.0% continuous ACT/365F repo curve over 28 days (2025-08-14 to 2025-09-11); specialness = (repo_rate - implied_rate) * 10,000 bp.",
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
                "type": "dollar_roll",
                "spec": {
                    "id": "FN30-4.0-ROLL-0825-0925-REF",
                    "agency": "fnma",
                    "coupon": 0.04,
                    "term": "thirty_year",
                    "settlement_class": "a",
                    "front_settlement_year": 2025,
                    "front_settlement_month": 8,
                    "back_settlement_year": 2025,
                    "back_settlement_month": 9,
                    "front_settlement_date": front.isoformat(),
                    "back_settlement_date": back.isoformat(),
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "front_price": front_px,
                    "back_price": back_px,
                    "discount_curve_id": "USD-OIS",
                    "repo_curve_id": "USD-REPO",
                    "attributes": {"meta": {}, "tags": ["golden", "formula"]},
                    "front_generic_assumptions": {
                        "pool_factor": 1.0,
                        "wac": 0.045,
                        "servicing_fee_bp": 25.0,
                        "guarantee_fee_bp": 25.0,
                        "wam_months": 360,
                        "issue_date": "2025-08-01",
                        "issue_loan_age_months": 0,
                        "maturity": "2055-08-01",
                        "payment_rule": {
                            "month_offset": 1,
                            "payment_day": {"exact_day": 25},
                            "business_day_convention": "following",
                            "calendar_id": "usny",
                        },
                        "prepayment_spec": {"curve": "constant", "cpr": 0.0},
                    },
                    "back_generic_assumptions": {
                        "pool_factor": 1.0,
                        "wac": 0.045,
                        "servicing_fee_bp": 25.0,
                        "guarantee_fee_bp": 25.0,
                        "wam_months": 360,
                        "issue_date": "2025-09-01",
                        "issue_loan_age_months": 0,
                        "maturity": "2055-09-01",
                        "payment_rule": {
                            "month_offset": 1,
                            "payment_day": {"exact_day": 25},
                            "business_day_convention": "following",
                            "calendar_id": "usny",
                        },
                        "prepayment_spec": {"curve": "constant", "cpr": 0.0},
                    },
                },
            },
        },
        "market": {
            "kind": "snapshot",
            "data": {
                "schema_version": 1,
                "curves": [
                    flat_discount_curve("USD-OIS", as_of.isoformat(), r_disc),
                    flat_discount_curve("USD-REPO", as_of.isoformat(), r_repo),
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
            "implied_financing_rate": implied_rate,
            "roll_specialness": specialness_bp,
            "dv01": dv01,
        },
        "tolerances": {
            "implied_financing_rate": {
                "abs": 1e-6,
                "tolerance_reason": "Exact 0% CPR coupon income, pull-to-par paydown, and dirty front proceeds over 28 days.",
            },
            "roll_specialness": {
                "abs": 0.01,
                "tolerance_reason": "Exact difference between ACT/360 repo rate implied by flat 4.0% continuous ACT/365F repo curve and implied financing rate in bp.",
            },
            "dv01": {
                "abs": 0.50,
                "tolerance_reason": "Central +/-1 bp continuous parallel shift on the flat ACT/365F discount curve (back leg minus front leg, 0% CPR invariant).",
            },
        },
    }


def main() -> None:
    """CLI entry point to print or write the Other-FI reference goldens."""
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    outputs = [
        ("revolving_credit/usd_rcf_fixed_1y_ref.json", build_revolving_credit_golden()),
        ("mbs_passthrough/fnma_30y_4pct_0cpr_ref.json", build_mbs_golden()),
        ("tba/fnma_30y_4pct_tba_ref.json", build_tba_golden()),
        ("dollar_roll/fnma_30y_4pct_roll_ref.json", build_dollar_roll_golden()),
    ]
    for rel, payload in outputs:
        print(rel, payload["expected"])
        if args.write:
            path = PUBLISHED_DIR / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps(payload, indent=2) + "\n")


if __name__ == "__main__":
    main()
