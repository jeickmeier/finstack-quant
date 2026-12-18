"""Independent offline reference values for all 8 non-bond Linear BreakevenTarget variants.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.breakeven_targets_reference``

The script reads no file, imports nothing from ``finstack_quant``, and writes
nothing. Each target uses a self-contained real instrument whose ``CarryTotal``
(1-day ``Theta`` unless otherwise noted), sensitivity metric, and linear
breakeven ``-CarryTotal / sensitivity`` are derived analytically / numerically
from first principles:

1. ``Price`` (``delta``): 1Y European ATM call on EquityOption (S=100, K=100,
   r=4%, q=0%, sigma=20%, qty=100, Act/365F, 2025-01-15 -> 2026-01-15).
2. ``Fx`` (``fx01``): EUR/USD FxForward::example (receive 1M EUR, pay 1.12M USD
   on 2025-06-15, as_of=2025-01-15, spot=1.10, r_usd=4%, r_eur=2%, Act/365F).
3. ``VolIndex`` (``delta_vol``): VolatilityIndexFuture::example (4.651162790697675
   contracts, 1000 multiplier, settled 2025-03-19, static curve anchor =>
   CarryTotal=0.0, delta_vol=4651.162790697675, breakeven=0.0).
4. ``BaseCorrelation`` (``correlation01``): 5Y 3-7% mezzanine CdsTranche on
   as_of=2025-01-01 (USD-OIS [0.95, 0.80, 0.60], CDX.NA.IG.42 [1%, 1.5%, 2%,
   2.5%], base correlation [25%, 30%, 34%, 40%, 50%], 256-pt GL).
5. ``Wacc`` (``dcf::wacc01``): DiscountedCashFlow::example (valuation_date
   2025-01-01, ACT/365.25, WACC=10%, g=2%, mid-year receipts; static
   valuation_date => CarryTotal=0.0, wacc01 central 1bp FD, breakeven=0.0).
6. ``DiscountRate`` (``real_estate::discount_rate01``): RealEstateAsset::example
   (as_of=2025-01-01, 5 annual 100k NOI flows 2026..2030, terminal cap 5.5%,
   discount rate 8%, ACT/365F, 1-day roll to 2025-01-02).
7. ``Nav`` (``nav01``): PrivateMarketsFund (ReturnOfCapital waterfall, past
   5M contribution 2024-01-15, future 4M distribution 2027-01-01 discounted on
   flat 4% USD-OIS ACT/365F, as_of=2025-01-15, 1-day roll).
8. ``BasketMark`` (``basket_mark_shock``): 1-constituent Basket holding the
   5Y 5% plain_bond (USD 100 face, flat 4% USD-OIS, as_of=2025-01-15, 3M
   theta period before the first coupon, notional=1.0).

Produced with Python 3.14, NumPy, and QuantLib (no SciPy).
"""

from __future__ import annotations

from datetime import date, timedelta
from math import comb, exp, log, sqrt
from statistics import NormalDist

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

from scripts.golden.reference.tranche_fixtures_reference import (
    act360,
    act365f,
    base_corr_interp,
    discount_factor,
    generate_imm_schedule,
    gl_normal,
    hazard_survival,
    smooth_correlation_boundary_single,
    within_period_default_fraction,
)

NORMAL = NormalDist()


def bs_call_price_delta(
    spot: float, strike: float, rate: float, div: float, vol: float, t: float
) -> tuple[float, float]:
    d1 = (log(spot / strike) + (rate - div + 0.5 * vol * vol) * t) / (vol * sqrt(t))
    d2 = d1 - vol * sqrt(t)
    price = spot * exp(-div * t) * NORMAL.cdf(d1) - strike * exp(-rate * t) * NORMAL.cdf(d2)
    delta = exp(-div * t) * NORMAL.cdf(d1)
    return price, delta


def ref_price_target() -> dict[str, float]:
    as_of = date(2025, 1, 15)
    rolled = date(2025, 1, 16)
    expiry = date(2026, 1, 15)
    t0 = (expiry - as_of).days / 365.0
    t1 = (expiry - rolled).days / 365.0
    qty = 100.0
    p0, d0 = bs_call_price_delta(100.0, 100.0, 0.04, 0.0, 0.20, t0)
    p1, _ = bs_call_price_delta(100.0, 100.0, 0.04, 0.0, 0.20, t1)
    carry = qty * (p1 - p0)
    delta = qty * d0
    return {"pv": qty * p0, "carry": carry, "sens": delta, "breakeven": -carry / delta}


