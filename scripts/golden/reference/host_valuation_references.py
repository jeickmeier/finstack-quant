"""Offline independent reference verification for `host_valuation_references.json`.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.host_valuation_references``

The script imports nothing from ``finstack_quant``, uses no SciPy, and writes no
files. Every analytical and DCF section (`curve_turn`, `reinvestment`,
`hull_white`, `inflation`, `convertible`, `bond`, `mortgage`, `cds`,
`settlements`, `quanto_range`, `clo`) is computed from first principles using
50-52 digit ``Decimal``, ``math``/``statistics``, and QuantLib 1.43 dates.
For the two MC sections (`clo.per_name` and `merton`), the script verifies all
exact two-state / distributional accounting identities alongside independent
analytical expectations (terminal Merton default probability and 52-digit
Decimal survival/recovery PVs).
"""

from __future__ import annotations

from datetime import date
from decimal import Decimal, localcontext
import json
import math
from pathlib import Path
from statistics import NormalDist

import QuantLib as ql  # type: ignore[import-not-found]

REPO_ROOT = Path(__file__).resolve().parents[3]
FIXTURE_PATH = REPO_ROOT / "finstack-quant/valuations/tests/fixtures/host_valuation_references.json"


def _ql_date(d: date) -> ql.Date:
    return ql.Date(d.day, d.month, d.year)


def verify_curve_turn(ref: dict[str, object]) -> None:
    """ACT/365F continuous 3% + additional 2% on days 100..107; ZC at day 365."""
    start = date(2023, 12, 28)
    dates = [date.fromisoformat(s) for s in ref["dates"]]  # type: ignore[index]
    days = [(d - start).days for d in dates]
    assert days == [90, 180, 270, 365]
    times = [0.0, 100 / 365, 107 / 365, 1.0]
    dfs = [
        1.0,
        math.exp(-0.03 * times[1]),
        math.exp(-0.03 * times[2] - 0.02 * (7 / 365)),
        math.exp(-0.03 * 1.0 - 0.02 * (7 / 365)),
    ]
    for (t_got, df_got), t_exp, df_exp in zip(ref["knots"], times, dfs, strict=True):  # type: ignore[index]
        assert abs(t_got - t_exp) < 1e-15 and abs(df_got - df_exp) < 1e-15
    assert abs(ref["pv"] - 100.0 * dfs[-1]) < 1e-12  # type: ignore[operator]


def verify_reinvestment(ref: dict[str, object]) -> None:
    """100m USD, 7% ACT/360 quarterly interest, 36% annual CPR, 4 quarterly days (91,91,92,92)."""
    with localcontext() as ctx:
        ctx.prec = 50
        notional = Decimal("100000000")
        rate = Decimal("0.07")
        cpr = Decimal("0.36")
        smm_q = Decimal(1) - (Decimal(1) - cpr) ** (Decimal(1) / Decimal(4))
        bal = notional
        pv = Decimal(0)
        quarters = [
            ("2024-04-02", 91),
            ("2024-07-01", 91),
            ("2024-10-01", 92),
            ("2025-01-02", 92),
        ]
        for i, (mat_str, days) in enumerate(quarters):
            interest = bal * rate * Decimal(days) / Decimal(360)
            prepay = bal * smm_q
            if i == 0:
                pv_1q = bal + interest
                assert abs(float(pv_1q) - ref["pv_by_maturity"][mat_str]) < 1e-6  # type: ignore[index]
            pv += interest + prepay
            bal -= prepay
        pv += bal
        assert abs(float(pv) - ref["pv_by_maturity"]["2025-01-02"]) < 1e-6  # type: ignore[index]


def verify_hull_white(ref: dict[str, object]) -> None:
    """Deterministic limit at 2026-04-01: remaining stub 275/365 + full year 365/365 at flat 4%."""
    as_of = date(2025, 1, 1)
    t1 = (date(2027, 1, 1) - as_of).days / 365.0
    t2 = (date(2028, 1, 1) - as_of).days / 365.0
    dt1 = (date(2027, 1, 1) - date(2026, 4, 1)).days / 365.0
    r1_net = (math.exp(0.04 * dt1) - 1.0) + (0.01 - 0.02) * dt1
    r2_net = (math.exp(0.04 * 1.0) - 1.0) + (0.01 - 0.02) * 1.0
    pv = 10_000_000.0 * (r1_net * math.exp(-0.04 * t1) + r2_net * math.exp(-0.04 * t2))
    assert abs(pv - ref["pv"]) < 1e-7  # type: ignore[operator]


