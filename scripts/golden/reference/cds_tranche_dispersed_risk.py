"""Independent reference calculation for dispersed-issuer CDS tranche CS01 and Recovery01.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.cds_tranche_dispersed_risk``

The script reads no file, imports nothing from ``finstack_quant``, and writes
nothing. It calibrates single-knot 5Y ISDA North America CDS hazard curves via
QuantLib Brent root finding and integrates the 2-name Gaussian copula tranche
PV via 256-point Gauss-Legendre quadrature (cross-checked at 192 points).

Reproduces (in ``finstack-quant/valuations/tests/instruments/cds_tranche/metrics_calculator_tests.rs``):
- ``tranche_cs01_rebootstraps_consumed_issuer_quotes`` (:865):
  total CS01, ``cs01::ISSUER-A``, and ``cs01::ISSUER-B`` for the 0-100% 2-name
  pool with ISSUER-A = 150 bp and ISSUER-B = 500 bp (40% recovery).
- ``tranche_recovery01_moves_each_issuer_recovery_and_recalibrates_its_curve`` (:972):
  total Recovery01, ``recovery01::ISSUER-A``, and ``recovery01::ISSUER-B`` for
  the 3-7% mezzanine tranche with ISSUER-A (150 bp, 40% recovery) and
  ISSUER-B (500 bp, 25% recovery), central +/-0.01 recovery bump with quote
  recalibration.

Produced with Python 3.14, NumPy, and QuantLib (no SciPy).
"""

from __future__ import annotations

from datetime import date, timedelta
from math import exp, log, pi, sqrt
from statistics import NormalDist

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

AS_OF = date(2025, 1, 1)
MATURITY = date(2030, 1, 1)
PILLAR_DATE = AS_OF + timedelta(days=5 * 365)  # 2029-12-31
NOTIONAL = 10_000_000.0
COUPON = 0.05
CORRELATION = 0.30
DISC_KNOTS = [(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)]
FED = ql.UnitedStates(ql.UnitedStates.FederalReserve)
WKND = ql.WeekendsOnly()
NORMAL = NormalDist()


def to_ql_date(d: date) -> ql.Date:
    return ql.Date(d.day, d.month, d.year)


def add_bdays(cal: ql.Calendar, d: date, n: int) -> date:
    return cal.advance(to_ql_date(d), n, ql.Days).to_date()


def act360(a: date, b: date) -> float:
    return (b - a).days / 360.0


def act365f(a: date, b: date) -> float:
    return (b - a).days / 365.0


def discount_factor(d: date) -> float:
    t = act365f(AS_OF, d)
    if t <= 0.0:
        return 1.0
    ts = [p[0] for p in DISC_KNOTS]
    log_dfs = [log(p[1]) for p in DISC_KNOTS]
    if t <= ts[-1]:
        return exp(float(np.interp(t, ts, log_dfs)))
    slope = (log_dfs[-1] - log_dfs[-2]) / (ts[-1] - ts[-2])
    return exp(log_dfs[-1] + slope * (t - ts[-1]))


def gl_normal(n: int, bound: float = 10.0) -> tuple[np.ndarray, np.ndarray]:
    x, w = np.polynomial.legendre.leggauss(n)
    half = bound
    nodes = half * x
    weights = half * w * np.exp(-0.5 * nodes**2) / sqrt(2.0 * pi)
    return nodes, weights


def within_period_default_fraction(s0: float, s1: float) -> float:
    if s0 <= 0.0 or s1 <= 0.0 or s1 >= s0:
        return 0.5
    v = -log(s1 / s0)
    if v < 1e-4:
        return 0.5 - v / 12.0 + (v**3) / 720.0 - (v**5) / 30240.0
    return 1.0 / v - 1.0 / (exp(v) - 1.0)


def generate_imm_schedule(as_of: date, maturity: date, cal: ql.Calendar) -> list[tuple[date, date, date]]:
    candidates = [date(yr, m, 20) for yr in range(as_of.year - 1, maturity.year + 2) for m in (3, 6, 9, 12)]
    start = [d for d in candidates if d <= as_of][-1]
    periods = []
    cur = start
    while cur < maturity:
        nxt = min([d for d in candidates if d > cur] + [maturity])
        pay = add_bdays(cal, nxt, 0)
        if pay >= as_of:
            periods.append((cur, nxt, pay))
        cur = nxt
    return periods


