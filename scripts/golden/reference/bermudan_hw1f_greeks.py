"""Independent Hull-White 1F Bermudan swaption Greeks & exercise-time reference.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.bermudan_hw1f_greeks``

The script reads no file, imports nothing from ``finstack_quant``, and writes
nothing. It computes independent benchmarks for the three Bermudan HW1F Greek
tests in ``finstack-quant/valuations/tests/valuations/production_audit.rs``:

1. ``b8_cached_hw_risk_rebuilds_the_active_grid`` (:4-86):
   ``a = 0.12, sigma = 0.025``, flat 3% continuous ACT/365F discount curve,
   10NC2 co-terminal Bermudan payer swaption (2027-01-17 to 2037-01-17, first
   exercise 2029-01-17, semi-annual 30/360 fixed vs quarterly ACT/360 float).
2. ``m11_hw_greeks_use_the_active_parameters_and_tree_grid`` (:946-991):
   same instrument and parameters (``a = 0.12, sigma = 0.025``).
3. ``bermudan_hw_sigma_vega_uses_absolute_bump`` (:997-1035):
   same instrument with ``a = 0.05, sigma = 0.008``.

Methodology:
- ``delta`` (USD per unit parallel continuous rate) and ``hw_sigma_vega`` (USD
  per 0.01 absolute sigma) come from QuantLib's ``FdHullWhiteSwaptionEngine``
  on a converged ``200 x 200`` PDE grid (cross-checked against ``400 x 400``).
- ``expected_exercise_time`` (years, conditional on exercise) comes from an
  independent 400-step Hull-White trinomial tree using closed-form HW1F
  zero-coupon bond pricing at each exercise date.

Produced with Python 3.14, NumPy, and QuantLib (no SciPy).
"""

from __future__ import annotations

from datetime import date
from math import exp, sqrt

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

AS_OF = date(2025, 1, 1)
QL_AS_OF = ql.Date(1, 1, 2025)
DC_CURVE = ql.Actual365Fixed()
CAL = ql.WeekendsOnly()
NOTIONAL = 10_000_000.0
STRIKE = 0.03


def ql_fd_price(
    r: float, a: float, sigma: float, tgrid: int = 200, xgrid: int = 200, eval_date: ql.Date = QL_AS_OF
) -> float:
    ql.Settings.instance().evaluationDate = eval_date
    ts = ql.YieldTermStructureHandle(ql.FlatForward(eval_date, r, DC_CURVE))
    fixed_sched = ql.Schedule(
        ql.Date(17, 1, 2027),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Semiannual),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Forward,
        False,
    )
    float_sched = ql.Schedule(
        ql.Date(17, 1, 2027),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Quarterly),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Forward,
        False,
    )
    ex_sched = ql.Schedule(
        ql.Date(17, 1, 2029),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Semiannual),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )
    ex_dates = [d for d in ex_sched if d < ql.Date(17, 1, 2037)]
    ibor = ql.IborIndex(
        "USD-3M",
        ql.Period("3M"),
        0,
        ql.USDCurrency(),
        CAL,
        ql.ModifiedFollowing,
        False,
        ql.Actual360(),
        ts,
    )
    swap = ql.VanillaSwap(
        ql.VanillaSwap.Payer,
        NOTIONAL,
        fixed_sched,
        STRIKE,
        ql.Thirty360(ql.Thirty360.USA),
        float_sched,
        ibor,
        0.0,
        ql.Actual360(),
    )
    swaption = ql.Swaption(swap, ql.BermudanExercise(ex_dates))
    model = ql.HullWhite(ts, a, sigma)
    swaption.setPricingEngine(ql.FdHullWhiteSwaptionEngine(model, tgrid, xgrid))
    return float(swaption.NPV())


