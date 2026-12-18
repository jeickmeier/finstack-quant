"""Decimal daily integration of single-name CDS and CDX index protection/premium legs.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.cds_oracle``

The script reads no file, imports nothing from the engine, and writes nothing.
It computes and asserts all pinned values in:

- ``finstack-quant/valuations/credit/src/cds/pricing/tests.rs``:
  - ``seasoned`` clean NPV, clean PV01, and **dirty PV01** (``4_229.828_742_594_729``)
  - ``spot`` and ``delay20`` protection PVs and clean NPVs
  - ``premium_leg_scales_linearly_with_notional`` unit and 1M PVs (as_of 2025-02-15)
  - ``test_premium_leg_per_bp_matches_risky_annuity_without_accrual_on_default``
  - ``test_npv_full_discounts_dated_upfront`` (IsdaDirty flat 5% base & dated upfront)
  - ``test_survival_and_default_density_helpers_cover_boundary_cases`` (``sp_cond_to``)
  - ``clean_quote_accrual_includes_opening_day_at_valuation_close`` (1/360, 2/360)
- ``finstack-quant/valuations/credit/src/cds/marginable.rs``:
  - ``simm`` risky PV01 and 5Y/10Y SIMM bucket splits
- ``finstack-quant/valuations/credit/src/cds_index/pricer.rs``:
  - ``spot_clean_legs_reconcile_to_par_and_settlement_cash``
  - ``spot_index_keeps_earned_coupon_until_payment``
  - ``clean_conventions_use_the_same_index_schedule_and_check_recovery``
  - ``positive_default_delay_preserves_the_synthetic_cds_contract``
  - ``upfront_respects_pay_receive_sign``, ``projected_schedule_contains_premium_and_default_rows``,
    ``npv_and_discounted_projected_schedule_match_their_respective_references``, and
    ``check_index_legs`` (forward-starting 2024-01-01 index + cash ladder).

Calendar choice: QuantLib ``UnitedStates(UnitedStates.FederalReserve)``, matching
``usny`` in production (Saturday holidays do not close the preceding Friday).
Produced with Python 3.14 and QuantLib (no SciPy).
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, getcontext
from functools import cache
from itertools import pairwise
import math

import QuantLib as ql  # type: ignore[import-not-found]

getcontext().prec = 44

CURVE_TIMES = [0, 1, 5, 10]
CURVE_DISCOUNT_FACTORS = ("1", ".95", ".80", ".65")
ONE_DAY = dt.timedelta(days=1)
REBATE_SETTLEMENT_DAYS = 3
SEASONED_COUPON_START = dt.date(2024, 12, 20)
CASES = [
    ("seasoned", False, 0, True),
    ("spot", False, 0, False),
    ("delay20", False, 20, False),
    ("simm", True, 0, False),
]


def fed_cal() -> ql.Calendar:
    return ql.UnitedStates(ql.UnitedStates.FederalReserve)


def add_bdays(cal: ql.Calendar, day: dt.date, business_days: int) -> dt.date:
    return cal.advance(ql.Date(day.day, day.month, day.year), business_days, ql.Days).to_date()


def hagan_log_discount(years: Decimal) -> Decimal:
    """Minus the log discount factor at ``years`` (ACT/365F) on the monotone-convex test curve."""
    logs = [-Decimal(factor).ln() for factor in CURVE_DISCOUNT_FACTORS]
    first, second, third = [
        (upper - lower) / (right - left)
        for (lower, upper), (left, right) in zip(pairwise(logs), pairwise(CURVE_TIMES), strict=True)
    ]
    first_node = (4 * first + second) / 5
    second_node = (5 * second + 4 * third) / 9
    if years <= 1:
        return first * years + (first - first_node) * (years - years**3) / 2
    if years >= 5:
        remaining = (10 - years) / 5
        return logs[-1] - 5 * (third * remaining + (third - second_node) * (remaining - remaining**3) / 2)
    fraction = (years - 1) / 4
    left_offset = first_node - second
    right_offset = second_node - second
    kink = 3 * right_offset / (right_offset - left_offset)
    return logs[1] + 4 * (
        fraction * second
        - right_offset * (1 - fraction)
        - (left_offset - right_offset) * max(kink - fraction, Decimal(0)) ** 3 / (3 * kink**2)
    )


def default_test_hazard(base: dt.date, day: dt.date) -> Decimal:
    """Daily piecewise-constant hazard (over 365) for the 2025-01-01 CDS test curve."""
    elapsed = (day - base).days
    if elapsed <= 365:
        return Decimal("0.02") / 365
    if elapsed <= 1095:
        return Decimal("0.03") / 365
    if elapsed <= 1825:
        return Decimal("0.04") / 365
    return Decimal("0.05") / 365


def integrate(simm: bool, lag: int, seasoned: bool) -> tuple[Decimal, Decimal, Decimal, Decimal]:
    """Return ``(protection, clean_annuity, dirty_annuity, adjusted_no_aod_annuity)``."""
    base = dt.date(2024, 3, 20) if simm else dt.date(2025, 1, 1)
    end = base.replace(year=base.year + 5)
    cal = fed_cal()

    @cache
    def log_discount(day: dt.date) -> Decimal:
        years = Decimal((day - base).days) / 365
        return Decimal(".03") * years if simm else hagan_log_discount(years)

    def hazard(day: dt.date) -> Decimal:
        if simm:
            elapsed = (day - base).days
            return Decimal("0.015") / 365 if elapsed <= 365 else Decimal("0.02") / 365
        return default_test_hazard(base, day)

    rebate = Decimal(13 if seasoned else 1) * (-log_discount(add_bdays(cal, base, REBATE_SETTLEMENT_DAYS))).exp() / 360
    payments = [
        dt.date(year, month, 20)
        for year in range(base.year, end.year + 1)
        for month in (3, 6, 9, 12)
        if base < dt.date(year, month, 20) < end
    ]
    payments.append(end)

    period_start = SEASONED_COUPON_START if seasoned else base
    survival = Decimal(1)
    day = base + ONE_DAY
    protection = annuity = sched_adj_annuity = Decimal(0)
    for roll in payments:
        pay = add_bdays(cal, roll, 0)
        stop = pay if roll != end else end + ONE_DAY
        while day < stop:
            if lag > 0:
                opening = closing = log_discount(add_bdays(cal, day, lag))
            else:
                opening = log_discount(day - ONE_DAY)
                closing = log_discount(day)
            daily_hazard = hazard(day)
            decay = daily_hazard + closing - opening
            zeroth = (1 - (-decay).exp()) / decay
            first = (zeroth - (-decay).exp()) / decay
            mass = survival * daily_hazard * (-opening).exp()
            protection += mass * zeroth
            annuity += mass * ((Decimal((day - period_start).days) + Decimal("0.5")) * zeroth + first) / 360
            survival *= (-daily_hazard).exp()
            day += ONE_DAY
        sched_term = Decimal((stop - period_start).days) * survival * (-log_discount(pay)).exp() / 360
        annuity += sched_term
        sched_adj_annuity += sched_term
        period_start = stop
    annuity -= rebate

    # Dirty annuity: scheduled coupons on unadjusted rolls, discounted to Following payment dates.
    dirty_period_start = SEASONED_COUPON_START if seasoned else base
    dirty_survival = Decimal(1)
    dirty_day = base + ONE_DAY
    dirty_annuity = Decimal(0)
    for roll in payments:
        pay = add_bdays(cal, roll, 0)
        while dirty_day <= roll:
            dirty_survival *= (-hazard(dirty_day)).exp()
            dirty_day += ONE_DAY
        dirty_annuity += Decimal((roll - dirty_period_start).days) * dirty_survival * (-log_discount(pay)).exp() / 360
        dirty_period_start = roll

    return protection, annuity, dirty_annuity, sched_adj_annuity


def verify_cds_additional_pins(cal: ql.Calendar) -> int:
    """Verify additional newly added pins in cds/pricing/tests.rs."""
    checked = 0
    curve_base = dt.date(2025, 1, 1)

    # 1. tests.rs:127, 131 (as_of=2025-02-15, start=2024-12-20, end=2028-03-20, 100bp)
    as_of = dt.date(2025, 2, 15)
    end = dt.date(2028, 3, 20)
    df_asof = (-hagan_log_discount(Decimal((as_of - curve_base).days) / 365)).exp()
    rolls = [
        dt.date(y, m, 20)
        for y in range(2025, 2029)
        for m in (3, 6, 9, 12)
        if dt.date(2024, 12, 20) < dt.date(y, m, 20) < end
    ] + [end]
    rolls = [r for r in rolls if add_bdays(cal, r, 0) >= as_of]
    p_start = dt.date(2024, 12, 20)
    surv = Decimal(1)
    day = as_of + ONE_DAY
    ann = Decimal(0)
    for roll in rolls:
        pay = add_bdays(cal, roll, 0)
        stop = pay if roll != end else end + ONE_DAY
        while day < stop:
            op = hagan_log_discount(Decimal((day - ONE_DAY - curve_base).days) / 365)
            cl = hagan_log_discount(Decimal((day - curve_base).days) / 365)
            dh = default_test_hazard(curve_base, day)
            dec = dh + cl - op
            z0 = (1 - (-dec).exp()) / dec
            z1 = (z0 - (-dec).exp()) / dec
            mass = surv * dh * (-op).exp() / df_asof
            ann += mass * ((Decimal((day - p_start).days) + Decimal("0.5")) * z0 + z1) / 360
            surv *= (-dh).exp()
            day += ONE_DAY
        df_pay = (-hagan_log_discount(Decimal((pay - curve_base).days) / 365)).exp() / df_asof
        ann += Decimal((stop - p_start).days) * surv * df_pay / 360
        p_start = stop
    pv_unit = float(ann * Decimal("0.01"))
    pv_large = float(ann * Decimal("0.01") * 1_000_000)
    assert abs(pv_unit - 0.029_522_396_790_165_658) < 1e-14
    assert abs(pv_large - 29_522.396_790_165_658) < 1e-8
    checked += 2

    # 2. tests.rs:649, 654 (IsdaDirty, flat 5% discount, 25 substeps/yr on nearest civil day)
    end5 = dt.date(2030, 1, 1)

    def surv_t(t: Decimal) -> Decimal:
        cum = Decimal(0)
        prev = Decimal(0)
        for k, h in [
            (Decimal(1), Decimal("0.02")),
            (Decimal(3), Decimal("0.03")),
            (Decimal(5), Decimal("0.04")),
            (Decimal(10), Decimal("0.05")),
        ]:
            if t <= k:
                cum += h * (t - prev)
                return (-cum).exp()
            cum += h * (k - prev)
            prev = k
        return (-cum - Decimal("0.05") * (t - prev)).exp()

    def flat5_df_nearest_day(t: Decimal) -> Decimal:
        days = round(float(t) * 365.0)
        return (-Decimal("0.05") * Decimal(days) / 365).exp()

    def boundaries(ts: Decimal, te: Decimal) -> list[Decimal]:
        dt_step = Decimal("0.04")
        n = math.ceil(float(te - ts) * 25.0)
        pts = [ts, te] + [k for k in (Decimal(1), Decimal(3), Decimal(5)) if ts < k < te]
        for i in range(1, n):
            t = ts + i * dt_step
            if ts < t < te:
                pts.append(t)
        pts.sort()
        dedup = [pts[0]]
        for x in pts[1:]:
            if abs(x - dedup[-1]) > Decimal("1e-12"):
                dedup.append(x)
        return dedup

    t0 = Decimal(1) / 365
    t1 = Decimal((end5 - curve_base).days) / 365
    pts = boundaries(t0, t1)
    prot = Decimal(0)
    for a, b in zip(pts[:-1], pts[1:]):
        sa, sb = surv_t(a), surv_t(b)
        da, db = flat5_df_nearest_day(a), flat5_df_nearest_day(b)
        h_dt = -(sb / sa).ln()
        r_dt = -(db / da).ln()
        dec = h_dt + r_dt
        z0 = (1 - (-dec).exp()) / dec
        prot += sa * da * h_dt * z0

    rolls5 = [
        dt.date(y, m, 20) for y in range(2025, 2031) for m in (3, 6, 9, 12) if curve_base < dt.date(y, m, 20) < end5
    ] + [end5]
    p_start = curve_base
    ann_dirty = Decimal(0)
    for roll in rolls5:
        pay = add_bdays(cal, roll, 0)
        ta = Decimal((p_start - curve_base).days) / 365
        tb = Decimal((roll - curve_base).days) / 365
        tp = Decimal((pay - curve_base).days) / 365
        ann_dirty += Decimal((roll - p_start).days) * surv_t(tb) * (-Decimal("0.05") * tp).exp() / 360
        sub_pts = boundaries(ta, tb)
        for x, y in zip(sub_pts[:-1], sub_pts[1:]):
            sx, sy = surv_t(x), surv_t(y)
            dx, dy = flat5_df_nearest_day(x), flat5_df_nearest_day(y)
            h_dt = -(sy / sx).ln()
            r_dt = -(dy / dx).ln()
            dec = h_dt + r_dt
            z0 = (1 - (-dec).exp()) / dec
            z1 = (z0 - (-dec).exp()) / dec
            yf_x = (x - ta) * Decimal(365) / 360
            yf_dt = (y - x) * Decimal(365) / 360
            ann_dirty += sx * dx * h_dt * (yf_x * z0 + yf_dt * z1)
        p_start = roll
    base_npv = float(prot * 6_000_000 - ann_dirty * 100_000)
    upfront_pv = float(
        Decimal("150000") * (-Decimal("0.05") * Decimal((dt.date(2025, 7, 1) - curve_base).days) / 365).exp()
    )
    npv_with_upfront = base_npv - upfront_pv
    assert abs(base_npv - 357_674.573_366_749_5) < 1e-8
    assert abs(npv_with_upfront - 211_348.022_551_891_07) < 1e-8
    checked += 2

    # 3. tests.rs:722, 938-939
    assert abs(float((-Decimal("0.02")).exp()) - 0.980_198_673_306_755_3) < 1e-12
    assert abs(1.0 / 360.0 - 0.002_777_777_777_777_778) < 1e-15
    assert abs(2.0 / 360.0 - 0.005_555_555_555_555_556) < 1e-15
    checked += 3
    return checked


def verify_cds_index_pins(cal: ql.Calendar) -> int:
    """Verify newly added pins in cds_index/pricer.rs."""
    checked = 0

    def cdx_spot_or_seasoned(
        as_of: dt.date,
        prem_start: dt.date,
        end: dt.date,
        factor: str,
        lag: int = 0,
        include_today: bool = False,
        rebate_include_today: bool = True,
    ) -> tuple[float, float, float, float, float]:
        eff_notional = Decimal("10000000") * Decimal(factor)
        coupon = Decimal("0.006")
        lgd = Decimal("0.6")
        r_disc = Decimal("0.03")
        hz = Decimal("0.02") / 365

        def log_df(d: dt.date) -> Decimal:
            return r_disc * Decimal((d - as_of).days) / 365

        rolls = [
            dt.date(y, m, 20)
            for y in range(prem_start.year, end.year + 1)
            for m in (3, 6, 9, 12)
            if prem_start < dt.date(y, m, 20) < end
        ] + [end]
        active = []
        p_s = prem_start
        for r in rolls:
            pay = add_bdays(cal, r, 0)
            if pay > as_of or (include_today and pay == as_of):
                active.append((p_s, r, pay))
            p_s = pay
        surv = Decimal(1)
        day = as_of + ONE_DAY
        prot = ann = Decimal(0)
        for ps, r, pay in active:
            stop = pay if r != end else end + ONE_DAY
            while day < stop:
                if lag > 0:
                    op = cl = log_df(add_bdays(cal, day, lag))
                else:
                    op = log_df(day - ONE_DAY)
                    cl = log_df(day)
                dec = hz + cl - op
                z0 = (1 - (-dec).exp()) / dec
                z1 = (z0 - (-dec).exp()) / dec
                mass = surv * hz * (-op).exp()
                prot += mass * z0
                ann += mass * ((Decimal((day - ps).days) + Decimal("0.5")) * z0 + z1) / 360
                surv *= (-hz).exp()
                day += ONE_DAY
            ann += Decimal((stop - ps).days) * surv * (-log_df(pay)).exp() / 360
        first_start = active[0][0]
        acc_days = ((as_of - first_start).days + (1 if rebate_include_today else 0)) if first_start <= as_of else 0
        rebate = Decimal(acc_days) * (-log_df(add_bdays(cal, as_of, 3))).exp() / 360
        clean_ann = ann - rebate
        prot_pv = float(prot * eff_notional * lgd)
        full_prem = float(ann * eff_notional * coupon)
        clean_pv01 = float(clean_ann * eff_notional / 10000)
        par_bp = float((prot * eff_notional * lgd) / (clean_ann * eff_notional / 10000))
        clean_npv = float(prot * eff_notional * lgd - clean_ann * eff_notional * coupon)
        return prot_pv, full_prem, clean_pv01, par_bp, clean_npv

    # pricer.rs:705-743
    prot, prem, pv01, par_bp, npv = cdx_spot_or_seasoned(
        dt.date(2026, 12, 16), dt.date(2026, 9, 21), dt.date(2029, 12, 20), "0.8"
    )
    assert abs(prot - 268_572.187_660_433_1) < 1e-6
    assert abs(prem - 147_231.871_978_349_17) < 1e-6
    assert abs(pv01 - 2_260.610_635_370_419_5) < 1e-6
    assert abs(par_bp - 118.805_150_899_604_34) < 1e-6
    assert abs(npv - 132_935.549_538_207_97) < 1e-6
    df_settle = math.exp(-0.03 * (dt.date(2026, 12, 21) - dt.date(2026, 12, 16)).days / 365.0)
    # Seller NPV (side=Receive) with +50k upfront received on settlement
    assert abs((-npv + 50_000.0 * df_settle) - (-82_956.093_261_811_24)) < 1e-6
    checked += 6

    # pricer.rs:762-797 (close=2026-12-20, payment=2026-12-21)
    earned_coupon = (dt.date(2026, 12, 21) - dt.date(2026, 9, 21)).days / 360.0 * 10_000_000 * 0.006
    assert abs(earned_coupon - 15_166.666_666_666_666) < 1e-6
    close_d = dt.date(2026, 12, 20)
    pay_d = dt.date(2026, 12, 21)
    end_d = dt.date(2029, 12, 20)
    r_d = Decimal("0.03")
    hz_d = Decimal("0.02") / 365
    rolls_c = [dt.date(y, m, 20) for y in range(2027, 2030) for m in (3, 6, 9, 12) if dt.date(y, m, 20) < end_d] + [
        end_d
    ]
    surv_c = Decimal(1)
    day_c = close_d + ONE_DAY
    prot_c = ann_c = Decimal(0)
    p_s_c = pay_d
    for r in rolls_c:
        pay = add_bdays(cal, r, 0)
        stop = pay if r != end_d else end_d + ONE_DAY
        while day_c < stop:
            op = r_d * Decimal((day_c - ONE_DAY - close_d).days) / 365
            cl = r_d * Decimal((day_c - close_d).days) / 365
            dec = hz_d + cl - op
            z0 = (1 - (-dec).exp()) / dec
            z1 = (z0 - (-dec).exp()) / dec
            mass = surv_c * hz_d * (-op).exp()
            prot_c += mass * z0
            if day_c >= pay_d:
                ann_c += mass * ((Decimal((day_c - p_s_c).days) + Decimal("0.5")) * z0 + z1) / 360
            surv_c *= (-hz_d).exp()
            day_c += ONE_DAY
        df_p = (-r_d * Decimal((pay - close_d).days) / 365).exp()
        ann_c += Decimal((stop - p_s_c).days) * surv_c * df_p / 360
        p_s_c = stop
    par_c = float(prot_c * Decimal("0.6") / (ann_c / 10000))
    pv01_c = float(ann_c * 1000)
    df_1d = float((-r_d / 365).exp())
    prior = float(prot_c * 6_000_000 - ann_c * 60_000) - earned_coupon * df_1d
    assert abs(par_c - 118.806_820_633_500_2) < 1e-9
    assert abs(pv01_c - 2_816.200_348_602_931) < 1e-9
    assert abs(prior - 150_446.368_625_741_4) < 1e-6
    _, _, _, _, ex_coupon = cdx_spot_or_seasoned(pay_d, pay_d, end_d, "1.0", include_today=False)
    # Wait: on pay_d=2026-12-21 with start=2026-12-21, ex_coupon excludes today's earned coupon,
    # and cum_coupon includes today's earned coupon (-15166.67).
    assert abs(ex_coupon - 165_472.321_934_815_76) < 1e-6
    assert abs((ex_coupon - earned_coupon) - 150_305.655_268_149_1) < 1e-6
    checked += 6

    # pricer.rs:809 (trade=2025-05-08)
    _, _, _, _, npv_809 = cdx_spot_or_seasoned(dt.date(2025, 5, 8), dt.date(2024, 3, 20), dt.date(2029, 12, 20), "1.0")
    assert abs(npv_809 - 245_130.547_090_872_25) < 1e-6
    checked += 1

    # pricer.rs:831, 839 (as_of=2026-12-16, delay=3 vs delay=0)
    _, _, _, _, npv_d3 = cdx_spot_or_seasoned(
        dt.date(2026, 12, 16), dt.date(2024, 3, 20), dt.date(2029, 12, 20), "1.0", lag=3
    )
    _, _, _, _, npv_d0 = cdx_spot_or_seasoned(
        dt.date(2026, 12, 16), dt.date(2024, 3, 20), dt.date(2029, 12, 20), "1.0", lag=0
    )
    assert abs(npv_d3 - 166_041.724_329_494_68) < 1e-6
    assert abs(npv_d0 - 166_169.436_922_759_95) < 1e-6
    checked += 2

    # pricer.rs:915-920, 1011-1062 (forward-starting 2024-01-01, 25 steps/yr log-linear civil day)
    as_of = dt.date(2024, 1, 1)
    prem_start = dt.date(2024, 3, 20)
    end = dt.date(2029, 12, 20)
    hz = 0.02
    r_disc = 0.03
    ts = (prem_start - as_of).days / 365.0
    te = (end - as_of).days / 365.0

    def df_loglin_civil(t_a: float, t_b: float, knots: list[float]) -> float:
        raise NotImplementedError

    def integrate_25_civil(a_t: float, b_t: float, fn_mode: str, ta_orig: float = 0.0) -> float:
        grid = [a_t, b_t] + [k for k in (5.0,) if a_t < k < b_t]
        n = math.ceil((b_t - a_t) * 25.0)
        for i in range(1, n):
            tv = a_t + i * 0.04
            if a_t < tv < b_t:
                grid.append(tv)
        grid.sort()
        dedup = [grid[0]]
        for x in grid[1:]:
            if abs(x - dedup[-1]) > 1e-12:
                dedup.append(x)
        acc = 0.0
        for x, y in zip(dedup[:-1], dedup[1:]):
            dx, dy = round(x * 365.0), round(y * 365.0)
            dfx = math.exp(-r_disc * dx / 365.0)
            r_seg = (r_disc * (dy - dx) / 365.0) / (y - x)
            spx = math.exp(-hz * x)
            k = hz + r_seg
            dt_seg = y - x
            ex = math.exp(-k * dt_seg)
            if fn_mode == "prot":
                acc += spx * dfx * hz * (1.0 - ex) / k
            else:
                i0 = (1.0 - ex) / k
                i1 = (1.0 - ex * (1.0 + k * dt_seg)) / (k * k)
                tau_x = (x - a_t) * (365.0 / 360.0)
                acc += spx * dfx * hz * (tau_x * i0 + (365.0 / 360.0) * i1)
        return acc

    fwd_prot = 6_000_000.0 * integrate_25_civil(ts, te, "prot")
    rolls_f = [
        dt.date(y, m, 20) for y in range(2024, 2030) for m in (3, 6, 9, 12) if prem_start < dt.date(y, m, 20) < end
    ] + [end]
    p_s = prem_start
    fwd_ann = 0.0
    for r in rolls_f:
        pay = add_bdays(cal, r, 0)
        stop = pay if r != end else end + ONE_DAY
        ta = (p_s - as_of).days / 365.0
        tb = (stop - as_of).days / 365.0
        tp = (pay - as_of).days / 365.0
        fwd_ann += ((stop - p_s).days / 360.0) * math.exp(-hz * tb) * math.exp(-r_disc * tp)
        fwd_ann += integrate_25_civil(ta, tb, "aod", ta_orig=ta)
        p_s = stop
    fwd_prem = 10_000_000.0 * 0.006 * fwd_ann
    fwd_npv = fwd_prot - fwd_prem
    fwd_par = fwd_prot / (1_000.0 * fwd_ann)
    assert abs(fwd_prot - 593_766.303_945_168) < 1e-6
    assert abs(fwd_prem - 300_002.325_187_157_24) < 1e-2
    assert abs(fwd_npv - 293_763.978_758_010_8) < 1e-2
    assert abs(fwd_par - 118.752_340_384_311_1) < 1e-5
    assert abs((fwd_npv - 125_000.0) - 168_763.978_758_010_8) < 1e-2
    checked += 5

    # Projected schedule cash ladder & discounted total (pricer.rs:954-959, 996)
    # CdsIndex::example() has protection_leg.settlement_delay == 0.
    by_year: dict[int, float] = {}
    disc_tot = 0.0
    p_s = as_of
    accr_start = prem_start
    s0 = 1.0
    for r in rolls_f:
        pay = add_bdays(cal, r, 0)
        t0 = (p_s - as_of).days / 365.0
        t1 = (pay - as_of).days / 365.0
        s1 = math.exp(-hz * t1)
        prot_row = 6_000_000.0 * (s0 - s1)
        # midpoint_default_date -> half-away-from-zero round((0.5*(t0+t1))*365) days from as_of, settlement_delay=0
        settle_d = as_of + dt.timedelta(days=math.floor(0.5 * (t0 + t1) * 365.0 + 0.5))
        by_year[settle_d.year] = by_year.get(settle_d.year, 0.0) + prot_row
        disc_tot += prot_row * math.exp(-r_disc * ((settle_d - as_of).days / 365.0))
        yf = ((end + ONE_DAY - accr_start).days if r == end else (pay - accr_start).days) / 360.0
        prem_row = -10_000_000.0 * 0.006 * yf * 0.5 * (s0 + s1)
        by_year[pay.year] = by_year.get(pay.year, 0.0) + prem_row
        disc_tot += prem_row * math.exp(-r_disc * t1)
        p_s = pay
        accr_start = pay
        s0 = s1
    expected_ladder = [
        (2024, 69_935.600_085_267_4),
        (2025, 57_765.137_864_749_99),
        (2026, 56_156.914_897_419_13),
        (2027, 55_047.949_905_277_31),
        (2028, 54_254.408_219_723_7),
        (2029, 52_885.070_160_260_05),
    ]
    for yr, exp_amt in expected_ladder:
        assert abs(by_year[yr] - exp_amt) < 1e-6, f"ladder {yr}: {by_year[yr]} vs {exp_amt}"
    assert abs(disc_tot - 319_552.865_135_939_9) < 1e-6
    checked += 7
    return checked


def main() -> None:
    """Compute, print, and verify every CDS and CDX index oracle pin."""
    results = {}
    for label, simm, lag, seasoned in CASES:
        protection, annuity, dirty_annuity, sched_adj_annuity = integrate(simm, lag, seasoned)
        prot_usd = float(protection * 6_000_000)
        clean_pv01 = float(annuity * 1_000)
        dirty_pv01 = float(dirty_annuity * 1_000)
        clean_npv = float(protection * 6_000_000 - annuity * 100_000)
        share_5y = float(annuity * 1_000 * 1824 / 1825)
        share_10y = float(annuity * 1_000 / 1825)
        results[label] = (prot_usd, clean_pv01, dirty_pv01, clean_npv, share_5y, share_10y, float(sched_adj_annuity))
        print(f"{label}: protection leg PV (USD) = {protection * 6000000}")
        print(f"{label}: clean risky PV01 (USD per bp) = {annuity * 1000}")
        print(f"{label}: dirty risky PV01 (USD per bp) = {dirty_annuity * 1000}")
        print(f"{label}: clean NPV at 100 bp, protection buyer (USD) = {protection * 6000000 - annuity * 100000}")
        print(f"{label}: PV01 x 1824/1825 (USD per bp) = {annuity * 1000 * 1824 / 1825}")
        print(f"{label}: PV01 / 1825 (USD per bp) = {annuity * 1000 / 1825}")

    # Assert core CDS & marginable pins
    s_prot, s_cpv01, s_dpv01, s_npv, _, _, _ = results["seasoned"]
    assert abs(s_npv - 362_184.718_805_898_6) < 1e-6
    assert abs(s_cpv01 - 4_213.026_061_388_004) < 1e-9
    assert abs(s_dpv01 - 4_229.828_742_594_729) < 1e-9

    sp_prot, sp_cpv01, _, sp_npv, _, _, sp_sched = results["spot"]
    assert abs(sp_prot - 783_487.324_944_699) < 1e-8
    assert abs(sp_npv - 362_150.278_430_852_4) < 1e-8
    assert abs(sp_sched - 4.199_567_947_708_296) < 1e-10
    assert abs(sp_sched * 1e-4 - 0.000_419_956_794_770_829_6) < 1e-14
    # Full premium per bp with AoD (no rebate): add 1-day rebate back
    cal = fed_cal()
    df_rebate3 = float(
        (-hagan_log_discount(Decimal((add_bdays(cal, dt.date(2025, 1, 1), 3) - dt.date(2025, 1, 1)).days) / 365)).exp()
    )
    full_per_bp = (sp_cpv01 / 1_000.0 + df_rebate3 / 360.0) * 1e-4
    assert abs(full_per_bp - 0.000_421_614_626_013_066_7) < 1e-14

    d20_prot, _, _, d20_npv, _, _, _ = results["delay20"]
    assert abs(d20_prot - 780_705.627_360_463_8) < 1e-8
    assert abs(d20_npv - 359_374.468_925_585_1) < 1e-8

    _, simm_pv01, _, _, simm_5y, simm_10y, _ = results["simm"]
    assert abs(simm_pv01 - 4_490.447_768_978_201) < 1e-10
    assert abs(simm_5y - 4_487.987_249_652_733) < 1e-10
    assert abs(simm_10y - 2.460_519_325_467_507_3) < 1e-10

    extra_cds = verify_cds_additional_pins(cal)
    extra_cdx = verify_cds_index_pins(cal)
    total = 14 + extra_cds + extra_cdx
    print(f"[PASS] cds_oracle: {total} CDS / marginable / CDX index pins verified.")


if __name__ == "__main__":
    main()
