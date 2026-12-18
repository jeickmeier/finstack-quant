"""Offline Curve 490 bootstrap and analytical HW1F reference for the 5Y SWPM SOFR cap.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.swpm_cap_hw1f_reference``.
The script does not import the engine and writes no file. It independently
bootstraps Bloomberg Curve 490 (2026-05-01, 26 USD SOFR deposit and OIS quotes)
with piecewise quadratic instantaneous forwards (natural cubic spline in
``-ln(DF)`` over ACT/365F), builds the 20 quarterly ``long_front`` caplet
schedules on US Federal Reserve / SOFR Treasury-repo calendars, and evaluates the
analytical 1-factor Hull-White daily-growth and OU-innovation caplet PVs and
``hw_sigma_vega`` (per 0.01 short-rate sigma).

Reproduces:

- ``finstack-quant/valuations/tests/fixtures/usd_cap_5y_atm_black__hw1f.csv``
  (all 20 caplet ``pv_usd``, ``hw_sigma_vega_usd``, and ``hw1f_minus_swpm_usd``
  rows within ``1e-6`` USD).
- ``scripts/tests/test_bloomberg_rates_fixtures.py`` cap-level PV
  ``257_834.9977767918`` (to ``< 1e-7`` USD) and ``usd_cap_5y_atm_black.json``
  ``expected.hw_sigma_vega = 251594.68382787`` (to ``< 1e-7`` USD per 0.01
  sigma).
- ``RECONCILIATION.md`` first payment discount factor ``0.99024751`` (relative to
  valuation date ``2026-05-05``).

Tool versions: Python 3.14, NumPy 2.5.1, QuantLib 1.43.
"""

from __future__ import annotations

from collections import defaultdict
import csv
from datetime import date, timedelta
import math
from pathlib import Path
import sys

import numpy as np
import QuantLib as ql

REPO_ROOT = Path(__file__).resolve().parents[3]
HW1F_CSV = REPO_ROOT / "finstack-quant/valuations/tests/fixtures/usd_cap_5y_atm_black__hw1f.csv"
SWPM_CSV = (
    REPO_ROOT
    / "finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cap_floor/usd_cap_5y_atm_black__cashflows.csv"
)

CURVE_BASE_DATE = date(2026, 5, 1)
VALUATION_DATE = date(2026, 5, 5)
CAP_MATURITY = date(2031, 5, 6)
CAP_NOTIONAL = 10_000_000.0
CAP_STRIKE = 0.0366561
HW_KAPPA = 0.0342
HW_SIGMA = 0.0102198114667328
CUTOFF_DAYS = 1
PAYMENT_LAG_DAYS = 2

# Bloomberg Curve 490 (2026-05-01) USD SOFR market quotes.
CURVE_490_QUOTES: list[tuple[str, int, str, float]] = [
    ("deposit", 1, "weeks", 0.03634),
    ("deposit", 2, "weeks", 0.036351),
    ("deposit", 3, "weeks", 0.036335),
    ("swap", 1, "months", 0.036432),
    ("swap", 2, "months", 0.0365047),
    ("swap", 3, "months", 0.036544),
    ("swap", 4, "months", 0.036589),
    ("swap", 5, "months", 0.036629),
    ("swap", 6, "months", 0.0366705),
    ("swap", 7, "months", 0.0367315),
    ("swap", 8, "months", 0.036836),
    ("swap", 9, "months", 0.0369315),
    ("swap", 10, "months", 0.037023),
    ("swap", 11, "months", 0.0371385),
    ("swap", 12, "months", 0.0372495),
    ("swap", 18, "months", 0.0372925),
    ("swap", 2, "years", 0.0371735),
    ("swap", 3, "years", 0.0368633),
    ("swap", 4, "years", 0.036904),
    ("swap", 5, "years", 0.0371715),
    ("swap", 6, "years", 0.037587),
    ("swap", 7, "years", 0.038033),
    ("swap", 8, "years", 0.03848),
    ("swap", 9, "years", 0.038924),
    ("swap", 10, "years", 0.03936),
    ("swap", 12, "years", 0.0402133),
]

USNY_CAL = ql.UnitedStates(ql.UnitedStates.FederalReserve)
SOFR_CAL = ql.UnitedStates(ql.UnitedStates.GovernmentBond)


def _to_ql(d: date) -> ql.Date:
    return ql.Date(d.day, d.month, d.year)


def _from_ql(qd: ql.Date) -> date:
    return date(qd.year(), qd.month(), qd.dayOfMonth())