def ql_fd_greeks(a: float, sigma: float, tgrid: int = 200, xgrid: int = 200) -> dict[str, float]:
    h_r = 1e-4
    h_s = 1e-4
    pv = ql_fd_price(0.03, a, sigma, tgrid, xgrid)
    delta = (ql_fd_price(0.03 + h_r, a, sigma, tgrid, xgrid) - ql_fd_price(0.03 - h_r, a, sigma, tgrid, xgrid)) / (
        2.0 * h_r
    )
    vega = (
        0.01
        * (ql_fd_price(0.03, a, sigma + h_s, tgrid, xgrid) - ql_fd_price(0.03, a, sigma - h_s, tgrid, xgrid))
        / (2.0 * h_s)
    )
    return {"pv": pv, "delta": delta, "hw_sigma_vega": vega}


def hw_tree_expected_exercise_time(
    steps: int = 400, r0: float = 0.03, a: float = 0.12, sigma: float = 0.025
) -> dict[str, float]:
    ex_sched = ql.Schedule(
        ql.Date(17, 1, 2029),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Semiannual),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )
    ex_dates = [d.to_date() for d in ex_sched if d.to_date() < date(2037, 1, 17)]
    ex_times = [(d - AS_OF).days / 365.0 for d in ex_dates]

    fixed_sched = ql.Schedule(
        ql.Date(17, 1, 2027),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Semiannual),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Forward,
        False,
    )
    fixed_pays = [d.to_date() for d in fixed_sched]
    dc30 = ql.Thirty360(ql.Thirty360.USA)
    fixed_flows = [
        (
            d2,
            NOTIONAL
            * STRIKE
            * dc30.yearFraction(ql.Date(d1.day, d1.month, d1.year), ql.Date(d2.day, d2.month, d2.year)),
        )
        for d1, d2 in zip(fixed_pays[:-1], fixed_pays[1:])
    ]

    def swap_val(t_ex: float, r_nodes: np.ndarray, ex_date: date) -> np.ndarray:
        def zcb(T: float) -> np.ndarray:
            if t_ex >= T:
                return np.ones_like(r_nodes)
            b = (1.0 - np.exp(-a * (T - t_ex))) / a
            ln_a = -r0 * (T - t_ex) + b * r0 - (sigma * sigma / (4.0 * a)) * (1.0 - exp(-2.0 * a * t_ex)) * b * b
            return np.exp(ln_a - b * r_nodes)

        fix_pv = sum(amt * zcb((d - AS_OF).days / 365.0) for d, amt in fixed_flows if d > ex_date)
        flt_pv = NOTIONAL * (1.0 - zcb((date(2037, 1, 17) - AS_OF).days / 365.0))
        return flt_pv - fix_pv

    t_max = ex_times[-1]
    dt = t_max / steps
    ex_map = {round(t / dt): (d, t) for d, t in zip(ex_dates, ex_times)}
    dx = sigma * sqrt(3.0 * dt)
    js = np.arange(-steps, steps + 1)
    v = np.zeros(2 * steps + 1)
    exercise_decisions = {}

    for k in range(steps, -1, -1):
        t = k * dt
        if k < steps:
            alpha = r0 + (sigma**2 / (2.0 * a * a)) * (1.0 - exp(-a * t)) ** 2
            r_nodes = alpha + js * dx
            m1 = js * dx * exp(-a * dt)
            m2 = (sigma**2 / (2.0 * a)) * (1.0 - exp(-2.0 * a * dt))
            c = np.clip(np.round(m1 / dx).astype(int), -steps + 1, steps - 1)
            eps = m1 - c * dx
            pu = 0.5 * ((m2 + eps**2) / dx**2 + eps / dx)
            pd = 0.5 * ((m2 + eps**2) / dx**2 - eps / dx)
            pm = 1.0 - pu - pd
            idx = c + steps
            v = np.exp(-r_nodes * dt) * (pu * v[idx + 1] + pm * v[idx] + pd * v[idx - 1])
        if k in ex_map:
            ex_d, ex_t = ex_map[k]
            alpha = r0 + (sigma**2 / (2.0 * a * a)) * (1.0 - exp(-a * ex_t)) ** 2
            r_nodes = alpha + js * dx
            intrinsic = np.maximum(swap_val(ex_t, r_nodes, ex_d), 0.0)
            do_ex = (intrinsic > v) & (intrinsic > 0.0)
            exercise_decisions[k] = do_ex
            v = np.where(do_ex, intrinsic, v)

    p_state = np.zeros(2 * steps + 1)
    p_state[steps] = 1.0
    tot_ex_p = 0.0
    tot_ex_t = 0.0
    for k in range(steps + 1):
        if k in ex_map:
            do_ex = exercise_decisions[k]
            p_ex = float(np.sum(p_state[do_ex]))
            tot_ex_p += p_ex
            tot_ex_t += p_ex * ex_map[k][1]
            p_state = np.where(do_ex, 0.0, p_state)
        if k < steps:
            m1 = js * dx * exp(-a * dt)
            m2 = (sigma**2 / (2.0 * a)) * (1.0 - exp(-2.0 * a * dt))
            c = np.clip(np.round(m1 / dx).astype(int), -steps + 1, steps - 1)
            eps = m1 - c * dx
            pu = 0.5 * ((m2 + eps**2) / dx**2 + eps / dx)
            pd = 0.5 * ((m2 + eps**2) / dx**2 - eps / dx)
            pm = 1.0 - pu - pd
            nxt = np.zeros_like(p_state)
            idx = c + steps
            np.add.at(nxt, idx + 1, p_state * pu)
            np.add.at(nxt, idx, p_state * pm)
            np.add.at(nxt, idx - 1, p_state * pd)
            p_state = nxt

    return {"tree_pv": float(v[steps]), "expected_exercise_time": tot_ex_t / tot_ex_p, "exercise_prob": tot_ex_p}


