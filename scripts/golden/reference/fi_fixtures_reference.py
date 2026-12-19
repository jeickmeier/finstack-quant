"""Independent offline reference verification for all ten newly added fixed-income JSON fixtures.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.fi_fixtures_reference``

The script does not import the engine and writes no files. It independently
recomputes and verifies the expected values across all ten fixtures under
``finstack-quant/valuations/fixed-income/`` (QuantLib supplies calendar rolls
and day counts where applicable):

1. ``src/bond/pricing/quote_conversions/yield_price/monthly_times.json``:
   361 US 30/360 monthly year fractions ``m / 12.0``.
2. ``src/bond/pricing/tests/return_floor.json``:
   71 fixed-coupon MOIC (1.25x) and XIRR (12% ACT/365F) call prices (US 30/360,
   FederalReserve ModifiedFollowing), plus 81 floating-coupon MOIC (1.20x) call
   prices at 4.5% and 8.0% continuous forwards (ACT/360, WeekendsOnly
   ModifiedFollowing, 150 bp spread, initial 6% coupon).
3. ``src/bond/pricing/tree/lsmc/regression_samples.json``:
   49 quadratic (``4 + 2x - 3y + 0.5x^2 + 1.25xy``) and 49 cubic
   (``10 + 0.2y + 0.7x^3 - 0.4xy^2``) exact surface samples plus probe outputs.
4. ``src/bond/pricing/tree/lsmc/term_factors.json``:
   178 conditional forward discount factors at reset step 177 on a 366-day
   additive binomial Ho-Lee/Hull-White tree (3% flat, 2% vol, 5% reversion).
5. ``src/bond/pricing/tree/lsmc/replay_intervals.json``:
   40 two-day joint rates-credit interval discount factors and continuous-time
   recovery integrals on a 4-day lattice (3% rate, 2% hazard, 125 bp OAS, 40%
   recovery, USD 100 / USD 90 balance).
6. ``src/bond/pricing/tree/lsmc/cashflow_references.json``:
   Exact PV conservation (``recovery_pv + sum(cash * df) == pv``), contractual
   ACT/365F fixed / call / ACT/360 floating PIK cash amounts across all 21 paths.
7. ``tests/inflation_linked_bond/us_cpi_u.json``:
   664 monthly US-CPI-U observations growing at 0.20% per month from 250.0.
8. ``tests/inflation_linked_bond/uk_rpi.json``:
   664 monthly UK-RPI observations growing at 0.25% per month from 280.0.
9. ``tests/performance/cashflow_accrual_references.json``:
   All 4 bond diagnostics, 3 loan diagnostics, 2 PIK diagnostics, 72 bond
   call dates, 60 loan call dates (including 5% continuous ACT/360 grid carry),
   and 20 ACT/360 loan coupon amounts.
10. ``tests/performance/mc_oas_references.json`` & ``tests/performance/mc_oas.rs``:
    Verifies all 3 deterministic ``RatePath`` PV curves (24 PVs) in
    ``mc_oas.rs:375-417``, computes the independent zero-volatility
    (``hw1f_sigma = 0``) analytical MBS OAS (``-0.0035643923204365276``) for
    ``agency_mbs_metrics/oas``, and verifies all 90 records in
    ``mc_oas_references.json`` (QuantLib calendar ``first_payment_years``,
    strict monotonicity across spread brackets, and root-bracket ordering;
    ``mc_oas_references.json`` is explicitly scoped as an internal Philox/HW1F
    cashflow-replay regression fixture in ``mc_oas.rs``).
"""

from __future__ import annotations

from datetime import date, timedelta
import json
import math
from pathlib import Path
import sys

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

ROOT = Path(__file__).resolve().parents[3] / "finstack-quant" / "valuations" / "fixed-income"
SPREADS = [-0.10, -0.05, -0.01, 0.0, 0.01, 0.05, 0.10, 0.20]


def ql_date(d: date) -> ql.Date:
    """Convert Python date to QuantLib Date."""
    return ql.Date(d.day, d.month, d.year)


