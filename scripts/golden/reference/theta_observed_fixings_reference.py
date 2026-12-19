"""Independent reference values for theta_observed_fixings.rs (autocallable & cliquet).

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.theta_observed_fixings_reference``

The script reads no file, imports nothing from ``finstack_quant``, and writes
nothing. It computes:

1. ``autocallable_theta_records_strike_level_and_fixing_inside_the_roll``:
   - Valuation date ``2024-03-28``, rolled date ``2024-03-29``.
   - ``Autocallable::example`` with ``initial_level = None`` (strike-set at
     SPOT=100), observation/payment dates ``[2024-03-29, 2024-06-28,
     2024-09-30, 2024-12-31]``, autocall barriers ``1.0``, coupon barriers
     ``0.7``, coupons ``0.02``, ``FinalPayoffType::Participation(1.0)``,
     notional USD 100,000, flat 20% vol, 1% div yield, Hagan-West monotone
     convex discount curve ``[(0,1),(1,0.97),(2,0.94),(5,0.86)]``.
   - Converged 2,000,000-path independent antithetic GBM reference PV (and
     100,000-path default MC standard-error estimate). Since SPOT=100 meets the
     100% autocall barrier on ``2024-03-29``, rolled PV is 0 and ``theta = -pv``.
2. ``cliquet_theta_records_the_held_spot_for_a_reset_on_the_valuation_date``:
   - Valuation date ``2024-03-29``, rolled date ``2024-03-30``.
   - ``CliquetOption::example`` with ``initial_level = 95.0``, ``local_cap = 0.05``,
     ``local_floor = 0.0``, ``global_cap = 0.20``, ``global_floor = 0.0``.
     Because ``initial_return = min(max(100/95 - 1, 0), 0.05) = 0.05`` and three
     remaining periods each cap at ``0.05``, total return <= ``0.20 = global_cap``
     and ``>= 0.0 = global_floor``, so global caps/floors never bind and the
     PV and 1-day Theta have an exact closed-form Black-Scholes call-spread sum.

Produced with Python 3.14 and NumPy (no SciPy).
"""

from __future__ import annotations

from datetime import date
from math import exp, log, sqrt
from statistics import NormalDist

import numpy as np

from scripts.golden.reference.hw1f_exercise_control import integrated_adjustment

N = NormalDist()

KT = np.array([0.0, 1.0, 2.0, 5.0])
KD = np.array([1.0, 0.97, 0.94, 0.86])
IV = np.diff(KT)
SF = -np.diff(np.log(KD)) / IV
F1 = (IV[1] * SF[0] + IV[0] * SF[1]) / (IV[0] + IV[1])
F2 = (IV[2] * SF[1] + IV[1] * SF[2]) / (IV[1] + IV[2])
NF = np.array([1.5 * SF[0] - 0.5 * F1, F1, F2, 1.5 * SF[2] - 0.5 * F2])


def hw_df(t: float) -> float:
    if t <= 0.0:
        return 1.0
    j = min(len(IV) - 1, int(np.searchsorted(KT, t, "right") - 1))
    x = (t - KT[j]) / IV[j]
    return float(KD[j] * exp(-IV[j] * (SF[j] * x + integrated_adjustment(x, NF[j] - SF[j], NF[j + 1] - SF[j]))))


def bs_call_undisc(k: float, fwd: float, vol: float, dt: float) -> float:
    d1 = (log(fwd / k) + 0.5 * vol * vol * dt) / (vol * sqrt(dt))
    d2 = d1 - vol * sqrt(dt)
    return fwd * N.cdf(d1) - k * N.cdf(d2)