def ref_fx_target() -> dict[str, float]:
    as_of = date(2025, 1, 15)
    rolled = date(2025, 1, 16)
    maturity = date(2025, 6, 15)
    notional_eur = 1_000_000.0
    contract_rate = 1.12
    spot = 1.10
    r_usd, r_eur = 0.04, 0.02

    def pv_at(d: date, fx_spot: float) -> float:
        t = (maturity - d).days / 365.0
        return notional_eur * (fx_spot * exp(-r_eur * t) - contract_rate * exp(-r_usd * t))

    pv0 = pv_at(as_of, spot)
    carry = pv_at(rolled, spot) - pv0
    fx01 = 0.5 * (pv_at(as_of, spot * 1.01) - pv_at(as_of, spot * 0.99))
    return {"pv": pv0, "carry": carry, "sens": fx01, "breakeven": -carry / fx01}


def ref_vol_index_target() -> dict[str, float]:
    contracts = 4.651162790697675
    multiplier = 1_000.0
    delta_vol = contracts * multiplier
    return {"carry": 0.0, "sens": delta_vol, "breakeven": 0.0}


def ref_base_correlation_target() -> dict[str, float]:
    as_of = date(2025, 1, 1)
    rolled = date(2025, 1, 2)
    maturity = date(2030, 1, 1)
    disc_curve = {"knot_points": [[0.0, 1.0], [1.0, 0.95], [5.0, 0.80], [10.0, 0.60]], "interp_style": "log_linear"}
    haz_knots = [[1.0, 0.01], [3.0, 0.015], [5.0, 0.02], [10.0, 0.025]]
    bc_pts = [3.0, 7.0, 10.0, 15.0, 30.0]
    bc_corrs = [0.25, 0.30, 0.34, 0.40, 0.50]
    gl_x, gl_w = gl_normal(256, 10.0)
    wknd = ql.WeekendsOnly()

    def hom_cap(n: int, pd: float, rho: float, unit_amt: float, eff_k: float) -> float:
        if pd <= 0.0:
            return 0.0
        th = NORMAL.inv_cdf(pd)
        sr, s1m = sqrt(rho), sqrt(1.0 - rho)
        cond = np.array([NORMAL.cdf((th - sr * z) / s1m) for z in gl_x])
        total = 0.0
        for k in range(1, n + 1):
            loss = min(k * unit_amt / n, eff_k)
            pk = comb(n, k) * float(gl_w @ (cond**k * (1.0 - cond) ** (n - k)))
            total += pk * loss
        return total

    def price_tranche(val_date: date, bc_shift: float = 0.0) -> float:
        periods = generate_imm_schedule(val_date, maturity, wknd)
        rho_a = smooth_correlation_boundary_single(base_corr_interp(bc_pts, [c + bc_shift for c in bc_corrs], 3.0))
        rho_d = smooth_correlation_boundary_single(base_corr_interp(bc_pts, [c + bc_shift for c in bc_corrs], 7.0))
        el_c, wd_c = [], []
        base_surv_val = hazard_survival(haz_knots, act365f(as_of, val_date))
        base_df_val = discount_factor(disc_curve, as_of, val_date)
        for _, acce, _ in periods:
            surv = hazard_survival(haz_knots, act365f(as_of, acce)) / base_surv_val
            pd = 1.0 - surv
            la = hom_cap(125, pd, rho_a, 0.6, 0.03)
            ra = hom_cap(125, pd, rho_a, 0.4, 0.97)
            ld = hom_cap(125, pd, rho_d, 0.6, 0.07)
            rd = hom_cap(125, pd, rho_d, 0.4, 0.93)
            el_c.append((ld - la) / 0.04)
            wd_c.append((ra - rd) / 0.04)
        pv = pel = pwd = 0.0
        for i, (accs, acce, pay) in enumerate(periods):
            el_i, wd_i = el_c[i], wd_c[i]
            del_i, dwd_i = max(el_i - pel, 0.0), max(wd_i - pwd, 0.0)
            out = 1e7 * max(1.0 - pel - pwd, 0.0)
            yf = act360(accs, acce)
            ps = min(max(accs, val_date), acce)
            rem = act360(ps, acce)
            s0 = 1.0 if ps <= val_date else hazard_survival(haz_knots, act365f(as_of, ps)) / base_surv_val
            s1 = hazard_survival(haz_knots, act365f(as_of, acce)) / base_surv_val
            df_f = within_period_default_fraction(s0, s1)
            aod = (1.0 - df_f) * rem * 1e7 * (del_i + dwd_i)
            pv += 0.05 * max(yf * out - aod, 0.0) * (discount_factor(disc_curve, as_of, pay) / base_df_val)
            if del_i > 0.0:
                pdays = max((acce - ps).days, 0)
                t_def = ps + timedelta(days=round(pdays * df_f))
                pv -= del_i * 1e7 * (discount_factor(disc_curve, as_of, t_def) / base_df_val)
            pel, pwd = el_i, wd_i
        return pv

    pv0 = price_tranche(as_of, 0.0)
    carry = price_tranche(rolled, 0.0) - pv0
    corr01 = 0.5 * (price_tranche(as_of, 0.01) - price_tranche(as_of, -0.01))
    return {"pv": pv0, "carry": carry, "sens": corr01, "breakeven": -carry / corr01}