def main() -> None:
    g1_200 = ql_fd_greeks(0.12, 0.025, 200, 200)
    g1_400 = ql_fd_greeks(0.12, 0.025, 400, 400)
    g2_200 = ql_fd_greeks(0.05, 0.008, 200, 200)
    g2_400 = ql_fd_greeks(0.05, 0.008, 400, 400)
    tree_400 = hw_tree_expected_exercise_time(400, 0.03, 0.12, 0.025)
    print(f"QL FD 200x200 (a=0.12, sigma=0.025): {g1_200}")
    print(f"QL FD 400x400 (a=0.12, sigma=0.025): {g1_400}")
    print(f"HW 400-step tree (a=0.12, sigma=0.025): {tree_400}")
    print(f"QL FD 200x200 (a=0.05, sigma=0.008): {g2_200}")
    print(f"QL FD 400x400 (a=0.05, sigma=0.008): {g2_400}")

    # Independent QuantLib FD (400x800, 10bp smooth FD for gamma) for swaption/metric_reuse.rs
    mr_eval = ql.Date(15, 1, 2027)
    dr_smooth = 0.001
    for sigma in (0.01, 0.015):
        p0 = ql_fd_price(0.035, 0.03, sigma, 400, 800, mr_eval)
        pp = ql_fd_price(0.035 + dr_smooth, 0.03, sigma, 400, 800, mr_eval)
        pm = ql_fd_price(0.035 - dr_smooth, 0.03, sigma, 400, 800, mr_eval)
        delta = (pp - pm) / (2.0 * dr_smooth)
        gamma = (pp - 2.0 * p0 + pm) / (dr_smooth * dr_smooth)
        print(
            f"metric_reuse QL FD 400x800 (2027-01-15, a=0.03, sigma={sigma}): "
            f"pv={p0:.6f}, delta={delta:.2f}, dv01={delta * 1e-4:.4f}, gamma={gamma:.6e}"
        )


if __name__ == "__main__":
    main()