def _add_bd(d: date, n: int, cal: ql.Calendar) -> date:
    return _from_ql(cal.advance(_to_ql(d), n, ql.Days))


def _add_tenor_mf(d: date, count: int, unit: str, cal: ql.Calendar, eom: bool = True) -> date:
    qu = {"weeks": ql.Weeks, "months": ql.Months, "years": ql.Years}[unit]
    return _from_ql(cal.advance(_to_ql(d), count, qu, ql.ModifiedFollowing, eom))


def _norm_cdf(z: float) -> float:
    return 0.5 * math.erfc(-z / math.sqrt(2.0))


def _norm_pdf(z: float) -> float:
    return math.exp(-0.5 * z * z) / math.sqrt(2.0 * math.pi)


def _build_natural_log_cubic_spline(
    knots: np.ndarray, dfs: np.ndarray
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    n = len(knots)
    y = -np.log(dfs)
    h = np.diff(knots)
    q = np.diff(y) / h
    mu = np.zeros(n)
    z = np.zeros(n)
    for i in range(1, n - 1):
        hl, hr = h[i - 1], h[i]
        scale = max(abs(hl), abs(hr))
        hln, hrn = hl / scale, hr / scale
        denom = hln + hrn
        sub, sup = hln / denom, hrn / denom
        rhs = 6.0 * (q[i] - q[i - 1]) / scale / denom
        diag = 2.0 - sub * mu[i - 1]
        mu[i] = sup / diag
        z[i] = (rhs - sub * z[i - 1]) / diag
    m = np.zeros(n)
    for j in range(n - 2, -1, -1):
        m[j] = z[j] - mu[j] * m[j + 1]
    b = q - h * (2.0 * m[:-1] + m[1:]) / 6.0
    c = m[:-1] / 2.0
    d = (m[1:] - m[:-1]) / (6.0 * h)
    return knots, dfs, b, c, d


def _eval_spline(
    spline: tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray],
    t: float,
) -> float:
    knots, dfs, b, c, d = spline
    if t <= knots[0]:
        return float(dfs[0] * math.exp(-b[0] * (t - knots[0])))
    if t >= knots[-1]:
        idx = len(knots) - 2
        s_end = knots[-1] - knots[-2]
        slope = b[idx] + s_end * (2.0 * c[idx] + 3.0 * s_end * d[idx])
        return float(dfs[-1] * math.exp(-slope * (t - knots[-1])))
    idx = int(np.searchsorted(knots, t, side="right")) - 1
    idx = min(max(idx, 0), len(knots) - 2)
    s = t - knots[idx]
    dy = s * (b[idx] + s * (c[idx] + s * d[idx]))
    return float(dfs[idx] * math.exp(-dy))


def _swap_schedule(spot: date, count: int, unit: str) -> list[tuple[date, date]]:
    qu = {"months": ql.Months, "years": ql.Years}[unit]
    end_unadj = _from_ql(ql.NullCalendar().advance(_to_ql(spot), count, qu, ql.Unadjusted, False))
    sched = ql.Schedule(
        _to_ql(spot),
        _to_ql(end_unadj),
        ql.Period(1, ql.Years),
        USNY_CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        True,
    )
    dates = [_from_ql(d) for d in sched]
    return list(zip(dates[:-1], dates[1:]))


def _fixing_intervals(start_d: date, end_d: date) -> list[tuple[date, date, int, int]]:
    days: list[date] = []
    cur = start_d
    while cur < end_d:
        if SOFR_CAL.isBusinessDay(_to_ql(cur)):
            days.append(cur)
        elif not days:
            prev = cur - timedelta(days=1)
            while not SOFR_CAL.isBusinessDay(_to_ql(prev)):
                prev -= timedelta(days=1)
            days.append(prev)
        cur += timedelta(days=1)

    cutoff_idx = max(0, len(days) - 1 - CUTOFF_DAYS) if len(days) >= 2 else 0
    items: list[tuple[date, date, int, int]] = []
    for i, f_day in enumerate(days):
        nxt_day = days[i + 1] if i + 1 < len(days) else _add_bd(f_day, 1, SOFR_CAL)
        if i >= len(days) - CUTOFF_DAYS:
            eff_f = days[cutoff_idx]
            eff_nxt = days[cutoff_idx + 1] if cutoff_idx + 1 < len(days) else _add_bd(eff_f, 1, SOFR_CAL)
        else:
            eff_f, eff_nxt = f_day, nxt_day
        a_start = max(start_d, f_day)
        a_end = min(end_d, nxt_day)
        acc_days = (a_end - a_start).days
        fix_days = (eff_nxt - eff_f).days
        items.append((eff_f, eff_nxt, acc_days, fix_days))
    return items


