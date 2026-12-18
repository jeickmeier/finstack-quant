"""Independent analytical & Ho-Lee payment-measure reference for FRN reset timing tests.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.frn_resets_reference``

The script reads no file, imports nothing from ``finstack_quant``, and writes
nothing. It computes the deterministic and stochastic Ho-Lee payment-measure
coupons, principal, continuous recovery, and 20,000-path antithetic Monte Carlo
standard-error upper bounds for both FRNs in:
``finstack-quant/valuations/tests/instruments/common/test_callable_floating_resets.rs``:

1. ``frn_pv_reflects_term_sofr_payment_timing`` (:203):
   5Y quarterly USD-SOFR-3M + 200 bp FRN (2025-01-01 -> 2030-01-01, USD 1,000,000,
   zero reset lag -> 20 payments precede T+2 index maturities by 1-6 days):
   - flat-rate PV = ``1_008_088.630_029_46`` (coupons ``252_999.554_127_34``,
     principal ``704_417.850_226_69``, recovery ``50_671.225_675_42``)
   - volatile-rate PV at sigma = 1.2% = ``1_008_099.847_789_81`` (+11.217_760_35
     convexity adjustment via ``exp(sigma^2 * t_fix * t_idx * (t_end - t_pay))``).
2. ``frn_pv_invariant_to_rate_vol_without_correlation`` (:220):
   6M quarterly USD-SOFR-3M + 200 bp FRN (2025-01-01 -> 2025-07-01, standard
   2-day reset lag, first coupon fixed at 4% on 2024-12-30, second coupon paid
   on index maturity 2025-07-01):
   - PV = ``1_001_038.775_273_66`` (coupons ``29_306.953_548_83``,
     principal ``965_883.233_116_18``, recovery ``5_848.588_608_66``).

Produced with Python 3.14, NumPy, and QuantLib (no SciPy).
"""

from __future__ import annotations

from datetime import date
from math import exp

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

AS_OF = date(2025, 1, 1)
NOTIONAL = 1_000_000.0
DISC_RATE = 0.04
HAZARD_RATE = 0.03
RECOVERY = 0.40
SPREAD = 0.02
RATE_VOL = 0.012
HAZARD_VOL = 0.02


def adj(cal: ql.Calendar, d: date) -> date:
    return cal.adjust(ql.Date(d.day, d.month, d.year), ql.ModifiedFollowing).to_date()


def add_bdays(cal: ql.Calendar, d: date, n: int) -> date:
    return cal.advance(ql.Date(d.day, d.month, d.year), n, ql.Days).to_date()


