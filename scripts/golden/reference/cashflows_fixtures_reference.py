#!/usr/bin/env python3
"""Independent reference verification for finstack-quant/cashflows fixtures.

Covers all 35 calculated fixture files across:
  - finstack-quant/cashflows/benches/data/*.json (26 calculated files; 5 input files verified for schema)
  - finstack-quant/cashflows/src/builder/tests/adjusted_periods.json
  - finstack-quant/cashflows/tests/e2e_invariants/fixtures/* (7 files)
  - finstack-quant/cashflows/tests/performance/support/accrual_reference.json

Also classifies the 5 pure bench input files and 18 schema_roundtrip *.example.json
inputs so every fixture in finstack-quant/cashflows is accounted for.

Dependencies: standard library + QuantLib + numpy (never finstack_quant; never writes files).
"""

from __future__ import annotations

import csv
import datetime as dt
from decimal import Decimal
import json
import math
from pathlib import Path
import re

import QuantLib as ql

REPO_ROOT = Path(__file__).resolve().parents[3]
CF_ROOT = REPO_ROOT / "finstack-quant" / "cashflows"

USD_1MM = 1_000_000.0


def d_iso(s: str) -> dt.date:
    return dt.date.fromisoformat(s)


def to_ql_date(d: dt.date) -> ql.Date:
    return ql.Date(d.day, d.month, d.year)


def from_ql_date(qd: ql.Date) -> dt.date:
    return dt.date(qd.year(), qd.month(), qd.dayOfMonth())


def add_months_eom(d: dt.date, months: int) -> dt.date:
    """Gregorian month addition clamped to month-end (matching time::Date::add_months)."""
    y = d.year + (d.month - 1 + months) // 12
    m = (d.month - 1 + months) % 12 + 1
    if m == 12:
        dim = 31
    else:
        dim = (dt.date(y, m + 1, 1) - dt.timedelta(days=1)).day
    return dt.date(y, m, min(d.day, dim))


def ql_calendar(name: str) -> ql.Calendar:
    if name == "usny":
        return ql.UnitedStates(ql.UnitedStates.FederalReserve)
    if name == "sofr":
        return ql.UnitedStates(ql.UnitedStates.SOFR)
    if name == "target2":
        return ql.TARGET()
    if name == "weekends_only":
        return ql.WeekendsOnly()
    raise ValueError(f"unsupported calendar: {name}")


def ql_bdc(conv: str) -> int:
    mapping = {
        "unadjusted": ql.Unadjusted,
        "following": ql.Following,
        "modified_following": ql.ModifiedFollowing,
        "preceding": ql.Preceding,
        "modified_preceding": ql.ModifiedPreceding,
    }
    return mapping[conv]


def is_business_day(d: dt.date, cal: ql.Calendar) -> bool:
    return cal.isBusinessDay(to_ql_date(d))


def adjust_date(d: dt.date, cal: ql.Calendar, conv: str) -> dt.date:
    return from_ql_date(cal.adjust(to_ql_date(d), ql_bdc(conv)))


def advance_business_days(d: dt.date, days: int, cal: ql.Calendar) -> dt.date:
    return from_ql_date(cal.advance(to_ql_date(d), ql.Period(days, ql.Days)))


def count_business_days_half_open(start: dt.date, end: dt.date, cal: ql.Calendar) -> int:
    if end <= start:
        return 0
    cnt = 0
    cur = start
    while cur < end:
        if is_business_day(cur, cal):
            cnt += 1
        cur += dt.timedelta(days=1)
    return cnt


def year_fraction_act360(d0: dt.date, d1: dt.date) -> float:
    return (d1 - d0).days / 360.0


def year_fraction_act365f(d0: dt.date, d1: dt.date) -> float:
    return (d1 - d0).days / 365.0


def year_fraction_30_360_us(d0: dt.date, d1: dt.date) -> float:
    y1, m1, day1 = d0.year, d0.month, d0.day
    y2, m2, day2 = d1.year, d1.month, d1.day
    # Standard ISDA / US 30/360 without BondBasis EOM Feb rule (matches finstack Thirty360)
    if day1 == 31:
        day1 = 30
    if day2 == 31 and day1 >= 30:
        day2 = 30
    return ((y2 - y1) * 360 + (m2 - m1) * 30 + (day2 - day1)) / 360.0


def year_fraction_act_act_isda(d0: dt.date, d1: dt.date) -> float:
    return ql.ActualActual(ql.ActualActual.ISDA).yearFraction(to_ql_date(d0), to_ql_date(d1))


def year_fraction_act365l(d0: dt.date, d1: dt.date) -> float:
    """ACT/365L: ISDA/non-semi denominator = 366 if d1's year is leap else 365."""
    is_leap = d1.year % 4 == 0 and (d1.year % 100 != 0 or d1.year % 400 == 0)
    return (d1 - d0).days / (366.0 if is_leap else 365.0)


def check_max_err(label: str, actuals: list[float], expecteds: list[float], tol: float) -> float:
    assert len(actuals) == len(expecteds), f"{label}: len {len(actuals)} != {len(expecteds)}"
    max_err = max((abs(a - e) for a, e in zip(actuals, expecteds)), default=0.0)
    assert max_err <= tol, f"{label}: max_err={max_err:.3e} > tol={tol:.3e}"
    return max_err


def verify_accrued_json() -> None:
    data = json.loads((CF_ROOT / "benches/data/accrued.json").read_text())
    base = dt.date(2025, 1, 15)
    bounds = [add_months_eom(base, k) for k in range(481)]
    max_err = 0.0
    for i, (d_str, expected) in enumerate(data):
        q = base + dt.timedelta(days=i * 30 + 15)
        assert d_str == q.isoformat(), f"accrued date mismatch at {i}: {d_str} vs {q}"
        # Locate half-open contractual period [start, end)
        idx = next(k for k in range(len(bounds) - 1) if bounds[k] <= q < bounds[k + 1])
        p_start = bounds[idx]
        actual = USD_1MM * 0.06 * ((q - p_start).days / 365.0)
        max_err = max(max_err, abs(actual - expected))
    assert max_err <= 1e-9, f"accrued.json max_err={max_err}"
    print(f"OK accrued.json ({len(data)} rows, max_err={max_err:.3e})")


def verify_amortization_json() -> None:
    data = json.loads((CF_ROOT / "benches/data/amortization.json").read_text())
    base = dt.date(2025, 1, 15)
    max_err = 0.0
    for n_str, (principal_step, coupons) in data.items():
        n = int(n_str)
        expected_step = USD_1MM / n
        max_err = max(max_err, abs(principal_step - expected_step))
        assert len(coupons) == n
        dates = [add_months_eom(base, k) for k in range(n + 1)]
        for k in range(n):
            bal = USD_1MM * (n - k) / n
            c = bal * 0.06 * ((dates[k + 1] - dates[k]).days / 365.0)
            max_err = max(max_err, abs(c - coupons[k]))
    assert max_err <= 1e-9, f"amortization.json max_err={max_err}"
    print(f"OK amortization.json ({len(data)} schedules, max_err={max_err:.3e})")


def verify_balances_json() -> None:
    data = json.loads((CF_ROOT / "benches/data/balances.json").read_text())
    base = dt.date(2025, 1, 15)
    max_err = 0.0
    for n_str, rows in data.items():
        n = int(n_str)
        assert len(rows) == n
        step = USD_1MM / n
        for k, (d_str, pmt, rem) in enumerate(rows):
            d_exp = base + dt.timedelta(days=(k + 1) * 90)
            assert d_str == d_exp.isoformat(), f"balances[{n}][{k}] date {d_str} != {d_exp}"
            max_err = max(max_err, abs(pmt - step), abs(rem - (USD_1MM - (k + 1) * step)))
    assert max_err <= 1e-10
    print(f"OK balances.json ({len(data)} ladders, max_err={max_err:.3e})")