def bootstrap_curve_490() -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Bootstrap Curve 490 discount factors from the 26 market quotes."""
    spot = _add_bd(CURVE_BASE_DATE, 2, USNY_CAL)
    knots_dates: list[date] = []
    insts: list[tuple] = []
    for qtype, count, unit, rate in CURVE_490_QUOTES:
        if qtype == "deposit":
            end_d = _add_tenor_mf(spot, count, unit, USNY_CAL, eom=True)
            knots_dates.append(end_d)
            insts.append(("dep", spot, end_d, rate))
        else:
            legs = _swap_schedule(spot, count, unit)
            pay_last = _add_bd(legs[-1][1], PAYMENT_LAG_DAYS, USNY_CAL)
            knots_dates.append(pay_last)
            leg_items = [(s, e, _add_bd(e, PAYMENT_LAG_DAYS, USNY_CAL), _fixing_intervals(s, e)) for s, e in legs]
            insts.append(("swap", leg_items, rate))

    knots = np.array([0.0] + [(kd - CURVE_BASE_DATE).days / 365.0 for kd in knots_dates], dtype=float)
    x = -0.037 * knots[1:]

    def residuals(log_dfs: np.ndarray) -> np.ndarray:
        all_dfs = np.concatenate(([1.0], np.exp(log_dfs)))
        sp = _build_natural_log_cubic_spline(knots, all_dfs)
        df_spot = _eval_spline(sp, (spot - CURVE_BASE_DATE).days / 365.0)
        res = []
        for item in insts:
            if item[0] == "dep":
                _, s, e, rate = item
                df_e = _eval_spline(sp, (e - CURVE_BASE_DATE).days / 365.0)
                tau = (e - s).days / 360.0
                res.append(df_spot - df_e * (1.0 + rate * tau))
            else:
                _, leg_items, rate = item
                fix_pv = 0.0
                flt_pv = 0.0
                for s, e, pay, f_items in leg_items:
                    df_pay = _eval_spline(sp, (pay - CURVE_BASE_DATE).days / 365.0)
                    tau = (e - s).days / 360.0
                    fix_pv += rate * tau * df_pay
                    growth = 1.0
                    for ef, en, acc_d, fix_d in f_items:
                        df1 = _eval_spline(sp, (ef - CURVE_BASE_DATE).days / 365.0)
                        df2 = _eval_spline(sp, (en - CURVE_BASE_DATE).days / 365.0)
                        growth *= 1.0 + (acc_d / fix_d) * (df1 / df2 - 1.0)
                    flt_pv += (growth - 1.0) * df_pay
                res.append(flt_pv - fix_pv)
        return np.array(res, dtype=float)

    for _ in range(20):
        r0 = residuals(x)
        if np.max(np.abs(r0)) < 1e-14:
            break
        n = len(x)
        jac = np.zeros((n, n), dtype=float)
        eps = 1e-7
        for j in range(n):
            xp = x.copy()
            xp[j] += eps
            jac[:, j] = (residuals(xp) - r0) / eps
        x += np.linalg.solve(jac, -r0)

    all_dfs = np.concatenate(([1.0], np.exp(x)))
    return _build_natural_log_cubic_spline(knots, all_dfs)


def cap_schedule() -> list[tuple[date, date, date]]:
    """Build the 20 quarterly long-front caplet periods and payment dates."""
    sched = ql.Schedule(
        _to_ql(VALUATION_DATE),
        _to_ql(CAP_MATURITY),
        ql.Period(3, ql.Months),
        USNY_CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )
    dates = [_from_ql(d) for d in sched]
    # Long-front stub merges the 1-day front stub [2026-05-05, 2026-05-06] into the first quarter.
    dates = [dates[0], *dates[2:]]
    return [(s, e, _add_bd(e, PAYMENT_LAG_DAYS, USNY_CAL)) for s, e in zip(dates[:-1], dates[1:])]


def price_caplets(
    spline: tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray],
) -> list[tuple[date, date, date, float, float]]:
    """Evaluate analytical HW1F normal-growth PV and sigma vega for each caplet."""
    df_val = _eval_spline(spline, (VALUATION_DATE - CURVE_BASE_DATE).days / 365.0)
    results: list[tuple[date, date, date, float, float]] = []
    for start_d, end_d, pay_d in cap_schedule():
        grouped: dict[date, list[tuple[date, int, int]]] = defaultdict(list)
        for ef, en, acc_d, fix_d in _fixing_intervals(start_d, end_d):
            grouped[ef].append((en, acc_d, fix_d))

        growth = 1.0
        loadings: dict[date, float] = {}
        for ef in sorted(grouped):
            for en, acc_d, fix_d in grouped[ef]:
                df1 = _eval_spline(spline, (ef - CURVE_BASE_DATE).days / 365.0)
                df2 = _eval_spline(spline, (en - CURVE_BASE_DATE).days / 365.0)
                ratio = df1 / df2
                weight = acc_d / fix_d
                g = 1.0 + weight * (ratio - 1.0)
                growth *= g
                h = (en - ef).days / 365.0
                loading = weight * ratio * (1.0 - math.exp(-HW_KAPPA * h)) / (HW_KAPPA * g)
                loadings[ef] = loadings.get(ef, 0.0) + loading

        fix_dates = sorted(loadings)
        exposure = 0.0
        variance = 0.0
        for idx in range(len(fix_dates) - 1, -1, -1):
            fd = fix_dates[idx]
            exposure += loadings[fd]
            prev_fd = fix_dates[idx - 1] if idx > 0 else VALUATION_DATE
            dt = max(0, (fd - prev_fd).days) / 365.0
            variance += exposure * exposure * (1.0 - math.exp(-2.0 * HW_KAPPA * dt)) / (2.0 * HW_KAPPA)
            exposure *= math.exp(-HW_KAPPA * dt)

        b = growth * math.sqrt(variance)
        days = (end_d - start_d).days
        m = growth - 1.0 - CAP_STRIKE * days / 360.0
        z = m / (HW_SIGMA * b)
        df_pay = _eval_spline(spline, (pay_d - CURVE_BASE_DATE).days / 365.0) / df_val
        pv = CAP_NOTIONAL * df_pay * (m * _norm_cdf(z) + HW_SIGMA * b * _norm_pdf(z))
        vega = 0.01 * CAP_NOTIONAL * df_pay * b * _norm_pdf(z)
        results.append((pay_d, start_d, end_d, pv, vega))
    return results


def main() -> int:
    """Recompute the HW1F caplet values and check the stored fixture CSV."""
    spline = bootstrap_curve_490()
    df_val = _eval_spline(spline, (VALUATION_DATE - CURVE_BASE_DATE).days / 365.0)
    first_pay_df = _eval_spline(spline, (date(2026, 8, 10) - CURVE_BASE_DATE).days / 365.0) / df_val
    rows = price_caplets(spline)

    with HW1F_CSV.open(newline="") as f:
        hw1f_csv = list(csv.DictReader(f))
    with SWPM_CSV.open(newline="") as f:
        swpm_csv = list(csv.DictReader(f))

    max_pv_err = 0.0
    max_vega_err = 0.0
    max_diff_err = 0.0
    total_pv = 0.0
    total_vega = 0.0

    for (pay_d, start_d, end_d, pv, vega), hw_row, sw_row in zip(rows, hw1f_csv, swpm_csv, strict=True):
        assert pay_d.isoformat() == hw_row["payment_date"]
        assert start_d.isoformat() == hw_row["start_date"]
        assert end_d.isoformat() == hw_row["maturity"]
        pv_err = abs(pv - float(hw_row["pv_usd"]))
        vega_err = abs(vega - float(hw_row["hw_sigma_vega_usd"]))
        diff_err = abs((pv - float(sw_row["pv_usd"])) - float(hw_row["hw1f_minus_swpm_usd"]))
        max_pv_err = max(max_pv_err, pv_err)
        max_vega_err = max(max_vega_err, vega_err)
        max_diff_err = max(max_diff_err, diff_err)
        total_pv += pv
        total_vega += vega

    total_pv_err = abs(total_pv - 257_834.9977767918)
    total_vega_err = abs(total_vega - 251_594.68382787)
    ok = max(max_pv_err, max_vega_err, max_diff_err, total_pv_err, total_vega_err) < 1e-6

    print(f"first_payment_df={first_pay_df:.8f}")
    print(f"total_pv={total_pv!r} (diff={total_pv_err:.3e})")
    print(f"total_hw_sigma_vega={total_vega!r} (diff={total_vega_err:.3e})")
    print(f"caplet_max_err: pv={max_pv_err:.3e}, vega={max_vega_err:.3e}, hw1f_minus_swpm={max_diff_err:.3e}")
    print(f"STATUS={'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