def calibrate_flat_hazard(spread_bp: float, recovery: float, pillar_date: date = PILLAR_DATE) -> float:
    """Calibrate single-knot ACT/365F hazard rate matching an ISDA NA par CDS quote."""
    coupon = spread_bp / 10_000.0
    imm_dates = [date(yr, m, 20) for yr in range(AS_OF.year - 1, pillar_date.year + 2) for m in (3, 6, 9, 12)]
    prev = [d for d in imm_dates if d <= AS_OF][-1]
    rolls = [prev] + [d for d in imm_dates if prev < d < pillar_date] + [pillar_date]
    periods = []
    for i in range(1, len(rolls)):
        s, e = rolls[i - 1], rolls[i]
        pay = add_bdays(FED, e, 0)
        acc_e = e + timedelta(days=1) if i == len(rolls) - 1 else pay
        periods.append((add_bdays(FED, s, 0) if i > 1 else s, acc_e, pay))
    rebate_days = (AS_OF - prev).days + 1
    rebate = (rebate_days / 360.0) * discount_factor(add_bdays(FED, AS_OF, 3))

    def pv_diff(h: float) -> float:
        daily_h = h / 365.0
        prot = 0.0
        ann = -rebate
        surv = 1.0
        day = AS_OF + timedelta(days=1)
        for acc_s, acc_e, pay in periods:
            while day < acc_e:
                op = -log(discount_factor(day - timedelta(days=1)))
                cl = -log(discount_factor(day))
                decay = daily_h + cl - op
                z0 = (1.0 - exp(-decay)) / decay
                z1 = (z0 - exp(-decay)) / decay
                mass = surv * daily_h * exp(-op)
                prot += (1.0 - recovery) * mass * z0
                ann += mass * (((day - acc_s).days + 0.5) * z0 + z1) / 360.0
                surv *= exp(-daily_h)
                day += timedelta(days=1)
            ann += ((acc_e - acc_s).days / 360.0) * surv * discount_factor(pay)
        return prot - coupon * ann

    guess = max(spread_bp / 10_000.0 / (1.0 - recovery), 1e-4)
    return ql.Brent().solve(pv_diff, 1e-13, guess, 1e-6, 1.0)


def price_two_name_tranche(
    ha: float,
    ra: float,
    hb: float,
    rb: float,
    attach_pct: float,
    detach_pct: float,
    index_hazard: float,
    nodes: int = 256,
) -> float:
    """Price a 2-name Receive (protection seller) tranche via Gaussian copula GL quadrature."""
    gl_x, gl_w = gl_normal(nodes, 10.0)
    periods = generate_imm_schedule(AS_OF, MATURITY, WKND)
    eff_a, eff_d = attach_pct / 100.0, detach_pct / 100.0
    width = eff_d - eff_a
    s_rho = sqrt(CORRELATION)
    s_1m = sqrt(1.0 - CORRELATION)
    la_unit, lb_unit = 0.5 * (1.0 - ra), 0.5 * (1.0 - rb)
    ra_unit, rb_unit = 0.5 * ra, 0.5 * rb

    def band_loss(x: float) -> float:
        return 0.0 if x <= eff_a else min(x - eff_a, width) / width

    def band_wd(x: float) -> float:
        return (min(x, 1.0 - eff_a) - min(x, 1.0 - eff_d)) / width

    el_c, wd_c = [], []
    for _, acce, _ in periods:
        t = act365f(AS_OF, acce)
        pda, pdb = 1.0 - exp(-ha * t), 1.0 - exp(-hb * t)
        ca = np.array([NORMAL.cdf((NORMAL.inv_cdf(pda) - s_rho * z) / s_1m) for z in gl_x])
        cb = np.array([NORMAL.cdf((NORMAL.inv_cdf(pdb) - s_rho * z) / s_1m) for z in gl_x])
        p00, p10, p01, p11 = (1.0 - ca) * (1.0 - cb), ca * (1.0 - cb), (1.0 - ca) * cb, ca * cb
        el_c.append(
            float(
                gl_w
                @ (
                    p00 * band_loss(0.0)
                    + p10 * band_loss(la_unit)
                    + p01 * band_loss(lb_unit)
                    + p11 * band_loss(la_unit + lb_unit)
                )
            )
        )
        wd_c.append(
            float(
                gl_w
                @ (
                    p00 * band_wd(0.0)
                    + p10 * band_wd(ra_unit)
                    + p01 * band_wd(rb_unit)
                    + p11 * band_wd(ra_unit + rb_unit)
                )
            )
        )

    pv = 0.0
    pel = pwd = 0.0
    for i, (accs, acce, pay) in enumerate(periods):
        el_i, wd_i = el_c[i], wd_c[i]
        del_i, dwd_i = max(el_i - pel, 0.0), max(wd_i - pwd, 0.0)
        outstanding = NOTIONAL * max(1.0 - pel - pwd, 0.0)
        yf = act360(accs, acce)
        ps = min(max(accs, AS_OF), acce)
        rem = act360(ps, acce)
        s0 = 1.0 if ps <= AS_OF else exp(-index_hazard * act365f(AS_OF, ps))
        s1 = exp(-index_hazard * act365f(AS_OF, acce))
        df_f = within_period_default_fraction(s0, s1)
        aod = (1.0 - df_f) * rem * NOTIONAL * (del_i + dwd_i)
        pv += COUPON * max(yf * outstanding - aod, 0.0) * discount_factor(pay)
        if del_i > 0.0:
            pdays = max((acce - ps).days, 0)
            t_def = ps + timedelta(days=round(pdays * df_f))
            pv -= del_i * NOTIONAL * discount_factor(t_def)
        pel, pwd = el_i, wd_i
    return pv