def cliquet_closed_form() -> dict[str, float]:
    d0 = date(2024, 3, 29)
    d1 = date(2024, 3, 30)
    dates = [date(2024, 3, 29), date(2024, 6, 28), date(2024, 9, 30), date(2024, 12, 31)]

    def pv_at(as_of: date, shift_days: int) -> float:
        # Curves condition forward by shift_days/365 when rolled.
        t_shift = shift_days / 365.0
        base_df = hw_df(t_shift)

        def cond_df(t: float) -> float:
            return hw_df(t_shift + t) / base_df

        df_exp = cond_df((dates[-1] - as_of).days / 365.0)
        expected_ret = 0.05
        prev = as_of
        for nxt in dates[1:]:
            ta = (prev - as_of).days / 365.0
            tb = (nxt - as_of).days / 365.0
            dt = tb - ta
            fwd = (cond_df(ta) / cond_df(tb)) * exp(-0.01 * dt)
            expected_ret += bs_call_undisc(1.0, fwd, 0.20, dt) - bs_call_undisc(1.05, fwd, 0.20, dt)
            prev = nxt
        return 100_000.0 * df_exp * expected_ret

    pv0 = pv_at(d0, 0)
    pv1 = pv_at(d1, 1)

    # Estimate 100k-path (50k antithetic pair) SE for Cliquet at 2024-03-30:
    rng = np.random.default_rng(7)
    n_pairs = 50_000
    t_shift = 1.0 / 365.0
    base_df = hw_df(t_shift)
    dts = [(dates[i] - (d1 if i == 1 else dates[i - 1])).days / 365.0 for i in range(1, 4)]
    dfs = [hw_df(t_shift + (dates[i] - d1).days / 365.0) / base_df for i in range(4)]
    z = rng.standard_normal((n_pairs, 3))
    pvs = []
    for sign in (1.0, -1.0):
        tot = np.full(n_pairs, 0.05)
        for k, dt in enumerate(dts):
            r_dt = log(dfs[k] / dfs[k + 1])
            ret = np.exp((r_dt - 0.01 * dt - 0.5 * 0.04 * dt) + 0.20 * sqrt(dt) * sign * z[:, k]) - 1.0
            tot += np.clip(ret, 0.0, 0.05)
        pvs.append(100_000.0 * dfs[-1] * tot)
    se_100k = float(np.std(0.5 * (pvs[0] + pvs[1]), ddof=1) / sqrt(n_pairs))
    return {"pv_as_of": pv0, "pv_rolled": pv1, "theta": pv1 - pv0, "se_100k": se_100k}


def autocallable_reference(n_pairs: int = 1_000_000) -> dict[str, float]:
    as_of = date(2024, 3, 28)
    obs_dates = [date(2024, 3, 29), date(2024, 6, 28), date(2024, 9, 30), date(2024, 12, 31)]
    ts = [(d - as_of).days / 365.0 for d in obs_dates]
    dfs = [hw_df(t) for t in ts]
    dts = [ts[0]] + [ts[i] - ts[i - 1] for i in range(1, len(ts))]
    drifts = []
    for i, dt in enumerate(dts):
        df_prev = 1.0 if i == 0 else dfs[i - 1]
        r_dt = log(df_prev / dfs[i])
        drifts.append(r_dt - 0.01 * dt - 0.5 * 0.04 * dt)

    rng = np.random.default_rng(42)
    z = rng.standard_normal((n_pairs, 4))
    pvs = []
    for sign in (1.0, -1.0):
        log_s = np.zeros(n_pairs)
        alive = np.ones(n_pairs, dtype=bool)
        pv = np.zeros(n_pairs)
        for i in range(4):
            log_s = log_s + drifts[i] + 0.20 * sqrt(dts[i]) * sign * z[:, i]
            s_ratio = np.exp(log_s)
            coup_hit = alive & (s_ratio >= 0.7)
            pv[coup_hit] += 100_000.0 * 0.02 * dfs[i]
            call_hit = alive & (s_ratio >= 1.0)
            pv[call_hit] += 100_000.0 * dfs[i]
            alive[call_hit] = False
        # Uncalled paths at expiry: FinalPayoffType::Participation(1.0) with s_ratio < 1.0 pays 1.0
        s_final = np.exp(log_s)
        pv[alive] += 100_000.0 * (1.0 + np.maximum(np.minimum(s_final[alive], 1.5) - 1.0, 0.0)) * dfs[-1]
        pvs.append(pv)

    pair_avg = 0.5 * (pvs[0] + pvs[1])
    mean_pv = float(np.mean(pair_avg))
    se_converged = float(np.std(pair_avg, ddof=1) / sqrt(n_pairs))
    se_100k = se_converged * sqrt(n_pairs / 50_000)
    return {"pv_2024_03_28": mean_pv, "theta": -mean_pv, "se_converged": se_converged, "se_100k": se_100k}


def main() -> None:
    auto = autocallable_reference()
    cliq = cliquet_closed_form()
    print(f"Autocallable: {auto}")
    print(f"Cliquet: {cliq}")


if __name__ == "__main__":
    main()