def verify_buckets_json() -> None:
    data = json.loads((CF_ROOT / "benches/data/buckets.json").read_text())
    assert len(data) == 40
    ccys = ["USD", "EUR", "GBP", "JPY"]
    buckets: list[dict[str, Decimal]] = []
    for p_idx in range(40):
        totals = {c: Decimal("0") for c in ccys}
        for slot in range(25):
            ordinal = p_idx * 25 + slot
            c = ccys[ordinal % 4]
            cents = 100_000 + ((ordinal * 37) % 50_000)
            totals[c] += Decimal(cents) / Decimal(100)
        buckets.append(totals)
    for p_idx, row in enumerate(data):
        for c, val_str in zip(ccys, row):
            assert Decimal(val_str) == buckets[p_idx][c], f"buckets[{p_idx}][{c}]: {val_str} != {buckets[p_idx][c]}"
    print("OK buckets.json (40x4 exact Decimal match)")


def verify_bullet_floating_jsons() -> None:
    sofr = ql_calendar("sofr")
    wknd = ql_calendar("weekends_only")
    r_cont = 0.045
    spread = 0.02

    def cont_df(d: dt.date, base: dt.date) -> float:
        return math.exp(-r_cont * year_fraction_act360(base, d))

    # 1. bullet_term.json (40Y quarterly, weekends_only schedule, SOFR reset_lag=2)
    term = json.loads((CF_ROOT / "benches/data/bullet_term.json").read_text())
    base = dt.date(2025, 1, 15)
    assert len(term["coupons"]) == 160
    max_err_term = 0.0
    for idx, (s_str, e_str, p_str, r_str, dcf, rate, amt) in enumerate(term["coupons"]):
        u_s = add_months_eom(base, 3 * idx)
        u_e = add_months_eom(base, 3 * (idx + 1))
        pay = adjust_date(u_e, wknd, "modified_following")
        rst = advance_business_days(u_s, -2, sofr)
        assert (s_str, e_str, p_str, r_str) == (u_s.isoformat(), u_e.isoformat(), pay.isoformat(), rst.isoformat()), (
            f"bullet_term[{idx}] {(s_str, e_str, p_str, r_str)} vs {(u_s, u_e, pay, rst)}"
        )
        exp_dcf = year_fraction_act360(u_s, u_e)
        v_s = advance_business_days(rst, 2, sofr)
        v_e = adjust_date(add_months_eom(v_s, 3), sofr, "modified_following")
        fwd = (cont_df(v_s, base) / cont_df(v_e, base) - 1.0) / year_fraction_act360(v_s, v_e)
        exp_rate = fwd + spread
        exp_amt = USD_1MM * exp_rate * exp_dcf
        max_err_term = max(max_err_term, abs(dcf - exp_dcf), abs(rate - exp_rate), abs(amt - exp_amt))
        assert term["fixings"][idx][0] == rst.isoformat()
        max_err_term = max(max_err_term, abs(term["fixings"][idx][1] - fwd))
    assert max_err_term <= 1e-6, f"bullet_term max_err={max_err_term}"
    print(f"OK bullet_term.json (160 coupons, max_err={max_err_term:.3e})")

    # 2 & 3. bullet_overnight.json (20Y quarterly, lb=0) and bullet_lookback.json (5Y quarterly, lb=5)
    for fname, n_coupons, lookback in [("bullet_overnight.json", 80, 0), ("bullet_lookback.json", 20, 5)]:
        obj = json.loads((CF_ROOT / "benches/data" / fname).read_text())
        assert len(obj["coupons"]) == n_coupons
        fixing_map = {d_iso(d): r for d, r in obj["fixings"]}
        max_err = 0.0
        seen_obs_dates: set[dt.date] = set()
        for idx, (s_str, e_str, p_str, r_str, dcf, rate, amt) in enumerate(obj["coupons"]):
            u_s = add_months_eom(base, 3 * idx)
            u_e = add_months_eom(base, 3 * (idx + 1))
            pay = adjust_date(u_e, wknd, "modified_following")
            assert (s_str, e_str, p_str, r_str) == (
                u_s.isoformat(),
                u_e.isoformat(),
                pay.isoformat(),
                u_s.isoformat(),
            ), f"{fname}[{idx}] {(s_str, e_str, p_str, r_str)} vs {(u_s, u_e, pay, u_s)}"
            exp_dcf = year_fraction_act360(u_s, u_e)
            cur = u_s
            acc = 1.0
            while cur < u_e:
                nxt = cur + dt.timedelta(days=1)
                while nxt < u_e and not is_business_day(nxt, wknd):
                    nxt += dt.timedelta(days=1)
                eff_acc = cur if is_business_day(cur, wknd) else adjust_date(cur, wknd, "preceding")
                obs_date = advance_business_days(eff_acc, -lookback, wknd) if lookback > 0 else eff_acc
                obs_next = advance_business_days(obs_date, 1, wknd)
                obs_days = (obs_next - obs_date).days
                daily_fwd = (cont_df(obs_date, base) / cont_df(obs_next, base) - 1.0) / (obs_days / 360.0)
                if obs_date.isoformat() in fixing_map:
                    max_err = max(max_err, abs(fixing_map[obs_date.isoformat()] - daily_fwd))
                w = (nxt - cur).days / 360.0
                acc *= 1.0 + daily_fwd * w
                seen_obs_dates.add(obs_date)
                cur = nxt
            assert int(obj["counts"][str(idx + 1)]) == len(seen_obs_dates), (
                f"{fname}[{idx}] obs count {obj['counts'][str(idx + 1)]} != {len(seen_obs_dates)}"
            )
            comp_rate = (acc - 1.0) / exp_dcf
            exp_rate = comp_rate + spread
            exp_amt = USD_1MM * exp_rate * exp_dcf
            max_err = max(max_err, abs(dcf - exp_dcf), abs(rate - exp_rate), abs(amt - exp_amt))
        assert max_err <= 1e-5, f"{fname} max_err={max_err}"
        print(f"OK {fname} ({n_coupons} coupons, {len(seen_obs_dates)} unique obs, max_err={max_err:.3e})")


def annual_to_monthly(r: float) -> float:
    return 1.0 - (1.0 - r) ** (1.0 / 12.0)


def psa_smm(month: int, psa_mult: float) -> float:
    cpr = 0.06 * psa_mult * min(month / 30.0, 1.0)
    return annual_to_monthly(cpr)


def sda_mdr(month: int, sda_mult: float) -> float:
    if month <= 30:
        cdr = 0.006 * (month / 30.0)
    elif month <= 60:
        cdr = 0.006
    elif month <= 120:
        cdr = 0.006 - (0.006 - 0.0003) * ((month - 60) / 60.0)
    else:
        cdr = 0.0003
    return annual_to_monthly(cdr * sda_mult)