def main() -> None:
    h_idx_100 = calibrate_flat_hazard(100.0, 0.40)
    ha = calibrate_flat_hazard(150.0, 0.40)
    hb = calibrate_flat_hazard(500.0, 0.40)
    ha_up, ha_dn = calibrate_flat_hazard(151.0, 0.40), calibrate_flat_hazard(149.0, 0.40)
    hb_up, hb_dn = calibrate_flat_hazard(501.0, 0.40), calibrate_flat_hazard(499.0, 0.40)

    cs01_total = 0.5 * (
        price_two_name_tranche(ha_up, 0.40, hb_up, 0.40, 0.0, 100.0, h_idx_100)
        - price_two_name_tranche(ha_dn, 0.40, hb_dn, 0.40, 0.0, 100.0, h_idx_100)
    )
    cs01_a = 0.5 * (
        price_two_name_tranche(ha_up, 0.40, hb, 0.40, 0.0, 100.0, h_idx_100)
        - price_two_name_tranche(ha_dn, 0.40, hb, 0.40, 0.0, 100.0, h_idx_100)
    )
    cs01_b = 0.5 * (
        price_two_name_tranche(ha, 0.40, hb_up, 0.40, 0.0, 100.0, h_idx_100)
        - price_two_name_tranche(ha, 0.40, hb_dn, 0.40, 0.0, 100.0, h_idx_100)
    )
    print(f"Dispersed 0-100% CS01: total={cs01_total!r}, ISSUER-A={cs01_a!r}, ISSUER-B={cs01_b!r}")

    def mezz_pv(ra: float, rb: float, nodes: int = 256) -> float:
        return price_two_name_tranche(
            calibrate_flat_hazard(150.0, ra),
            ra,
            calibrate_flat_hazard(500.0, rb),
            rb,
            3.0,
            7.0,
            0.02,
            nodes=nodes,
        )

    rec01_total = 0.5 * (mezz_pv(0.41, 0.26) - mezz_pv(0.39, 0.24))
    rec01_a = 0.5 * (mezz_pv(0.41, 0.25) - mezz_pv(0.39, 0.25))
    rec01_b = 0.5 * (mezz_pv(0.40, 0.26) - mezz_pv(0.40, 0.24))
    rec01_total_192 = 0.5 * (mezz_pv(0.41, 0.26, 192) - mezz_pv(0.39, 0.24, 192))
    print(
        f"Dispersed 3-7% Recovery01: total={rec01_total!r}, ISSUER-A={rec01_a!r}, "
        f"ISSUER-B={rec01_b!r}, 192_diff={abs(rec01_total - rec01_total_192):.3e}"
    )


if __name__ == "__main__":
    main()