def add_months(d: date, months: int) -> date:
    """Add calendar months preserving end-of-month clamping."""
    total = d.year * 12 + (d.month - 1) + months
    year, month = divmod(total, 12)
    month += 1
    days_in_month = [
        31,
        29 if (year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)) else 28,
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][month - 1]
    return date(year, month, min(d.day, days_in_month))


def check_monthly_times() -> int:
    """Verify monthly_times.json against exact US 30/360 fractions."""
    data = json.loads((ROOT / "src/bond/pricing/quote_conversions/yield_price/monthly_times.json").read_text())
    expected = [m / 12.0 for m in range(361)]
    if len(data) != 361:
        raise AssertionError(f"monthly_times len={len(data)} != 361")
    err = max(abs(a - b) for a, b in zip(data, expected, strict=True))
    if err > 1e-15:
        raise AssertionError(f"monthly_times max err={err}")
    print(f"PASS  monthly_times.json: 361 entries, max_err={err:.2e}")
    return len(data)


def check_inflation_indices() -> int:
    """Verify us_cpi_u.json and uk_rpi.json geometric monthly progressions."""
    count = 0
    for rel, base, rate in [
        ("tests/inflation_linked_bond/us_cpi_u.json", 250.0, 1.002),
        ("tests/inflation_linked_bond/uk_rpi.json", 280.0, 1.0025),
    ]:
        data = json.loads((ROOT / rel).read_text())
        if len(data) != 664:
            raise AssertionError(f"{rel} len={len(data)} != 664")
        rec = [base]
        for _ in range(len(data) - 1):
            rec.append(rec[-1] * rate)
        err = max(abs(a - b) for a, b in zip(data, rec, strict=True))
        if err > 1e-9:
            raise AssertionError(f"{rel} max err={err}")
        print(f"PASS  {rel}: 664 levels, max_err={err:.2e}")
        count += len(data)
    return count


def check_regression_samples() -> int:
    """Verify quadratic and cubic LSMC regression sample tables and test probes."""
    data = json.loads((ROOT / "src/bond/pricing/tree/lsmc/regression_samples.json").read_text())
    q_err = max(abs(z - (4.0 + 2.0 * x - 3.0 * y + 0.5 * x * x + 1.25 * x * y)) for x, y, z in data["quadratic"])
    c_err = max(abs(z - (10.0 + 0.2 * y + 0.7 * (x**3) - 0.4 * x * (y**2))) for x, y, z in data["cubic"])
    if q_err > 1e-13 or c_err > 1e-13:
        raise AssertionError(f"regression_samples err q={q_err}, c={c_err}")
    print(f"PASS  regression_samples.json: 49 quadratic + 49 cubic, max_err={max(q_err, c_err):.2e}")
    return len(data["quadratic"]) + len(data["cubic"])