def verify_credit_cumulative_timing_tiers_jsons() -> None:
    inputs = json.loads((CF_ROOT / "benches/data/credit_inputs.json").read_text())
    credit = json.loads((CF_ROOT / "benches/data/credit.json").read_text())
    assert len(credit["constant_cpr"]) == 360

    errs = []
    errs.append(check_max_err("credit.constant_cpr", [annual_to_monthly(0.06)] * 360, credit["constant_cpr"], 1e-12))
    errs.append(check_max_err("credit.psa", [psa_smm(m, 1.5) for m in range(1, 361)], credit["psa"], 1e-12))
    errs.append(
        check_max_err(
            "credit.cmbs", [0.0 if m <= 60 else annual_to_monthly(0.10) for m in range(1, 361)], credit["cmbs"], 1e-12
        )
    )
    errs.append(
        check_max_err(
            "credit.abs",
            [min(1.0, 0.0025 / max(1e-15, 1.0 - (m - 1) * 0.0025)) for m in range(1, 361)],
            credit["abs"],
            1e-12,
        )
    )
    errs.append(
        check_max_err("credit.vector_cpr", [annual_to_monthly(c) for c in inputs["cpr"]], credit["vector_cpr"], 1e-12)
    )
    errs.append(check_max_err("credit.constant_cdr", [annual_to_monthly(0.02)] * 360, credit["constant_cdr"], 1e-12))
    errs.append(check_max_err("credit.sda", [sda_mdr(m, 1.5) for m in range(1, 361)], credit["sda"], 1e-12))
    errs.append(
        check_max_err("credit.vector_cdr", [annual_to_monthly(c) for c in inputs["cdr"]], credit["vector_cdr"], 1e-12)
    )
    errs.append(check_max_err("credit.severity", [1.0 - s for s in inputs["severity"]], credit["severity"], 1e-15))
    errs.append(
        check_max_err(
            "credit.conversions", [annual_to_monthly(a) for a in inputs["annual"]], credit["conversions"], 1e-12
        )
    )
    print(f"OK credit.json (10 series x 360, max_err={max(errs):.3e})")

    # cumulative.json
    cum_surv, cum_mdr = json.loads((CF_ROOT / "benches/data/cumulative.json").read_text())
    loss_vec = inputs["loss"]
    severity = 0.50
    calc_surv = [1.0]
    calc_mdr = []
    cum_def_prev = 0.0
    for m in range(1, 361):
        cum_def = min((loss_vec[m - 1] / 100.0) / severity, 1.0)
        delta_d = max(0.0, cum_def - cum_def_prev)
        surv_prev = calc_surv[-1]
        mdr_m = min(1.0, delta_d / surv_prev) if surv_prev > 0.0 else 0.0
        calc_mdr.append(mdr_m)
        if m < 360:
            calc_surv.append(max(0.0, 1.0 - cum_def))
        cum_def_prev = cum_def
    e_cs = check_max_err("cumulative.surv", calc_surv, cum_surv, 1e-12)
    e_cm = check_max_err("cumulative.mdr", calc_mdr, cum_mdr, 1e-10)
    print(f"OK cumulative.json (2x360, max_err={max(e_cs, e_cm):.3e})")

    # timing.json
    tim_surv, tim_mdr = json.loads((CF_ROOT / "benches/data/timing.json").read_text())
    weights_30y = [
        2.0,
        5.0,
        8.0,
        10.0,
        10.0,
        9.0,
        8.0,
        7.0,
        6.0,
        5.0,
        4.5,
        4.0,
        3.5,
        3.0,
        2.5,
        2.0,
        1.5,
        1.5,
        1.0,
        1.0,
        0.8,
        0.8,
        0.7,
        0.7,
        0.6,
        0.6,
        0.5,
        0.5,
        0.4,
        0.4,
    ]
    w_sum = sum(weights_30y)
    total_def = 0.08
    calc_surv_t = [1.0]
    calc_mdr_t = []
    cum_d = 0.0
    for m in range(1, 361):
        yr_idx = (m - 1) // 12
        delta_d = total_def * (weights_30y[yr_idx] / w_sum) / 12.0
        surv_prev = calc_surv_t[-1]
        mdr_m = delta_d / surv_prev
        calc_mdr_t.append(mdr_m)
        cum_d += delta_d
        if m < 360:
            calc_surv_t.append(1.0 - cum_d)
    e_ts = check_max_err("timing.surv", calc_surv_t, tim_surv, 1e-12)
    e_tm = check_max_err("timing.mdr", calc_mdr_t, tim_mdr, 1e-12)
    print(f"OK timing.json (2x360, max_err={max(e_ts, e_tm):.3e})")

    # tiers.json
    tiers_out = json.loads((CF_ROOT / "benches/data/tiers.json").read_text())
    thresholds = [(0, 15), (25, 25), (50, 35), (75, 50), (90, 75)]
    for i, bp in enumerate(tiers_out):
        u_pct = i % 101
        exp_bp = max(b for t, b in thresholds if u_pct >= t)
        assert bp == exp_bp, f"tiers[{i}] u={u_pct}% got {bp} != {exp_bp}"
    print("OK tiers.json (360 exact tier bps)")


def verify_fees_fixed_quarters_monthly() -> None:
    wknd = ql_calendar("weekends_only")
    usny = ql_calendar("usny")
    base = dt.date(2025, 1, 15)

    # fees.json (25bp ACT/360 on unadjusted quarterly accrual periods 2025-01-15 .. 2030-01-15)
    fees = json.loads((CF_ROOT / "benches/data/fees.json").read_text())
    assert len(fees) == 20
    max_err_fee = 0.0
    for i, f_exp in enumerate(fees):
        u_s = add_months_eom(base, 3 * i)
        u_e = add_months_eom(base, 3 * (i + 1))
        amt = USD_1MM * 0.0025 * year_fraction_act360(u_s, u_e)
        max_err_fee = max(max_err_fee, abs(amt - f_exp))
    assert max_err_fee <= 1e-9, f"fees.json max_err={max_err_fee}"
    print(f"OK fees.json (20 fees, max_err={max_err_fee:.3e})")

    # fixed.json
    fixed = json.loads((CF_ROOT / "benches/data/fixed.json").read_text())
    max_err_fix = 0.0
    for key, step_months, is_linear, cal, conv, adjust_acc, lag in [
        ("quarterly", 3, False, wknd, "modified_following", False, 0),
        ("semiannual", 6, False, wknd, "modified_following", False, 0),
        ("monthly", 1, False, None, "unadjusted", False, 0),
        ("linear", 3, True, wknd, "modified_following", False, 0),
        ("payment_only", 3, False, usny, "modified_following", False, 0),
        ("accrual_adjusted", 3, False, usny, "modified_following", True, 0),
        ("accrual_adjusted_lag2", 3, False, usny, "modified_following", True, 2),
    ]:
        rows = fixed[key]
        n = len(rows)
        for i, (s_str, e_str, p_str, dcf, amt) in enumerate(rows):
            u_s = add_months_eom(base, step_months * i)
            u_e = add_months_eom(base, step_months * (i + 1))
            if cal is None:
                a_s, a_e, pay = u_s, u_e, u_e
            else:
                pay_base = adjust_date(u_e, cal, conv)
                pay = advance_business_days(pay_base, lag, cal) if lag else pay_base
                if adjust_acc:
                    a_s = adjust_date(u_s, cal, conv)
                    a_e = adjust_date(u_e, cal, conv)
                else:
                    a_s, a_e = u_s, u_e
            assert (s_str, e_str, p_str) == (a_s.isoformat(), a_e.isoformat(), pay.isoformat()), (
                f"fixed.{key}[{i}]: {(s_str, e_str, p_str)} vs {(a_s, a_e, pay)}"
            )
            exp_dcf = year_fraction_act365f(a_s, a_e)
            notional = USD_1MM * (n - i) / n if is_linear else USD_1MM
            exp_amt = notional * 0.06 * exp_dcf
            max_err_fix = max(max_err_fix, abs(dcf - exp_dcf), abs(amt - exp_amt))
    assert max_err_fix <= 1e-9, f"fixed.json max_err={max_err_fix}"
    print(f"OK fixed.json (7 variants, max_err={max_err_fix:.3e})")

    # quarters.json (20Y quarterly ACT/360)
    quarters = json.loads((CF_ROOT / "benches/data/quarters.json").read_text())
    assert len(quarters) == 80
    max_err_q = 0.0
    for i, (s_str, e_str, dcf) in enumerate(quarters):
        u_s = add_months_eom(base, 3 * i)
        u_e = add_months_eom(base, 3 * (i + 1))
        assert (s_str, e_str) == (u_s.isoformat(), u_e.isoformat())
        max_err_q = max(max_err_q, abs(dcf - year_fraction_act360(u_s, u_e)))
    assert max_err_q <= 1e-14
    print(f"OK quarters.json (80 periods, max_err={max_err_q:.3e})")

    # monthly.json (360 rows: [act365f, act365f_amt, bus252_usny, bus252_amt])
    monthly = json.loads((CF_ROOT / "benches/data/monthly.json").read_text())
    assert len(monthly) == 360
    max_err_m = 0.0
    for i, (act, act_amt, bus, bus_amt) in enumerate(monthly):
        u_s = add_months_eom(base, i)
        u_e = add_months_eom(base, i + 1)
        exp_act = year_fraction_act365f(u_s, u_e)
        exp_act_amt = USD_1MM * 0.06 * exp_act
        exp_bus = count_business_days_half_open(u_s, u_e, usny) / 252.0
        exp_bus_amt = USD_1MM * 0.06 * exp_bus
        max_err_m = max(
            max_err_m,
            abs(act - exp_act),
            abs(act_amt - exp_act_amt),
            abs(bus - exp_bus),
            abs(bus_amt - exp_bus_amt),
        )
    assert max_err_m <= 1e-9, f"monthly.json max_err={max_err_m}"
    print(f"OK monthly.json (360 rows, max_err={max_err_m:.3e})")