def price_5y_frn() -> dict[str, float]:
    fed = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    sofr = ql.UnitedStates(ql.UnitedStates.SOFR)
    dates = [date(2025 + i // 12, i % 12 + 1, 1) for i in range(0, 61, 3)]
    coup_det = 0.0
    coup_vol = 0.0
    for s_un, e_un in zip(dates[:-1], dates[1:]):
        acc = (e_un - s_un).days / 360.0
        pay = adj(fed, e_un)
        fix = add_bdays(sofr, s_un, 0)
        idx_start = add_bdays(sofr, fix, 2)
        idx_end = sofr.advance(
            ql.Date(idx_start.day, idx_start.month, idx_start.year),
            3,
            ql.Months,
            ql.ModifiedFollowing,
        ).to_date()
        t_idx_365 = (idx_end - idx_start).days / 365.0
        t_idx_360 = (idx_end - idx_start).days / 360.0
        t_fix = (fix - AS_OF).days / 365.0
        t_pay = (pay - AS_OF).days / 365.0
        t_end = (idx_end - AS_OF).days / 365.0
        df = exp(-DISC_RATE * t_pay)
        sp = exp(-HAZARD_RATE * t_pay)
        growth = exp(DISC_RATE * t_idx_365)
        tilt = exp(RATE_VOL * RATE_VOL * t_fix * t_idx_365 * (t_end - t_pay))
        r_det = (growth - 1.0) / t_idx_360
        r_vol = (growth * tilt - 1.0) / t_idx_360
        coup_det += NOTIONAL * (r_det + SPREAD) * acc * df * sp
        coup_vol += NOTIONAL * (r_vol + SPREAD) * acc * df * sp

    final_pay = adj(fed, dates[-1])
    t_mat = (final_pay - AS_OF).days / 365.0
    principal = NOTIONAL * exp(-(DISC_RATE + HAZARD_RATE) * t_mat)
    recovery = (
        NOTIONAL * RECOVERY * HAZARD_RATE / (DISC_RATE + HAZARD_RATE) * (1.0 - exp(-(DISC_RATE + HAZARD_RATE) * t_mat))
    )
    return {
        "coupons_det": coup_det,
        "coupons_vol": coup_vol,
        "convexity_add": coup_vol - coup_det,
        "principal": principal,
        "recovery": recovery,
        "total_det": coup_det + principal + recovery,
        "total_vol": coup_vol + principal + recovery,
    }


def price_6m_frn() -> dict[str, float]:
    fed = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    sofr = ql.UnitedStates(ql.UnitedStates.SOFR)
    dates = [date(2025, 1, 1), date(2025, 4, 1), date(2025, 7, 1)]
    coupons = 0.0
    for idx, (s_un, e_un) in enumerate(zip(dates[:-1], dates[1:])):
        s = s_un if idx == 0 else adj(fed, s_un)
        e = adj(fed, e_un)
        acc = (e - s).days / 360.0
        if idx == 0:
            r_det = 0.04
        else:
            idx_start = s
            idx_end = sofr.advance(
                ql.Date(idx_start.day, idx_start.month, idx_start.year),
                3,
                ql.Months,
                ql.ModifiedFollowing,
            ).to_date()
            t_idx_365 = (idx_end - idx_start).days / 365.0
            t_idx_360 = (idx_end - idx_start).days / 360.0
            r_det = (exp(DISC_RATE * t_idx_365) - 1.0) / t_idx_360
        t_pay = (e - AS_OF).days / 365.0
        coupons += NOTIONAL * (r_det + SPREAD) * acc * exp(-(DISC_RATE + HAZARD_RATE) * t_pay)

    t_mat = (dates[-1] - AS_OF).days / 365.0
    principal = NOTIONAL * exp(-(DISC_RATE + HAZARD_RATE) * t_mat)
    recovery = (
        NOTIONAL * RECOVERY * HAZARD_RATE / (DISC_RATE + HAZARD_RATE) * (1.0 - exp(-(DISC_RATE + HAZARD_RATE) * t_mat))
    )
    return {
        "coupons": coupons,
        "principal": principal,
        "recovery": recovery,
        "total": coupons + principal + recovery,
    }


def estimate_antithetic_se(years: float, sigma_r: float, sigma_h: float, n_pairs: int = 10_000) -> float:
    """Offline 20,000-path antithetic SE estimate for bounding MC sampling error."""
    rng = np.random.default_rng(12345)
    dt = 0.25
    steps = round(years / dt)
    zr = rng.standard_normal((n_pairs, steps))
    zh = rng.standard_normal((n_pairs, steps))
    pvs = []
    for sign in (1.0, -1.0):
        r = DISC_RATE + sigma_r * np.cumsum(sign * zr * np.sqrt(dt), axis=1)
        h = np.maximum(HAZARD_RATE + sigma_h * np.cumsum(sign * zh * np.sqrt(dt), axis=1), 0.0)
        df = np.exp(-np.cumsum((r + h) * dt, axis=1))
        coup = np.sum((r + SPREAD) * dt * df, axis=1)
        princ = df[:, -1]
        rec = RECOVERY * np.sum(h * dt * df, axis=1)
        pvs.append(NOTIONAL * (coup + princ + rec))
    pair_avg = 0.5 * (pvs[0] + pvs[1])
    return float(np.std(pair_avg, ddof=1) / np.sqrt(n_pairs))


def main() -> None:
    r5 = price_5y_frn()
    r6 = price_6m_frn()
    print(f"5Y FRN: {r5}")
    print(f"6M FRN: {r6}")
    for years in (5.0, 0.5):
        for sr, sh in ((RATE_VOL, 0.0), (0.0, HAZARD_VOL), (RATE_VOL, HAZARD_VOL)):
            se = estimate_antithetic_se(years, sr, sh)
            print(f"Antithetic SE (T={years}y, sigma_r={sr}, sigma_h={sh}): {se:.4f} USD")


if __name__ == "__main__":
    main()