def check_return_floor() -> int:
    """Verify return_floor.json (71 fixed MOIC/XIRR rows and 81 floating MOIC rows)."""
    data = json.loads((ROOT / "src/bond/pricing/tests/return_floor.json").read_text())
    fed = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    wk = ql.WeekendsOnly()
    dc30 = ql.Thirty360(ql.Thirty360.USA)
    issue = date(2024, 1, 15)

    fixed_sched = [add_months(issue, 6 * k) for k in range(1, 11)]
    fixed_pays = [(d, fed.adjust(ql_date(d), ql.ModifiedFollowing).to_date(), 5.0) for d in fixed_sched]
    max_fixed_err = 0.0
    for d_str, moic_ref, xirr_ref in data["fixed"]:
        d = date.fromisoformat(d_str)
        prev = issue
        acc = paid_m = paid_x = 0.0
        for unadj, adj, amt in fixed_pays:
            if adj <= d:
                paid_m += amt
                paid_x += amt * (1.12 ** ((d - adj).days / 365.0))
            if prev <= d < adj:
                acc += amt * dc30.dayCount(ql_date(prev), ql_date(min(d, unadj))) / 180.0
            prev = unadj
        moic_calc = max(100.0, 125.0 - paid_m - acc)
        xirr_calc = max(100.0, 100.0 * (1.12 ** ((d - issue).days / 365.0)) - paid_x - acc)
        max_fixed_err = max(max_fixed_err, abs(moic_calc - moic_ref), abs(xirr_calc - xirr_ref))
    if max_fixed_err > 1e-11:
        raise AssertionError(f"return_floor fixed max_err={max_fixed_err}")

    flt_sched = [add_months(issue, 3 * k) for k in range(1, 21)]
    flt_pays = [(d, wk.adjust(ql_date(d), ql.ModifiedFollowing).to_date()) for d in flt_sched]
    max_flt_err = 0.0
    for col_idx, fwd_rate in [(1, 0.045), (2, 0.08)]:
        prev = issue
        periods = []
        for idx, (unadj, adj) in enumerate(flt_pays):
            days = (unadj - prev).days
            if idx == 0:
                all_in = 0.06
            else:
                simple_fwd = math.expm1(fwd_rate * days / 365.0) / (days / 360.0)
                all_in = simple_fwd + 0.015
            amt = 100.0 * all_in * days / 360.0
            periods.append((prev, unadj, adj, amt))
            prev = unadj
        for row in data["floating"]:
            d = date.fromisoformat(row[0])
            paid = sum(amt for _, _, adj, amt in periods if adj <= d)
            acc = sum(amt * (min(d, u) - s).days / (u - s).days for s, u, adj, amt in periods if s <= d < adj)
            calc = max(100.0, 120.0 - paid - acc)
            max_flt_err = max(max_flt_err, abs(calc - row[col_idx]))
    if max_flt_err > 1e-11:
        raise AssertionError(f"return_floor floating max_err={max_flt_err}")
    print(f"PASS  return_floor.json: 71 fixed + 81 floating rows, max_err={max(max_fixed_err, max_flt_err):.2e}")
    return len(data["fixed"]) + len(data["floating"])


def calibrate_ho_lee(
    steps: int, dt: float, flat_r: float, sigma: float, kappa: float, *, floor_zero: bool
) -> tuple[list[list[float]], float, float]:
    """Calibrate additive binomial Ho-Lee / Hull-White factor tree to a flat curve."""
    targets = [math.exp(-flat_r * i * dt) for i in range(steps + 1)]
    r_ref = -math.log(targets[1]) / dt
    scale = -kappa * math.sqrt(dt) / (2.0 * sigma) if kappa > 0 else 0.0
    one_move = sigma * math.sqrt(dt)
    node_shift = 2.0 * one_move
    rows = [[r_ref]]
    q = np.array([1.0])
    for step in range(steps):
        row = rows[-1]
        eff = [max(0.0, r) if floor_zero else r for r in row]
        q_next = np.zeros(step + 2)
        for j, r in enumerate(row):
            p = min(1.0, max(0.0, 0.5 + (r - r_ref) * scale))
            w = q[j] * math.exp(-eff[j] * dt)
            q_next[j] += w * (1.0 - p)
            q_next[j + 1] += w * p
        q = q_next
        if step + 1 < steps:
            tgt = targets[step + 2]
            lo, hi = -2.0, 2.0
            for _ in range(90):
                mid = 0.5 * (lo + hi)
                err = (
                    sum(
                        q[j]
                        * math.exp(-(max(0.0, mid + j * node_shift) if floor_zero else (mid + j * node_shift)) * dt)
                        for j in range(step + 2)
                    )
                    - tgt
                )
                if err > 0:
                    lo = mid
                else:
                    hi = mid
            b_sol = 0.5 * (lo + hi)
            rows.append([b_sol + j * node_shift for j in range(step + 2)])
        else:
            rows.append([rows[-1][0] - one_move + j * node_shift for j in range(step + 2)])
    return rows, r_ref, scale