def ref_wacc_target() -> dict[str, float]:
    val_date = date(2025, 1, 1)
    starts = [date(2025, 1, 1), date(2026, 1, 1), date(2027, 1, 1), date(2028, 1, 1), date(2029, 1, 1)]
    ends = [date(2026, 1, 1), date(2027, 1, 1), date(2028, 1, 1), date(2029, 1, 1), date(2030, 1, 1)]
    fcfs = [5_000_000.0, 5_750_000.0, 6_500_000.0, 7_250_000.0, 8_000_000.0]

    def pv(wacc: float) -> float:
        explicit = sum(
            fcf / (1.0 + wacc) ** ((0.5 * ((s - val_date).days + (e - val_date).days)) / 365.25)
            for s, e, fcf in zip(starts, ends, fcfs)
        )
        tv = 8_000_000.0 * 1.02 / (wacc - 0.02)
        pv_tv = tv / (1.0 + wacc) ** ((date(2030, 1, 1) - val_date).days / 365.25)
        return explicit + pv_tv - 15_000_000.0

    wacc01 = 0.5 * (pv(0.1001) - pv(0.0999))
    return {"pv": pv(0.10), "carry": 0.0, "sens": wacc01, "breakeven": 0.0}


def ref_discount_rate_target() -> dict[str, float]:
    as_of = date(2025, 1, 1)
    rolled = date(2025, 1, 2)
    nois = [(date(2025 + y, 1, 1), 100_000.0) for y in range(1, 6)]
    term = (date(2030, 1, 1), 100_000.0 / 0.055)

    def pv(val_date: date, rate: float) -> float:
        total = sum(amt / (1.0 + rate) ** ((d - val_date).days / 365.0) for d, amt in nois)
        total += term[1] / (1.0 + rate) ** ((term[0] - val_date).days / 365.0)
        return total

    pv0 = pv(as_of, 0.08)
    carry = pv(rolled, 0.08) - pv0
    rate01 = 0.5 * (pv(as_of, 0.0801) - pv(as_of, 0.0799))
    return {"pv": pv0, "carry": carry, "sens": rate01, "breakeven": -carry / rate01}


def ref_nav_target() -> dict[str, float]:
    as_of = date(2025, 1, 15)
    rolled = date(2025, 1, 16)
    dist_date = date(2027, 1, 1)
    dist_amt = 4_000_000.0
    rate = 0.04

    def pv(d: date, scale: float = 1.0) -> float:
        return dist_amt * scale * exp(-rate * (dist_date - d).days / 365.0)

    pv0 = pv(as_of, 1.0)
    carry = pv(rolled, 1.0) - pv0
    nav01 = 0.5 * (pv(as_of, 1.01) - pv(as_of, 0.99))
    return {"pv": pv0, "carry": carry, "sens": nav01, "breakeven": -carry / nav01}


def ref_basket_mark_target() -> dict[str, float]:
    # plain_bond in breakeven.rs: USD 100, 5% semiannual 30/360, USNY calendar,
    # 2025-01-15 -> 2030-01-15, flat 4% continuous ACT/365F, 3M theta horizon.
    as_of = date(2025, 1, 15)
    rolled = date(2025, 4, 15)
    fed = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    coupons = []
    for k in range(1, 11):
        yr = 2025 + (1 + 6 * k - 1) // 12
        mo = (1 + 6 * k - 1) % 12 + 1
        unadj = date(yr, mo, 15)
        pay = fed.adjust(ql.Date(unadj.day, unadj.month, unadj.year), ql.ModifiedFollowing).to_date()
        coupons.append((pay, 2.5))
    coupons[-1] = (coupons[-1][0], coupons[-1][1] + 100.0)

    def pv_at(d: date) -> float:
        return sum(amt * exp(-0.04 * (pay - d).days / 365.0) for pay, amt in coupons if pay > d)

    pv0 = pv_at(as_of)
    cash_in_period = sum(amt for pay, amt in coupons if as_of < pay <= rolled)
    carry = (pv_at(rolled) - pv0) + cash_in_period
    shock = 0.01 * pv0
    return {"pv": pv0, "carry": carry, "sens": shock, "breakeven": -carry / shock}


def main() -> None:
    for name, fn in [
        ("Price (EquityOption)", ref_price_target),
        ("Fx (FxForward)", ref_fx_target),
        ("VolIndex (VolatilityIndexFuture)", ref_vol_index_target),
        ("BaseCorrelation (CdsTranche)", ref_base_correlation_target),
        ("Wacc (DiscountedCashFlow)", ref_wacc_target),
        ("DiscountRate (RealEstateAsset)", ref_discount_rate_target),
        ("Nav (PrivateMarketsFund)", ref_nav_target),
        ("BasketMark (Basket)", ref_basket_mark_target),
    ]:
        print(f"{name}: {fn()}")


if __name__ == "__main__":
    main()