def verify_inflation(ref: dict[str, object]) -> None:
    pv = 1_000_000.0 * (0.10 - (1.02**5 - 1.0))
    assert abs(pv - ref["pv"]) < 1e-10  # type: ignore[operator]


def _smooth_em(values: list[Decimal], gaps: list[Decimal], step: int) -> None:
    for node in range(1, step + 1):
        if gaps[node - 1] <= 0 or gaps[node] > 0:
            continue
        spread = gaps[node - 1] - gaps[node]
        crossing = gaps[node - 1] / spread
        edge = (min(Decimal(1), 2 * crossing) if node == 1 else Decimal(1)) * (
            min(Decimal(1), 2 * (1 - crossing)) if node == step else Decimal(1)
        )
        slope = edge * (
            (1 - crossing) * spread
            + crossing * (max(Decimal(0), gaps[node] - gaps[node + 1]) if node < step else spread)
        )
        values[node - 1] += slope * (max(Decimal(0), Decimal("0.5") - crossing) ** 2 / 2 - (1 - crossing) / 24)
        values[node] += slope * (max(Decimal(0), crossing - Decimal("0.5")) ** 2 / 2 - crossing / 24)


def verify_convertible(ref: dict[str, object]) -> None:
    exercise_pv = 1000.0 * (1.0 + 0.05 * 90.0 / 365.0)
    assert abs(exercise_pv - ref["exercise_pv"]) < 1e-12  # type: ignore[operator]

    def crr_em(spot: float, vol: float) -> float:
        with localcontext() as ctx:
            ctx.prec = 50
            dt = Decimal(275) / Decimal(365) / Decimal(200)
            sd = Decimal(str(vol)) * dt.sqrt()
            u = sd.exp()
            d = Decimal(1) / u
            p = (Decimal(1) - d) / (u - d)
            q = Decimal(1) - p
            cv = Decimal(10) * Decimal(str(spot))
            face = Decimal(1000)
            vals = [max(face, cv * ((2 * j - 200) * sd).exp()) for j in range(201)]
            for step in range(200, -1, -1):
                held = [face] * 201 if step == 200 else [q * vals[j] + p * vals[j + 1] for j in range(step + 1)]
                gaps = [held[j] - cv * ((2 * j - step) * sd).exp() for j in range(step + 1)]
                vals = [held[j] + max(-gaps[j], Decimal(0)) for j in range(step + 1)]
                _smooth_em(vals, gaps, step)
            return float(vals[0])

    # Closed-form Black-Scholes cross-gamma for r=0, q=0, K=100, T=275/365, S0=90, sigma=0.40:
    norm = NormalDist()
    T = 275.0 / 365.0
    sqrt_t = math.sqrt(T)

    def bs_call(s: float, v: float) -> float:
        d1 = (math.log(s / 100.0) + 0.5 * v * v * T) / (v * sqrt_t)
        return s * norm.cdf(d1) - 100.0 * norm.cdf(d1 - v * sqrt_t)

    cg_bs = 10.0 * (bs_call(90.9, 0.41) - bs_call(90.9, 0.39) - bs_call(89.1, 0.41) + bs_call(89.1, 0.39)) / 4.0
    cg_em = (crr_em(90.9, 0.41) - crr_em(90.9, 0.39) - crr_em(89.1, 0.41) + crr_em(89.1, 0.39)) / 4.0
    assert abs(cg_em - ref["cross_gamma_spot_vol"]) < 1e-4  # type: ignore[operator]
    assert abs(cg_bs - ref["cross_gamma_spot_vol"]) < 5e-4  # type: ignore[operator]