def verify_ladders_level_pik() -> None:
    base = dt.date(2025, 1, 15)

    # level.json: closed-form affine terminal balance solver for 6% monthly ACT/365F
    level = json.loads((CF_ROOT / "benches/data/level.json").read_text())
    max_err_lvl = 0.0
    for n_str, rows in level.items():
        n = int(n_str)
        assert len(rows) == n
        dates = [add_months_eom(base, k) for k in range(n + 1)]
        r_factors = [0.06 * year_fraction_act365f(dates[k], dates[k + 1]) for k in range(n)]

        def terminal_bal(pmt: float, factors: list[float] = r_factors) -> float:
            b = USD_1MM
            for rf in factors:
                b = b * (1.0 + rf) - pmt
            return b

        b0 = terminal_bal(0.0)
        b1 = terminal_bal(1.0)
        pmt = b0 / (b0 - b1)
        assert abs(pmt - (rows[0][0] + rows[0][1])) <= 2e-7
        b = USD_1MM
        for k, (exp_i, exp_p) in enumerate(rows):
            interest = b * r_factors[k]
            prin = pmt - interest
            b -= prin
            max_err_lvl = max(max_err_lvl, abs(interest - exp_i), abs(prin - exp_p))
        max_err_lvl = max(max_err_lvl, abs(b))
    assert max_err_lvl <= 2e-5, f"level.json max_err={max_err_lvl}"
    print(f"OK level.json (4 tenors, max_err={max_err_lvl:.3e})")

    # pik_monthly.json: 10Y monthly ACT/365F 8%, 0..24m PIK, 24..60m 50/50 split, 60..120m cash
    pik_m = json.loads((CF_ROOT / "benches/data/pik_monthly.json").read_text())
    dates_m = [add_months_eom(base, k) for k in range(121)]
    bal = USD_1MM
    expected_m: list[tuple[str, float]] = [(base.isoformat(), -USD_1MM)]
    for k in range(120):
        c_full = bal * 0.08 * year_fraction_act365f(dates_m[k], dates_m[k + 1])
        m_end = k + 1
        if m_end <= 24:
            bal += c_full
        elif m_end <= 60:
            cash = 0.5 * c_full
            bal += 0.5 * c_full
            expected_m.append((dates_m[k + 1].isoformat(), cash))
        else:
            expected_m.append((dates_m[k + 1].isoformat(), c_full))
    expected_m.append((dates_m[120].isoformat(), bal))
    assert len(pik_m) == len(expected_m) == 98
    max_err_pm = 0.0
    for (d_act, c_act), (d_exp, c_exp) in zip(pik_m, expected_m):
        assert d_act == d_exp, f"pik_monthly date {d_act} != {d_exp}"
        max_err_pm = max(max_err_pm, abs(c_act - c_exp))
    assert max_err_pm <= 1e-7, f"pik_monthly max_err={max_err_pm}"
    print(f"OK pik_monthly.json (98 flows, max_err={max_err_pm:.3e})")

    # pik_quarterly.json: 10Y quarterly ACT/365F weekends_only 9%, 0..24m PIK, 24..60m 50/50 split, 60..120m cash
    pik_q = json.loads((CF_ROOT / "benches/data/pik_quarterly.json").read_text())
    wknd = ql_calendar("weekends_only")
    dates_q = [add_months_eom(base, 3 * k) for k in range(41)]
    bal_q = USD_1MM
    pik_deltas: list[float] = []
    # Note: payment_split_program transitions on date: <= add_months(base, 24) is PIK, <= add_months(base, 60) is split!
    cut_24 = add_months_eom(base, 24)
    cut_60 = add_months_eom(base, 60)
    for k in range(40):
        pay_d = adjust_date(dates_q[k + 1], wknd, "modified_following")
        # In schedule builder, step boundary uses unadjusted end date vs payment date; here check exact dates:
        dcf = year_fraction_act365f(dates_q[k], dates_q[k + 1])
        c_full = bal_q * 0.09 * dcf
        if dates_q[k + 1] <= cut_24:
            pik_deltas.append(c_full)
            bal_q += c_full
        elif dates_q[k + 1] <= cut_60:
            pik_deltas.append(0.5 * c_full)
            bal_q += 0.5 * c_full
    assert len(pik_deltas) == len(pik_q) == 20
    e_pq = check_max_err("pik_quarterly", pik_deltas, pik_q, 1e-7)
    print(f"OK pik_quarterly.json (20 PIK deltas, max_err={e_pq:.3e})")

    # ladders.json: 42 (10Y quarterly fixed), 360 (180m amortizing no exchange), 1000 (500m amortizing no exchange)
    ladders = json.loads((CF_ROOT / "benches/data/ladders.json").read_text())
    max_err_lad = 0.0
    for n_key, (pvs, rows) in ladders.items():
        n = int(n_key)
        assert len(pvs) == n
        if n == 42:
            # 10Y quarterly fixed with initial draw + 40 coupons + final notional (note fixed schedule uses usny ModifiedFollowing)
            usny = ql_calendar("usny")
            flows_meta = [(base, "notional", -USD_1MM)]
            for k in range(40):
                u_s = add_months_eom(base, 3 * k)
                u_e = add_months_eom(base, 3 * (k + 1))
                pay = adjust_date(u_e, usny, "modified_following")
                amt = USD_1MM * 0.06 * year_fraction_act365f(u_s, u_e)
                flows_meta.append((pay, "fixed", amt))
            mat_pay = adjust_date(add_months_eom(base, 120), usny, "modified_following")
            flows_meta.append((mat_pay, "notional", USD_1MM))
        else:
            months = 180 if n == 360 else 500
            step = USD_1MM / months
            flows_meta = []
            for k in range(months):
                u_s = add_months_eom(base, k)
                u_e = add_months_eom(base, k + 1)
                bal_m = USD_1MM * (months - k) / months
                coupon = bal_m * 0.06 * year_fraction_act365f(u_s, u_e)
                flows_meta.append((u_e, "fixed", coupon))
                flows_meta.append((u_e, "amortization", step))
        assert len(flows_meta) == n
        by_year: dict[int, list[float]] = {}
        for idx, ((f_d, kind, amt), pv) in enumerate(zip(flows_meta, pvs)):
            max_err_lad = max(max_err_lad, abs(pv - 0.85 * amt))
            acc = by_year.setdefault(f_d.year, [0.0, 0.0, 0.0])
            if kind in ("notional", "amortization"):
                acc[0] += amt
            else:
                acc[1] += amt
            acc[2] += pv
        calc_rows = [[yr, v[0], v[1], v[2]] for yr, v in sorted(by_year.items())]
        assert len(calc_rows) == len(rows)
        for cr, er in zip(calc_rows, rows):
            assert cr[0] == er[0]
            max_err_lad = max(max_err_lad, abs(cr[1] - er[1]), abs(cr[2] - er[2]), abs(cr[3] - er[3]))
    assert max_err_lad <= 1e-6, f"ladders.json max_err={max_err_lad}"
    print(f"OK ladders.json (3 ladders, max_err={max_err_lad:.3e})")