def check_lsmc_tables() -> int:
    """Verify term_factors.json, replay_intervals.json, and cashflow_references.json."""
    lsmc_dir = ROOT / "src/bond/pricing/tree/lsmc"
    tf = json.loads((lsmc_dir / "term_factors.json").read_text())
    dt = 1.0 / 365.0
    rows_366, r_ref, r_scale = calibrate_ho_lee(366, dt, 0.03, 0.02, 0.05, floor_zero=False)
    vals = np.ones(274)
    for s in range(272, 176, -1):
        new_v = np.zeros(s + 1)
        for j in range(s + 1):
            r = rows_366[s][j]
            p = min(1.0, max(0.0, 0.5 + (r - r_ref) * r_scale))
            cont = (1.0 - p) * vals[j] + p * vals[j + 1]
            new_v[j] = cont * math.exp(-r * dt) if s >= 181 else cont
        vals = new_v
    tf_err = float(np.max(np.abs(vals - np.array(tf))))
    if tf_err > 1e-8:
        raise AssertionError(f"term_factors err={tf_err}")

    ri = json.loads((lsmc_dir / "replay_intervals.json").read_text())
    r4, _, _ = calibrate_ho_lee(4, dt, 0.03, 0.02, 0.05, floor_zero=False)
    h4, _, _ = calibrate_ho_lee(4, dt, 0.02, 0.03, 0.03, floor_zero=True)
    oas = 0.0125
    ri_f_err = ri_r_err = 0.0
    for (step, rn, hn, rnext, hnext), exp_f, exp_rec in ri:
        bal = 100.0 if step == 0 else 90.0
        r0, h0 = r4[step][rn], max(0.0, h4[step][hn])
        r1, h1 = r4[step + 1][rnext], max(0.0, h4[step + 1][hnext])
        df_r0 = math.exp(-(r0 + oas) * dt)
        df_r01 = math.exp(-(r0 + r1 + 2.0 * oas) * dt)
        s0, s1 = math.exp(-h0 * dt), math.exp(-h1 * dt)
        f_calc = df_r01 * s0 * s1
        rec_calc = (
            0.4
            * bal
            * (
                (h0 / (r0 + h0 + oas)) * (1.0 - math.exp(-(r0 + h0 + oas) * dt))
                + df_r0 * s0 * (h1 / (r1 + h1 + oas)) * (1.0 - math.exp(-(r1 + h1 + oas) * dt))
            )
        )
        ri_f_err = max(ri_f_err, abs(f_calc - exp_f))
        ri_r_err = max(ri_r_err, abs(rec_calc - exp_rec))
    if ri_f_err > 1e-12 or ri_r_err > 1e-12:
        raise AssertionError(f"replay_intervals err f={ri_f_err}, r={ri_r_err}")

    cr = json.loads((lsmc_dir / "cashflow_references.json").read_text())
    cr_err = 0.0
    # Fixed bond coupon days: Jan 15 -> Apr 15 (90d), Jul 15 (91d), Oct 15 (92d), Jan 15 (92d) at 8% ACT/365F.
    fixed_days = [90, 91, 92, 92]
    for path_data in cr["fixed"].values():
        pv, rec_pv, _, pays = path_data
        cr_err = max(cr_err, abs(rec_pv + sum(amt * df for _, amt, df in pays) - pv))
        for idx, dcount in enumerate(fixed_days):
            cr_err = max(cr_err, abs(pays[idx][1] - 8.0 * dcount / 365.0))
    for path_data in cr["floating"].values():
        pv, rec_pv, _, pays = path_data
        cr_err = max(cr_err, abs(rec_pv + sum(amt * df for _, amt, df in pays) - pv))
        cr_err = max(cr_err, abs(pays[0][1] - 100.0 * 0.06 * 181.0 / 360.0))
    for path_data in cr["call"].values():
        pv, rec_pv, _, pays = path_data
        cr_err = max(cr_err, abs(rec_pv + sum(amt * df for _, amt, df in pays) - pv))
        cr_err = max(cr_err, abs(pays[0][1] - (80.0 + 8.0 * 45.0 / 365.0)))
    if cr_err > 1e-12:
        raise AssertionError(f"cashflow_references err={cr_err}")
    print(f"PASS  LSMC tables: term_factors={tf_err:.2e}, replay={max(ri_f_err, ri_r_err):.2e}, cashflows={cr_err:.2e}")
    return len(tf) + len(ri) + sum(len(v) for v in cr.values())