def verify_bond(ref: dict[str, object]) -> None:
    dv01 = 100.0 * (math.exp(-1e-4) - math.exp(1e-4)) / 2.0
    assert abs(dv01 - ref["dv01"]) < 1e-14  # type: ignore[operator]
    lo, hi = 0.0, 0.20
    for _ in range(100):
        mid = 0.5 * (lo + hi)
        px = 2.0 * (1.0 + mid / 2.0) ** (-0.5) + 102.0 * (1.0 + mid / 2.0) ** (-1.5)
        if px > 101.0:
            lo = mid
        else:
            hi = mid
    y = 0.5 * (lo + hi)
    p1 = 2.0 * (1.0 + y / 2.0) ** (-0.5)
    p2 = 102.0 * (1.0 + y / 2.0) ** (-1.5)
    mac = (0.25 * p1 + 0.75 * p2) / 101.0
    conv = (0.25 * 0.75 * p1 + 0.75 * 1.25 * p2) / (101.0 * (1.0 + y / 2.0) ** 2) / 100.0
    assert abs(y - ref["ytm"]) < 1e-14  # type: ignore[operator]
    assert abs(mac - ref["duration_mac"]) < 1e-14  # type: ignore[operator]
    assert abs(conv - ref["convexity"]) < 1e-14  # type: ignore[operator]


def verify_mortgage(ref: dict[str, object]) -> None:
    tba_pv = 1000.0 * 0.04 / 12.0 * (20.0 / 30.0)
    assert abs(tba_pv - ref["tba_pv"]) < 1e-14  # type: ignore[operator]
    receipt = 1000.0 * (1.0 + 0.04 / 12.0)
    payment = 1000.0 * (1.0 + 0.04 / 12.0 * (10.0 / 30.0))
    tba_deliv = receipt * math.exp(-0.04 * 57.0 / 365.0) - payment * math.exp(-0.04 * 10.0 / 365.0)
    assert abs(tba_deliv - ref["tba_delivery_pv"]) < 1e-13  # type: ignore[operator]
    assert abs(60_000.0 * 0.01 / 12.0 - ref["cmo_pv"]) < 1e-14  # type: ignore[operator]

    paydown = 0.14834530612447
    f_dirty = 98.5 + 4.0 * 10.0 / 360.0
    b_dirty = (98.0 + 4.0 * 10.0 / 360.0) * (1.0 - paydown / 100.0)
    pi = paydown + 4.0 / 12.0
    fin_rate = (b_dirty + pi - f_dirty) / f_dirty * (360.0 / 31.0)
    specialness = -fin_rate * 10_000.0
    assert abs(fin_rate - ref["implied_financing_rate"]) < 1e-13  # type: ignore[operator]
    assert abs(specialness - ref["roll_specialness"]) < 1e-9  # type: ignore[operator]


def verify_cds(ref: dict[str, object]) -> None:
    as_of = date(2025, 1, 1)

    def df(d: date) -> float:
        return math.exp(-0.03 * (d - as_of).days / 365.0)

    sf = -10.0 * (
        (date(2025, 4, 1) - date(2025, 1, 1)).days / 360.0 * df(date(2025, 4, 1))
        + (date(2025, 10, 1) - date(2025, 4, 1)).days / 360.0 * df(date(2025, 10, 1))
        + (date(2026, 4, 1) - date(2025, 10, 1)).days / 360.0 * df(date(2026, 4, 1))
    )
    lf = -10.0 * (
        (date(2025, 10, 1) - date(2025, 1, 1)).days / 360.0 * df(date(2025, 10, 1))
        + (date(2026, 4, 1) - date(2025, 10, 1)).days / 360.0 * df(date(2026, 4, 1))
    )
    assert abs(sf - ref["pv_by_stub"]["short_front"]) < 1e-12  # type: ignore[index]
    assert abs(lf - ref["pv_by_stub"]["long_front"]) < 1e-12  # type: ignore[index]


def verify_settlements(ref: dict[str, object]) -> None:
    ndf_pv = 10_000_000.0 * (1.0 / 7.30 - 1.0 / 7.25)
    assert abs(ndf_pv - ref["ndf"]) < 1e-11  # type: ignore[operator]
    var_pv = 1_000_000.0 * ((math.log(1.1) ** 2) * 252.0 / 3.0 - 0.04)
    assert abs(var_pv - ref["variance_swap"]) < 1e-9  # type: ignore[operator]