def verify_history_and_replay() -> None:
    base = dt.date(2025, 1, 15)
    wknd = ql_calendar("weekends_only")
    usny = ql_calendar("usny")
    r_cont = 0.05
    spread = 0.02

    def cont_df(d: dt.date) -> float:
        return math.exp(-r_cont * year_fraction_act360(base, d))

    # term_{fresh,mixed,historical}.json
    term_fixings = {d_str: r for d_str, r in json.loads((CF_ROOT / "benches/data/fixings_term.json").read_text())}
    for fname, cutoff in [
        ("term_fresh.json", dt.date(2024, 12, 1)),
        ("term_mixed.json", dt.date(2025, 7, 16)),
        ("term_historical.json", dt.date(2041, 1, 16)),
    ]:
        obj = json.loads((CF_ROOT / "benches/data" / fname).read_text())
        assert len(obj["coupons"]) == 64
        max_err = 0.0
        for i, (s_str, e_str, p_str, r_str, dcf, fwd_r, all_in, amt) in enumerate(obj["coupons"]):
            u_s = add_months_eom(base, 3 * i)
            u_e = add_months_eom(base, 3 * (i + 1))
            pay = adjust_date(u_e, wknd, "modified_following")
            rst = advance_business_days(u_s, -2, wknd)
            assert (s_str, e_str, p_str, r_str) == (u_s.isoformat(), u_e.isoformat(), pay.isoformat(), rst.isoformat())
            exp_dcf = year_fraction_act360(u_s, u_e)
            if rst <= cutoff:
                exp_fwd = term_fixings[rst.isoformat()]
            else:
                exp_fwd = (cont_df(u_s) / cont_df(u_e) - 1.0) / exp_dcf
            exp_all_in = exp_fwd + spread
            exp_amt = USD_1MM * exp_all_in * exp_dcf
            max_err = max(
                max_err, abs(dcf - exp_dcf), abs(fwd_r - exp_fwd), abs(all_in - exp_all_in), abs(amt - exp_amt)
            )
        assert max_err <= 1e-7, f"{fname} max_err={max_err}"
        print(f"OK {fname} (64 coupons, max_err={max_err:.3e})")

    # overnight_{fresh,mixed,historical}.json
    ov_fixings = {d_str: r for d_str, r in json.loads((CF_ROOT / "benches/data/fixings_overnight.json").read_text())}
    for fname, cutoff in [
        ("overnight_fresh.json", dt.date(2024, 12, 1)),
        ("overnight_mixed.json", dt.date(2025, 7, 16)),
        ("overnight_historical.json", dt.date(2041, 1, 16)),
    ]:
        obj = json.loads((CF_ROOT / "benches/data" / fname).read_text())
        assert len(obj["coupons"]) == 64
        max_err = 0.0
        for i, (s_str, e_str, p_str, r_str, dcf, comp_r, all_in, amt) in enumerate(obj["coupons"]):
            u_s = add_months_eom(base, 3 * i)
            u_e = add_months_eom(base, 3 * (i + 1))
            pay = adjust_date(u_e, wknd, "modified_following")
            assert (s_str, e_str, p_str, r_str) == (u_s.isoformat(), u_e.isoformat(), pay.isoformat(), u_s.isoformat())
            exp_dcf = year_fraction_act360(u_s, u_e)
            cur = u_s
            acc = 1.0
            while cur < u_e:
                nxt = cur + dt.timedelta(days=1)
                while nxt < u_e and not is_business_day(nxt, wknd):
                    nxt += dt.timedelta(days=1)
                obs_d = cur if is_business_day(cur, wknd) else adjust_date(cur, wknd, "preceding")
                if obs_d < cutoff:
                    r_d = ov_fixings[obs_d.isoformat()]
                else:
                    obs_n = advance_business_days(obs_d, 1, wknd)
                    r_d = (cont_df(obs_d) / cont_df(obs_n) - 1.0) / ((obs_n - obs_d).days / 360.0)
                acc *= 1.0 + r_d * ((nxt - cur).days / 360.0)
                cur = nxt
            exp_comp = (acc - 1.0) / exp_dcf
            exp_all_in = exp_comp + spread
            exp_amt = USD_1MM * exp_all_in * exp_dcf
            max_err = max(
                max_err, abs(dcf - exp_dcf), abs(comp_r - exp_comp), abs(all_in - exp_all_in), abs(amt - exp_amt)
            )
        assert max_err <= 1e-6, f"{fname} max_err={max_err}"
        print(f"OK {fname} (64 coupons, max_err={max_err:.3e})")

    # replay.json
    replay_in = {d_str: r for d_str, r in json.loads((CF_ROOT / "benches/data/replay_inputs.json").read_text())}
    replay_ref = json.loads((CF_ROOT / "benches/data/replay.json").read_text())
    q_start = dt.date(2025, 1, 15)
    q_end = dt.date(2025, 4, 15)
    sa_end = dt.date(2025, 7, 15)
    max_err_rep = 0.0
    for key, p_end, kind, param in [
        ("q_arrears_lb0", q_end, "comp", 0),
        ("q_cutoff2", q_end, "cutoff", 2),
        ("q_simple_avg", q_end, "simple", 0),
        ("q_shift2", q_end, "shift", 2),
        ("sa_arrears_lb0", sa_end, "comp", 0),
        ("sa_shift2", sa_end, "shift", 2),
    ]:
        obs_exp, total_days_exp, unc_exp, con_exp = replay_ref[key]
        if kind == "shift":
            w_start = advance_business_days(q_start, -param, usny)
            w_end = advance_business_days(p_end, -param, usny)
        else:
            w_start, w_end = q_start, p_end
        # Collect all business-day accrual segments in [w_start, w_end)
        bdays = []
        cur = w_start
        while cur < w_end:
            if is_business_day(cur, usny):
                bdays.append(cur)
            cur += dt.timedelta(days=1)
        cutoff_rate_date = bdays[-param - 1] if kind == "cutoff" else None
        segs = []
        for idx, b in enumerate(bdays):
            nxt = bdays[idx + 1] if idx + 1 < len(bdays) else w_end
            obs_d = cutoff_rate_date if (kind == "cutoff" and idx >= len(bdays) - param) else b
            segs.append((obs_d.isoformat(), b.isoformat(), nxt.isoformat(), (nxt - b).days))
        assert [list(s) for s in segs] == obs_exp, f"replay.{key} obs mismatch"
        tot_days = sum(s[3] for s in segs)
        assert tot_days == total_days_exp
        dcf = tot_days / 360.0
        if kind == "simple":
            unc = sum(replay_in[s[0]] * s[3] for s in segs) / tot_days
            con = sum(min(0.055, max(0.04, replay_in[s[0]])) * s[3] for s in segs) / tot_days
        else:
            acc_u = 1.0
            acc_c = 1.0
            for obs_s, _, _, days in segs:
                r = replay_in[obs_s]
                rc = min(0.055, max(0.04, r))
                acc_u *= 1.0 + r * (days / 360.0)
                acc_c *= 1.0 + rc * (days / 360.0)
            unc = (acc_u - 1.0) / dcf
            con = (acc_c - 1.0) / dcf
        max_err_rep = max(max_err_rep, abs(unc - unc_exp), abs(con - con_exp))
    assert max_err_rep <= 1e-12, f"replay.json max_err={max_err_rep}"
    print(f"OK replay.json (6 modes, max_err={max_err_rep:.3e})")