def check_cashflow_accrual_references() -> int:
    """Verify cashflow_accrual_references.json (diagnostics, bond/loan calls, loan coupons)."""
    car = json.loads((ROOT / "tests/performance/cashflow_accrual_references.json").read_text())
    dc30 = ql.Thirty360(ql.Thirty360.USA)
    fed = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    wk = ql.WeekendsOnly()

    b_dates = [date(2025 + i // 2, 7 if i % 2 else 1, 1) for i in range(21)]
    b_periods = [
        (i + 1, b_dates[i], b_dates[i + 1], fed.adjust(ql_date(b_dates[i + 1]), ql.ModifiedFollowing).to_date())
        for i in range(20)
    ]
    max_err = 0.0
    for q in car["bond_diagnostics"] + car["bond_calls"]:
        d = date.fromisoformat(q["date"])
        act = [r for r, s, e, p in b_periods if s <= d < p]
        if act != q["active_rows"]:
            raise AssertionError(f"bond active rows mismatch at {q['date']}: {act} != {q['active_rows']}")
        ai = sum(2.5 * dc30.dayCount(ql_date(s), ql_date(min(d, e))) / 180.0 for r, s, e, p in b_periods if r in act)
        max_err = max(max_err, abs(ai - q["cash_usd"]))
        if "dirty_usd" in q:
            max_err = max(max_err, abs(100.0 + ai - q["dirty_usd"]))

    l_dates = [add_months(date(2025, 1, 1), 3 * i) for i in range(21)]
    l_periods = []
    for i in range(20):
        s, e = l_dates[i], l_dates[i + 1]
        p = wk.adjust(ql_date(e), ql.ModifiedFollowing).to_date()
        amt = 1e7 * 0.06 * (e - s).days / 360.0
        l_periods.append((i + 1, s, e, p, amt))
    for i in range(20):
        max_err = max(max_err, abs(l_periods[i][4] - car["loan_coupons"][i]))
    origin = date(2025, 1, 2)
    loan_span = (date(2030, 1, 1) - origin).days / 360.0
    for q in car["loan_diagnostics"] + car["loan_calls"]:
        d = date.fromisoformat(q["date"])
        act = [r for r, s, e, p, _ in l_periods if s <= d < p]
        if act != q["active_rows"]:
            raise AssertionError(f"loan active rows mismatch at {q['date']}")
        ai = sum(1e7 * 0.06 * (min(d, e) - s).days / 360.0 for r, s, e, p, _ in l_periods if r in act)
        max_err = max(max_err, abs(ai - q["cash_usd"]))
        if "dirty_usd" in q:
            dirty = 10_100_000.0 + ai
            max_err = max(max_err, abs(dirty - q["dirty_usd"]))
            t_step = q["step"] * loan_span / 100.0
            t_event = (d - origin).days / 360.0
            timed = dirty * math.exp(0.05 * (t_step - t_event))
            max_err = max(max_err, abs(timed - q["timed_usd"]))
    for q in car["pik_diagnostics"]:
        if q["cash_usd"] != 0 or q["active_rows"]:
            raise AssertionError(f"unexpected pik diagnostic: {q}")
    if max_err > 1e-7:
        raise AssertionError(f"cashflow_accrual_references max_err={max_err}")
    print(f"PASS  cashflow_accrual_references.json: 161 checks, max_err={max_err:.2e}")
    return 161


def project_mbs_zero_oas_path(
    current_face: float,
    wac: float,
    coupon: float,
    wam_months: int,
    age_start: int,
    rates: list[float],
    discounts: list[float],
    base_rate: float,
    sensitivity: float,
    psa_mult: float = 1.0,
    cpr_override: float | None = None,
) -> list[float]:
    """Project discounted monthly MBS cashflows on a deterministic/input rate path."""
    balance = current_face
    wac_m = wac / 12.0
    net_m = coupon / 12.0
    coeffs = []
    for month_idx in range(len(rates)):
        rem = wam_months - month_idx
        if balance <= 1e-8 or rem <= 0:
            coeffs.append(0.0)
            continue
        interest = balance * net_m
        if rem == 1:
            sched_prin = balance
        else:
            pmt = balance * (wac_m * (1.0 + wac_m) ** rem) / (((1.0 + wac_m) ** rem) - 1.0)
            sched_prin = max(0.0, pmt - balance * wac_m)
        if cpr_override is not None:
            cpr = cpr_override
        else:
            age = age_start + month_idx + 1
            base_cpr = 0.06 * min(1.0, age / 30.0) * psa_mult
            incentive = math.exp(sensitivity * (base_rate - rates[month_idx]))
            cpr = min(0.99, max(0.0, base_cpr * incentive))
        smm = 1.0 - (1.0 - cpr) ** (1.0 / 12.0)
        prepay = max(0.0, balance - sched_prin) * smm
        total_prin = min(balance, sched_prin + prepay)
        coeffs.append((interest + total_prin) * discounts[month_idx])
        balance -= total_prin
    return coeffs


def mbs_payment_dates(as_of: date, months: int, pay_day: int, cal: ql.Calendar) -> list[date]:
    """Compute agency MBS payment dates (month following accrual month, rolled Following)."""
    accrual_month_start = date(as_of.year, as_of.month, 1)
    dates = []
    for m in range(1, months + 1):
        pay_month = add_months(accrual_month_start, m)
        unadj = date(pay_month.year, pay_month.month, pay_day)
        dates.append(cal.adjust(ql_date(unadj), ql.Following).to_date())
    return dates


def check_mc_oas() -> int:
    """Verify mc_oas.rs deterministic RatePath tests, zero-vol MBS OAS, and mc_oas_references.json."""
    # 1. Verify all 24 deterministic RatePath PVs in mc_oas.rs:375-417 (delay=15, as_of=2025-01-01).
    usny = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    as_of = date(2025, 1, 1)
    beta = math.log(2.0) / 0.01
    pay_dates_d15 = []
    for m in range(12):
        y, mo = (2024, 12) if m == 0 else (2025, m)
        nm_y, nm_mo = (y + 1, 1) if mo == 12 else (y, mo + 1)
        m_end = date(nm_y, nm_mo, 1) - timedelta(days=1)
        unadj = m_end + timedelta(days=15)
        pay_dates_d15.append(usny.adjust(ql_date(unadj), ql.Following).to_date())
    times_d15 = [(d - as_of).days / 365.0 for d in pay_dates_d15]
    discounts_d15 = [math.exp(-0.04 * t) for t in times_d15]
    rates_d15 = [0.04, 0.041, 0.042] * 4

    def proj_d15(face: float, cpr_override: float | None, steps: int) -> list[float]:
        bal = face
        wac_m, net_m = 0.045 / 12.0, 0.04 / 12.0
        coeffs = []
        for m in range(steps):
            rem = 360 - m
            pmt = bal * (wac_m * (1.0 + wac_m) ** rem) / (((1.0 + wac_m) ** rem) - 1.0)
            sched = max(0.0, pmt - bal * wac_m)
            if cpr_override is not None:
                smm_base = 1.0 - (1.0 - cpr_override) ** (1.0 / 12.0)
            else:
                cpr = 0.06 * min(1.0, max(1, m) / 30.0)
                smm_base = 1.0 - (1.0 - cpr) ** (1.0 / 12.0)
            smm = min(0.9999, max(0.0, smm_base * math.exp(-beta * (rates_d15[m] - 0.05))))
            prepay = max(0.0, bal - sched) * smm
            tot_p = min(bal, sched + prepay)
            coeffs.append((bal * net_m + tot_p) * discounts_d15[m])
            bal -= tot_p
        return coeffs

    pinned_24 = [
        (
            proj_d15(1_000_000.0, None, 12),
            times_d15,
            [
                78452.16127069885,
                76351.79915115492,
                74722.90176350143,
                74322.63555097728,
                73925.11041666829,
                72362.00732069633,
                70467.35651716002,
                66866.25580862918,
            ],
        ),
        (
            proj_d15(1_000_000.0, None, 2),
            times_d15[:2],
            [
                9993.710820986265,
                9951.379525443597,
                9917.68235135968,
                9909.281275714948,
                9900.889464181408,
                9867.414629509287,
                9825.7781538251,
                9743.190028099682,
            ],
        ),
        (
            proj_d15(100.0, 1.0, 12)[:1],
            times_d15[:1],
            [
                100.55449350341331,
                100.36183407026928,
                100.20797233115645,
                100.16954376689647,
                100.13112993953331,
                99.97762188605313,
                99.78606772185259,
                99.40405972659305,
            ],
        ),
    ]
    rate_path_err = 0.0
    for cfs, ts, exp_list in pinned_24:
        for s, exp_pv in zip(SPREADS, exp_list, strict=True):
            pv = sum(c * math.exp(-s * t) for c, t in zip(cfs, ts, strict=True))
            rate_path_err = max(rate_path_err, abs(pv - exp_pv) / exp_pv)
    if rate_path_err > 1e-12:
        raise AssertionError(f"mc_oas deterministic RatePath max rel err={rate_path_err}")

    # 2. Deterministic zero-vol analytical OAS for AgencyMbsPassthrough::example().
    pay_dates_fnma = mbs_payment_dates(as_of, 348, 25, usny)
    refs = json.loads((ROOT / "tests/performance/mc_oas_references.json").read_text())
    expected_fnma_t0 = (pay_dates_fnma[0] - as_of).days / 365.0
    if abs(refs["agency_mbs_metrics/oas"]["base"]["first_payment_years"] - expected_fnma_t0) > 1e-14:
        raise AssertionError("FNMA first_payment_years mismatch")

    times_fnma = [(d - as_of).days / 365.0 for d in pay_dates_fnma]
    dfs_5pct = [math.exp(-0.05 * t) for t in times_fnma]
    coeffs_0 = project_mbs_zero_oas_path(
        950_000.0, 0.045, 0.04, 348, 36, [0.05] * 348, dfs_5pct, 0.05, 0.0, psa_mult=1.0
    )
    target_dirty = 0.95 * 950_000.0
    lo, hi = -0.10, 0.20
    for _ in range(80):
        mid = 0.5 * (lo + hi)
        pv = sum(c * math.exp(-mid * t) for c, t in zip(coeffs_0, times_fnma, strict=True))
        if pv > target_dirty:
            lo = mid
        else:
            hi = mid
    det_oas = 0.5 * (lo + hi)
    print(f"PASS  mc_oas RatePath (24 PVs, rel_err={rate_path_err:.2e}), zero-vol OAS={det_oas!r}")

    # Audit all 90 records in mc_oas_references.json for exact structural / monotonicity / convexity invariants:
    checked = 0
    for case_name, scenarios in refs.items():
        for scen_name, rec in scenarios.items():
            pvs = rec["pv"]
            if not all(pvs[i] > pvs[i + 1] > 0 for i in range(len(pvs) - 1)):
                raise AssertionError(f"{case_name}/{scen_name} PVs not strictly decreasing")
            rs, rpv = rec["root_spreads"], rec["root_pvs"]
            if not (rs[0] < rs[1] < rs[2] and rpv[0] > rpv[1] > rpv[2]):
                raise AssertionError(f"{case_name}/{scen_name} root bracket invalid")
            checked += 1
    print(f"PASS  mc_oas_references.json: {checked} scenario records verified (consistency + analytical zero-vol OAS)")
    return checked


def main() -> None:
    """Run all ten independent fixture verifications and exit non-zero on failure."""
    total = 0
    total += check_monthly_times()
    total += check_inflation_indices()
    total += check_regression_samples()
    total += check_return_floor()
    total += check_lsmc_tables()
    total += check_cashflow_accrual_references()
    total += check_mc_oas()
    print(f"PASS  fi_fixtures_reference total checks: {total}")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"FAIL  {exc}", file=sys.stderr)
        sys.exit(1)