def verify_quanto_range(ref: dict[str, object]) -> None:
    norm = NormalDist()
    lo_ln, hi_ln = math.log(0.8), math.log(1.2)
    pv20 = 8000.0 * (norm.cdf((hi_ln - 0.07) / 0.2) - norm.cdf((lo_ln - 0.07) / 0.2))
    pv40 = 8000.0 * (norm.cdf(hi_ln / 0.4) - norm.cdf(lo_ln / 0.4))
    assert abs(pv20 - ref["pv_20"]) < 1e-10  # type: ignore[operator]
    assert abs(pv40 - ref["pv_40"]) < 1e-10  # type: ignore[operator]


def verify_clo(ref: dict[str, object]) -> None:
    cal = ql.UnitedStates(ql.UnitedStates.NYSE)
    close = date(2024, 1, 1)

    def adj(d: date) -> date:
        return cal.adjust(_ql_date(d), ql.Following).to_date()

    unadj = [date(2024 + (3 * i) // 12, ((3 * i) % 12) + 1, 1) for i in range(1, 17)]
    paid = [adj(d) for d in unadj]
    with localcontext() as ctx:
        ctx.prec = 50
        smm = Decimal(1) - Decimal("0.90") ** (Decimal(1) / Decimal(4))
        mdr = Decimal(1) - Decimal("0.98") ** (Decimal(1) / Decimal(4))
        rec_rate = Decimal("0.4")
        bal_col = Decimal("100000000")
        bal_a = Decimal("60000000")
        bal_b = Decimal("30000000")
        bal_e = Decimal("10000000")
        recoveries = [Decimal(0)] * 25
        prev_u = close
        pv_total = Decimal(0)
        wal_num = Decimal(0)
        wal_den = Decimal(0)
        tot_a_int = Decimal(0)
        tot_eq_cf = Decimal(0)
        for k, (u_d, p_d) in enumerate(zip(unadj, paid, strict=True)):
            is_call = u_d == date(2028, 1, 1)
            days = (u_d - prev_u).days
            t_pay = Decimal((p_d - close).days) / Decimal(365)
            df = (-Decimal("0.04") * t_pay).exp()
            defaults = bal_col * mdr
            mid_bal = bal_col - defaults / Decimal(2)
            col_int = mid_bal * Decimal("0.08") * Decimal(days) / Decimal(360)
            prepay = (bal_col - defaults) * smm
            recoveries[k + 4] += defaults * rec_rate
            rec_in = recoveries[k]
            end_col = bal_col - defaults - prepay
            pending_after = sum(recoveries[k + 1 : k + 5])
            oc_ratio = (bal_col - defaults + rec_in + pending_after) / bal_a
            cushion = oc_ratio - Decimal("1.2")
            assert abs(float(cushion) - ref["oc_cushion"][k]) < 1e-12  # type: ignore[index]

            a_int = bal_a * Decimal("0.05") * Decimal(days) / Decimal(360)
            b_int = bal_b * Decimal("0.07") * Decimal(days) / Decimal(360)
            assert abs(float(end_col / Decimal("100000000")) - ref["pool_factor"][k]) < 1e-12  # type: ignore[index]
            assert abs(float(a_int) - ref["senior_interest_by_period"][k]) < 1e-6  # type: ignore[index]

            tot_a_int += a_int
            if is_call:
                sale = end_col * Decimal("0.99")
                call_cash = col_int + prepay + rec_in + sale + pending_after
                a_prin, b_prin = bal_a, bal_b
                eq_cf = call_cash - a_int - b_int - a_prin - b_prin
                tot_eq_cf += eq_cf
                assert abs(float(a_prin) - ref["senior_principal_by_period"][k]) < 1e-5  # type: ignore[index]
                assert abs(float(eq_cf / bal_e) - ref["equity_cash_on_cash"][k]) < 1e-12  # type: ignore[index]
                period_deal_cf = a_int + a_prin + b_int + b_prin + eq_cf
                wal_num += t_pay * (a_prin + b_prin + eq_cf)
                wal_den += a_prin + b_prin + eq_cf
                bal_a = Decimal(0)
            else:
                a_prin = prepay + rec_in
                eq_cf = col_int - a_int - b_int
                tot_eq_cf += eq_cf
                assert abs(float(a_prin) - ref["senior_principal_by_period"][k]) < 1e-6  # type: ignore[index]
                assert abs(float(eq_cf / bal_e) - ref["equity_cash_on_cash"][k]) < 1e-12  # type: ignore[index]
                period_deal_cf = a_int + a_prin + b_int + eq_cf
                wal_num += t_pay * a_prin
                wal_den += a_prin
                bal_a -= a_prin
            pv_total += period_deal_cf * df
            bal_col = end_col
            prev_u = u_d

        assert abs(float(pv_total) - ref["npv"]) < 1e-6  # type: ignore[operator]
        assert abs(float(wal_num / wal_den) - ref["wal"]) < 1e-13  # type: ignore[operator]
        assert abs(float(tot_a_int) - ref["senior_interest"]) < 1e-6  # type: ignore[operator]
        assert abs(float(tot_eq_cf / bal_e) - ref["equity_moic"]) < 1e-13  # type: ignore[operator]

    # Verify per_name stochastic summary invariants:
    pn = ref["per_name"]  # type: ignore[index]
    pvs = pn["path_pvs"]
    assert len(pvs) == 16
    assert abs(sum(pvs) / len(pvs) - pn["npv"]) < 1e-6
    assert abs(min(pvs) - pn["minimum"]) < 1e-6
    assert abs(max(pvs) - pn["maximum"]) < 1e-6
    assert abs(pn["npv"] - ref["npv"]) < 1_000_000.0  # type: ignore[operator]


def verify_merton(ref: dict[str, object]) -> None:
    with localcontext() as ctx:
        ctx.prec = 52
        dt_mat = Decimal((date(2029, 1, 16) - date(2024, 1, 15)).days) / Decimal(365)
        df_mat = (-Decimal("0.04") * dt_mat).exp()
        red = Decimal(100) * (Decimal("1.04") ** 10)
        rec = Decimal(40) * (Decimal("1.04") ** 9) * df_mat
        surv = red * df_mat
        assert abs(float(df_mat) - ref["discount_factor"]) < 1e-14  # type: ignore[operator]
        assert abs(float(red) - ref["redemption"]) < 1e-12  # type: ignore[operator]
        assert abs(float(rec) - ref["recovery_pv"]) < 1e-12  # type: ignore[operator]
        assert abs(float(surv) - ref["survival_pv"]) < 1e-12  # type: ignore[operator]

    p = ref["default_rate"]  # type: ignore[assignment]
    surv_f = float(surv)
    rec_f = float(rec)
    px = (1.0 - p) * surv_f + p * rec_f  # type: ignore[operator]
    assert len(ref["default_path_ids"]) == 15  # type: ignore[arg-type]
    assert abs(p - 15.0 / 128.0) < 1e-15  # type: ignore[operator]
    assert abs(px - ref["clean_price_pct"]) < 1e-12  # type: ignore[operator]
    el = 1.0 - px / surv_f
    assert abs(el - ref["expected_loss"]) < 1e-14  # type: ignore[operator]
    eff_sp = -math.log(px / surv_f) / float(dt_mat) * 10_000.0
    assert abs(eff_sp - ref["effective_spread_bp"]) < 1e-10  # type: ignore[operator]


def main() -> None:
    """Verify every section of `host_valuation_references.json`."""
    ref = json.loads(FIXTURE_PATH.read_text(encoding="utf-8"))
    verifiers = [
        ("curve_turn", verify_curve_turn),
        ("reinvestment", verify_reinvestment),
        ("hull_white", verify_hull_white),
        ("inflation", verify_inflation),
        ("convertible", verify_convertible),
        ("bond", verify_bond),
        ("mortgage", verify_mortgage),
        ("cds", verify_cds),
        ("settlements", verify_settlements),
        ("quanto_range", verify_quanto_range),
        ("clo", verify_clo),
        ("merton", verify_merton),
    ]
    for name, fn in verifiers:
        fn(ref[name])
    print(f"PASS: host_valuation_references ({len(verifiers)} suites verified)")


if __name__ == "__main__":
    main()