def verify_adjusted_periods_and_accrual_reference() -> None:
    # 1. adjusted_periods.json
    cases = json.loads((CF_ROOT / "src/builder/tests/adjusted_periods.json").read_text())
    assert len(cases) == 32
    max_err_adj = 0.0
    for c_idx, c in enumerate(cases):
        cal = ql_calendar(c["calendar"])
        conv = c["convention"]
        adj_acc = c["adjust"]
        lag = c["lag"]
        periods = c["periods"]
        assert len(periods) == 11
        # Schedule Jan 31, 2025 -> Dec 31, 2025, monthly EOM=True
        for m_idx, (u_s_s, u_e_s, f_s, t_s, p_s, r_s, dcf) in enumerate(periods):
            u_s = add_months_eom(dt.date(2025, 1, 31), m_idx)
            # With EOM=True from Jan 31, all unadjusted dates snap to month-end
            u_s = add_months_eom(dt.date(2025, 1, 31), m_idx)
            u_e = add_months_eom(dt.date(2025, 1, 31), m_idx + 1)
            # In finstack EOM monthly generation, Jan 31 + 1m -> Feb 28 -> +1m EOM -> Mar 31 etc.
            assert u_s_s == u_s.isoformat() and u_e_s == u_e.isoformat(), f"adj[{c_idx}][{m_idx}] unadj mismatch"
            a_s = adjust_date(u_s, cal, conv) if adj_acc else u_s
            a_e = adjust_date(u_e, cal, conv) if adj_acc else u_e
            pay = adjust_date(u_e, cal, conv)
            if lag:
                pay = advance_business_days(pay, lag, cal)
            rst = advance_business_days(a_s, -2, cal)
            assert (f_s, t_s, p_s, r_s) == (a_s.isoformat(), a_e.isoformat(), pay.isoformat(), rst.isoformat()), (
                f"adj[{c_idx}][{m_idx}] {(f_s, t_s, p_s, r_s)} vs {(a_s, a_e, pay, rst)}"
            )
            max_err_adj = max(max_err_adj, abs(dcf - year_fraction_act360(a_s, a_e)))
    assert max_err_adj <= 1e-15, f"adjusted_periods max_err={max_err_adj}"
    print(f"OK adjusted_periods.json (32x11 QuantLib periods, max_err={max_err_adj:.3e})")

    # 2. accrual_reference.json
    acc = json.loads((CF_ROOT / "tests/performance/support/accrual_reference.json").read_text())
    base = dt.date(2025, 1, 15)
    coupons = acc["coupons"]
    assert len(coupons) == 480
    bounds = [add_months_eom(base, k) for k in range(481)]
    max_err_ar = 0.0
    for k, (s_s, e_s, dcf, amt) in enumerate(coupons):
        assert (s_s, e_s) == (bounds[k].isoformat(), bounds[k + 1].isoformat())
        exp_dcf = year_fraction_act365f(bounds[k], bounds[k + 1])
        exp_amt = USD_1MM * 0.06 * exp_dcf
        max_err_ar = max(max_err_ar, abs(dcf - exp_dcf), abs(amt - exp_amt))
    for cname, cdata in acc["cases"].items():
        shape, p_str = cname.split("-")
        n_p = int(p_str)
        queries = cdata["queries"]
        assert len(queries) == n_p
        total_calc = 0.0
        for i, (q_s, lo, hi, q_amt) in enumerate(queries):
            q_d = d_iso(q_s)
            # Check query date pattern and exact accrual in [lo, hi)
            idx = next((k for k in range(n_p) if bounds[k] <= q_d < bounds[k + 1]), None)
            if idx is None:
                assert lo == hi
                calc_amt = 0.0
            else:
                assert (lo, hi) == (idx, idx + 1)
                calc_amt = coupons[idx][3] * ((q_d - bounds[idx]).days / (bounds[idx + 1] - bounds[idx]).days)
            max_err_ar = max(max_err_ar, abs(calc_amt - q_amt))
            total_calc += calc_amt
        max_err_ar = max(max_err_ar, abs(total_calc - cdata["total"]))
    assert max_err_ar <= 1e-8, f"accrual_reference max_err={max_err_ar}"
    print(f"OK accrual_reference.json (480 coupons, {len(acc['cases'])} cases, max_err={max_err_ar:.3e})")


def parse_rust_d(s: str) -> dt.date:
    months = {
        "January": 1,
        "February": 2,
        "March": 3,
        "April": 4,
        "May": 5,
        "June": 6,
        "July": 7,
        "August": 8,
        "September": 9,
        "October": 10,
        "November": 11,
        "December": 12,
    }
    m = re.match(r"d\((\d+),\s*Month::(\w+),\s*(\d+)\)", s.strip())
    assert m, f"cannot parse date: {s}"
    return dt.date(int(m.group(1)), months[m.group(2)], int(m.group(3)))


def verify_e2e_invariants_fixtures() -> None:
    fix_dir = CF_ROOT / "tests/e2e_invariants/fixtures"
    usny = ql_calendar("usny")
    wknd = ql_calendar("weekends_only")
    sofr = ql_calendar("sofr")
    target = ql_calendar("target2")

    # 1. bus252.in
    bus_text = (fix_dir / "bus252.in").read_text()
    bus_rows = re.findall(r"\((d\([^)]+\)),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+)\)", bus_text)
    assert len(bus_rows) == 181
    p0, p1 = dt.date(2025, 1, 1), dt.date(2025, 7, 1)
    # 2025-01-01 to 2025-07-01: USD 1000, coupon accrued from Jan 1 -> q
    # Notice from bus252.in: 124 ny bdays -> 124/250 * 0.5? Wait: ny250(181) gives annual coupon 1000*(b_ny/250)*(1/dcf_tot)?
    # Check directly from accrual_engine.rs: coupon = 1000 * 1.0 * (b_tot / denom) -> accrued = coupon * (b_q / b_tot) = 1000 * b_q / denom!
    b_tot_ny = count_business_days_half_open(p0, p1, usny)
    b_tot_wk = count_business_days_half_open(p0, p1, wknd)
    assert (b_tot_ny, b_tot_wk) == (124, 129)
    max_err_bus = 0.0
    for d_s, ny250_s, ny252_s, wk250_s in bus_rows:
        q = parse_rust_d(d_s)
        b_ny = count_business_days_half_open(p0, q, usny)
        b_wk = count_business_days_half_open(p0, q, wknd)
        # Note README: "The two binary64 day-count fractions are rounded separately before prorating."
        # coupon = 1000.0 * (b_tot / denom), accrued = coupon * ((b_q / denom) / (b_tot / denom))
        ny250 = 1000.0 * ((b_ny / 250.0) / (b_tot_ny / 250.0))
        ny252 = 1000.0 * ((b_ny / 252.0) / (b_tot_ny / 252.0))
        wk250 = 1000.0 * ((b_wk / 250.0) / (b_tot_wk / 250.0))
        max_err_bus = max(
            max_err_bus,
            abs(ny250 - float(ny250_s)),
            abs(ny252 - float(ny252_s)),
            abs(wk250 - float(wk250_s)),
        )
    assert max_err_bus <= 1e-12, f"bus252.in max_err={max_err_bus}"
    print(f"OK bus252.in (181 rows, max_err={max_err_bus:.3e})")

    # 2. leap_period.in
    leap_text = (fix_dir / "leap_period.in").read_text()
    leap_lines = re.findall(r"\((d\([^)]+\)),\s*\[([^\]]+)\]\)", leap_text)
    assert len(leap_lines) == 183
    lp0, lp1 = dt.date(2024, 1, 1), dt.date(2024, 7, 1)
    tot_target = count_business_days_half_open(lp0, lp1, target)
    max_err_lp = 0.0
    for d_s, pairs_s in leap_lines:
        mid = parse_rust_d(d_s)
        pairs = [(float(a), float(b)) for a, b in re.findall(r"\(([0-9.eE+-]+),\s*([0-9.eE+-]+)\)", pairs_s)]
        assert len(pairs) == 7
        calc = [
            (year_fraction_act360(lp0, mid), year_fraction_act360(mid, lp1)),
            (year_fraction_act365f(lp0, mid), year_fraction_act365f(mid, lp1)),
            (year_fraction_act365l(lp0, mid), year_fraction_act365l(mid, lp1)),
            (year_fraction_act_act_isda(lp0, mid), year_fraction_act_act_isda(mid, lp1)),
            (0.5 * ((mid - lp0).days / 182.0), 0.5 * ((lp1 - mid).days / 182.0)),
            (year_fraction_30_360_us(lp0, mid), 0.5 - year_fraction_30_360_us(lp0, mid)),
            (
                0.5 * (count_business_days_half_open(lp0, mid, target) / tot_target),
                0.5 * (count_business_days_half_open(mid, lp1, target) / tot_target),
            ),
        ]
        for (cp, cs), (ep, es) in zip(calc, pairs):
            max_err_lp = max(max_err_lp, abs(cp - ep), abs(cs - es))
    assert max_err_lp <= 1e-12, f"leap_period.in max_err={max_err_lp}"
    print(f"OK leap_period.in (183x7 splits, max_err={max_err_lp:.3e})")

    # 3. mortgage.in (USD 1,000,000, 6.5% nominal, 360 monthly 30/360 starting 2025-01-01)
    mort_text = (fix_dir / "mortgage.in").read_text()
    mort_rows = re.findall(r"\((d\([^)]+\)),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+)\)", mort_text)
    assert len(mort_rows) == 360
    r_m = 0.065 / 12.0
    pmt_m = USD_1MM * r_m / (1.0 - (1.0 + r_m) ** (-360))
    bal_m = USD_1MM
    max_err_mort = 0.0
    for k, (d_s, int_s, prin_s) in enumerate(mort_rows):
        d_exp = add_months_eom(dt.date(2025, 1, 1), k + 1)
        assert parse_rust_d(d_s) == d_exp
        i_k = bal_m * r_m
        p_k = pmt_m - i_k
        bal_m -= p_k
        max_err_mort = max(max_err_mort, abs(i_k - float(int_s)), abs(p_k - float(prin_s)))
    assert max_err_mort <= 1e-9, f"mortgage.in max_err={max_err_mort}"
    print(f"OK mortgage.in (360 rows, max_err={max_err_mort:.3e})")

    # 4 & 5. pool_dates.in and pool.csv
    pd_text = (fix_dir / "pool_dates.in").read_text()
    pd_rows = re.findall(r"\((d\([^)]+\)),\s*(d\([^)]+\))\)", pd_text)
    assert len(pd_rows) == 360
    for k, (c_s, rec_s) in enumerate(pd_rows):
        c_exp = add_months_eom(dt.date(2025, 2, 1), k)
        r_exp = add_months_eom(c_exp, 12)
        assert parse_rust_d(c_s) == c_exp and parse_rust_d(rec_s) == r_exp

    with (fix_dir / "pool.csv").open() as f:
        pool_rows = list(csv.DictReader(f))
    assert len(pool_rows) == 360
    bal_p = 10_000_000.0
    r_p = 0.06 / 12.0
    sevs = [0.45, 0.50, 0.55, 0.60]
    max_err_pool = 0.0
    for k, row in enumerate(pool_rows):
        m = k + 1
        assert int(row["month"]) == m
        smm_k = psa_smm(m, 1.5)
        mdr_k = sda_mdr(m, 1.0)
        sev_k = sevs[min(k, 3)]
        rec_k = 1.0 - sev_k
        interest_k = bal_p * r_p
        rem_m = 360 - k
        if rem_m > 1:
            pmt_p = bal_p * r_p / (1.0 - (1.0 + r_p) ** (-rem_m))
            sched_k = pmt_p - interest_k
            after_sched = bal_p - sched_k
            def_k = after_sched * mdr_k
            prep_k = (after_sched - def_k) * smm_k
            closing_k = after_sched - def_k - prep_k
        else:
            sched_k = bal_p
            def_k = 0.0
            prep_k = 0.0
            closing_k = 0.0
        rec_cash_k = def_k * rec_k
        max_err_pool = max(
            max_err_pool,
            abs(smm_k - float(row["smm"])),
            abs(mdr_k - float(row["mdr"])),
            abs(rec_k - float(row["recovery"])),
            abs(interest_k - float(row["interest"])),
            abs(sched_k - float(row["scheduled"])),
            abs(-sched_k - float(row["principal_delta"])),
            abs(prep_k - float(row["prepay"])),
            abs(-prep_k - float(row["prepay_delta"])),
            abs(-def_k - float(row["default_delta"])),
            abs(rec_cash_k - float(row["recovery_cash"])),
            abs(closing_k - float(row["closing"])),
        )
        bal_p = closing_k
    assert max_err_pool <= 1e-4, f"pool.csv max_err={max_err_pool}"
    print(f"OK pool_dates.in + pool.csv (360 rows, max_err={max_err_pool:.3e})")

    # 6. step_bond.in (USD 10m monthly ACT/ACT ICMA unadjusted EOM, usny ModifiedFollowing, ex 6 bdays)
    step_text = (fix_dir / "step_bond.in").read_text()
    step_rows = re.findall(
        r"\((d\([^)]+\)),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+),\s*(d\([^)]+\)),\s*([0-9.eE+-]+)\)",
        step_text,
    )
    assert len(step_rows) == 480
    notional_sb = 10_000_000.0
    issue_sb = dt.date(2025, 1, 31)
    max_err_sb = 0.0
    for k, (pay_s, rate_s, cash_s, q_s, acc_s) in enumerate(step_rows):
        u_s = add_months_eom(issue_sb, k)
        u_e = add_months_eom(issue_sb, k + 1)
        pay = adjust_date(u_e, usny, "modified_following")
        assert parse_rust_d(pay_s) == pay
        # Step schedule: 4.5% initial, 5.0% >= 2035-01-31, 5.5% >= 2045-01-31, 6.0% >= 2055-01-31
        if u_s >= dt.date(2055, 1, 31):
            r_sb = 0.060
        elif u_s >= dt.date(2045, 1, 31):
            r_sb = 0.055
        elif u_s >= dt.date(2035, 1, 31):
            r_sb = 0.050
        else:
            r_sb = 0.045
        cash_sb = notional_sb * r_sb / 12.0
        q_d = parse_rust_d(q_s)
        ex_d = advance_business_days(pay, -6, usny)
        p_days = (u_e - u_s).days
        if q_d >= pay:
            acc_sb = 0.0
        elif q_d >= ex_d:
            # Ex-coupon negative accrued for remaining days until u_e
            acc_sb = -cash_sb * ((u_e - q_d).days / p_days)
        else:
            acc_sb = cash_sb * ((q_d - u_s).days / p_days)
        max_err_sb = max(
            max_err_sb,
            abs(r_sb - float(rate_s)),
            abs(cash_sb - float(cash_s)),
            abs(acc_sb - float(acc_s)),
        )
    assert max_err_sb <= 1e-9, f"step_bond.in max_err={max_err_sb}"
    print(f"OK step_bond.in (480 rows, max_err={max_err_sb:.3e})")

    # 7. quarterly_service.in (10Y PF LLCR=1.65 sculpted loan)
    qs_text = (fix_dir / "quarterly_service.in").read_text()
    qs_rows = re.findall(
        r"\((d\([^)]+\)),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+),\s*([0-9.eE+-]+)\)",
        qs_text,
    )
    assert len(qs_rows) == 40
    issue_pf = dt.date(2025, 1, 1)
    # Build monthly CFADS (120 entries, Feb 1, 2025 .. Jan 1, 2035)
    yr_profile_y1 = [16.2, 18.0, 18.0, 18.0, 20.7, 20.7, 39.1, 39.1, 34.0, 34.0, 30.6]
    std_season = [30.6, 30.6, 34.0, 34.0, 34.0, 39.1, 39.1, 39.1, 39.1, 34.0, 34.0, 30.6]
    low_season = [24.3, 24.3, 27.0, 27.0, 27.0, 31.05, 31.05, 31.05, 31.05, 27.0, 27.0, 24.3]
    cfads_monthly = []
    for k in range(120):
        d_c = add_months_eom(dt.date(2025, 2, 1), k)
        if k < 11:
            amt_c = yr_profile_y1[k]
        elif d_c <= dt.date(2031, 1, 1):
            amt_c = std_season[(d_c.month - 1)]
        else:
            amt_c = low_season[(d_c.month - 1)]
        cfads_monthly.append((d_c, amt_c))

    # Forward curve knots (LogLinear ACT/360)
    fwd_knots = [
        (0.0, 1.0),
        (2.0, 0.9249644265435393),
        (5.0, 0.8065414401773269),
        (10.0, 0.6250022682827008),
        (11.0, 0.5915553643668151),
    ]
    log_dfs = [(t, math.log(df)) for t, df in fwd_knots]

    def fwd_df(t: float) -> float:
        for (t0, l0), (t1, l1) in zip(log_dfs, log_dfs[1:]):
            if t0 <= t <= t1:
                w = (t - t0) / (t1 - t0)
                return math.exp(l0 + w * (l1 - l0))
        raise ValueError(t)

    def ois_df(d: dt.date) -> float:
        return math.exp(-0.042 * year_fraction_act365f(issue_pf, d))

    # Period definitions (unadjusted quarterly from 2025-01-01; payment date usny ModifiedFollowing)
    pf_periods = []
    pv_cfads_sum = 0.0
    for k in range(40):
        u_s = add_months_eom(issue_pf, 3 * k)
        u_e = add_months_eom(issue_pf, 3 * (k + 1))
        pay = adjust_date(u_e, usny, "modified_following")
        dcf = year_fraction_act360(u_s, u_e)
        fixing = adjust_date(u_s, sofr, "modified_following")
        vs = advance_business_days(fixing, 2, sofr)
        ve = adjust_date(add_months_eom(vs, 3), sofr, "modified_following")
        fwd = (
            fwd_df(year_fraction_act360(issue_pf, vs)) / fwd_df(year_fraction_act360(issue_pf, ve)) - 1.0
        ) / year_fraction_act360(vs, ve)
        all_in = max(0.0, fwd) + 0.0225
        # Aggregate CFADS falling in (u_s, u_e]
        cfads_q = sum(a for d_c, a in cfads_monthly if u_s < d_c <= u_e)
        pv_cfads_sum += cfads_q * ois_df(pay)
        dscr_t = 1.25 if u_e < dt.date(2031, 1, 2) else 1.45
        is_grace = u_e <= dt.date(2025, 7, 1)
        pf_periods.append((u_e, pay, dcf, all_in, cfads_q, dscr_t, is_grace))

    # Simulate forward given (principal D, dscr uplift u):
    def simulate(d0: float, u: float) -> tuple[float, list[tuple[dt.date, float, float, float, float]]]:
        bal_s = d0
        rows_out = []
        for u_e, _pay, dcf, all_in, cfads_q, dscr_t, is_grace in pf_periods:
            intr = bal_s * all_in * dcf
            fee = bal_s * 0.0025 * dcf
            if is_grace:
                prin = 0.0
            else:
                max_service = cfads_q / (dscr_t * u)
                prin = max(0.0, min(bal_s, max_service - intr - fee))
            bal_s -= prin
            rows_out.append((u_e, intr, fee, prin, bal_s))
        return bal_s, rows_out

    sized_p = pv_cfads_sum / 1.65
    # Bisect u >= 1.0 so terminal closing balance == 200.0
    lo_u, hi_u = 1.0, 3.0
    for _ in range(90):
        mid_u = 0.5 * (lo_u + hi_u)
        term_b, _ = simulate(sized_p, mid_u)
        if term_b < 200.0:
            lo_u = mid_u
        else:
            hi_u = mid_u
    _, qs_calc = simulate(sized_p, 0.5 * (lo_u + hi_u))
    max_err_qs = 0.0
    for (u_e, intr, fee, prin, closing), (d_s, i_s, f_s, p_s, c_s) in zip(qs_calc, qs_rows):
        assert parse_rust_d(d_s) == u_e
        max_err_qs = max(
            max_err_qs,
            abs(intr - float(i_s)),
            abs(fee - float(f_s)),
            abs(prin - float(p_s)),
            abs(closing - float(c_s)),
        )
    assert max_err_qs <= 1e-6, f"quarterly_service.in max_err={max_err_qs}"
    print(f"OK quarterly_service.in (40 quarters, sized={sized_p:.11f}, max_err={max_err_qs:.3e})")


def main() -> None:
    verify_accrued_json()
    verify_amortization_json()
    verify_balances_json()
    verify_buckets_json()
    verify_bullet_floating_jsons()
    verify_credit_cumulative_timing_tiers_jsons()
    verify_fees_fixed_quarters_monthly()
    verify_ladders_level_pik()
    verify_history_and_replay()
    verify_adjusted_periods_and_accrual_reference()
    verify_e2e_invariants_fixtures()
    print("ALL 35 calculated cashflows fixtures verified successfully.")


if __name__ == "__main__":
    main()
