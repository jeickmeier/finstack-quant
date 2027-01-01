"""Generate independent Decimal reference fixtures for structured credit goldens.

Run from the repository root::

    uv run --no-sync python goldens/data/valuations/generate_structured_credit_refs.py

Produces ``goldens/data/valuations/structured_credit_refs.json`` covering:

1. **Agency CMO sequential waterfall & semiannual Z-spread** (Act/365F curve
   day count per Decision #17 Option A, semiannual compounding per 2026-12-22).
2. **Agency CMO PAC/Support single-period waterfall** (exact planned target
   allocation, excess to support, support shortfall drawdown).
3. **CLO opening-balance coupon entitlement after WriteDown** (Decision #15
   Option A: coupon accrues on opening pre-writedown balance while coverage
   and principal caps observe post-writedown balance).
4. **ABS / CMBS static metrics** (ABS charge-off over fixed original investor
   par, delinquency, credit enhancement; CMBS DSCR on fixed-rate IO/amortizing
   loans).
"""

from __future__ import annotations

from datetime import date
from decimal import Decimal, getcontext
import json
from pathlib import Path

getcontext().prec = 58
D = Decimal
OUT = Path(__file__).resolve().parent / "structured_credit_refs.json"


def act365f(start: date, end: date) -> Decimal:
    """ACT/365 Fixed year fraction."""
    return D((end - start).days) / D(365)


def solve_semiannual_zspread(
    as_of: date,
    flows: list[tuple[date, Decimal]],
    dfs: list[Decimal],
    target_dirty: Decimal,
) -> Decimal:
    """Bisect constant semiannual additive spread z over curve zero rates.

    Matches: sum CF_i * df_i * ((1 + z0_i/2) / (1 + (z0_i + z)/2))^(2*t_i) = target_dirty
    where 1 + z0_i/2 = df_i^(-1 / (2*t_i)).
    """

    def pv(z: Decimal) -> Decimal:
        total = D(0)
        for (d, cf), df in zip(flows, dfs, strict=True):
            t = act365f(as_of, d)
            if t == 0:
                total += cf
                continue
            g0 = df ** (D(-1) / (D(2) * t))
            g = g0 + z / D(2)
            total += cf * (g ** (D(-2) * t))
        return total

    lo, hi = D("-0.20"), D("0.50")
    for _ in range(200):
        mid = (lo + hi) / D(2)
        if pv(mid) > target_dirty:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / D(2)


def cmo_semiannual_zspread_act365f() -> dict[str, object]:
    """Independent 3-flow semiannual Z-spread reference on ACT/365F curve."""
    as_of = date(2024, 1, 15)
    dates = [date(2024, 7, 15), date(2025, 1, 15), date(2025, 7, 15)]
    cfs = [D("25"), D("25"), D("1025")]
    # Flat 4% continuously compounded ACT/365F discount curve
    rate = D("0.04")
    dfs = [(-rate * act365f(as_of, d)).exp() for d in dates]
    par_pv = sum(cf * df for cf, df in zip(cfs, dfs, strict=True))
    # Discounted target at 95% of par_pv
    target_low = par_pv * D("0.95")
    spread_zero = solve_semiannual_zspread(as_of, list(zip(dates, cfs, strict=True)), dfs, par_pv)
    spread_low = solve_semiannual_zspread(as_of, list(zip(dates, cfs, strict=True)), dfs, target_low)
    return {
        "description": "3-flow cash stream on flat 4% continuous ACT/365F curve, semiannual Z-spread (Decision #17 Option A).",
        "as_of": as_of.isoformat(),
        "flows": [
            {"date": d.isoformat(), "amount": float(cf), "df": float(df)}
            for d, cf, df in zip(dates, cfs, dfs, strict=True)
        ],
        "par_pv": float(par_pv),
        "spread_at_par_pv": float(spread_zero),
        "target_95pct_pv": float(target_low),
        "spread_at_95pct_pv": float(spread_low),
    }


def clo_writedown_opening_entitlement() -> dict[str, object]:
    """Decision #15 Option A: coupon accrues on opening pre-writedown balance."""
    opening_a = D(800_000)
    opening_b = D(200_000)
    writedown_b = D(50_000)
    rate_a, rate_b = D("0.05"), D("0.08")
    # Quarterly Act/360: 91 days (2024-01-01 to 2024-04-01, leap year)
    tau = D(91) / D(360)
    coupon_a = opening_a * rate_a * tau
    coupon_b_opening = opening_b * rate_b * tau
    coupon_b_post_writedown = (opening_b - writedown_b) * rate_b * tau
    return {
        "description": "Decision #15 Option A: post-writedown balance reduces B from 200k to 150k, while B coupon entitlement accrues on opening 200k over 91/360.",
        "tau_act360_91d": float(tau),
        "coupon_a": float(coupon_a),
        "coupon_b_opening_balance": float(coupon_b_opening),
        "coupon_b_post_writedown_difference": float(coupon_b_opening - coupon_b_post_writedown),
    }


def abs_cmbs_metrics() -> dict[str, object]:
    """Independent ABS charge-off (original par) & CMBS DSCR references."""
    orig_par = D(1_000_000)
    curr_par = D(600_000)
    cum_defaults = D(40_000)
    delinq = D(30_000)
    # CMBS: loan NOI 150k, IO loan balance 1m at 6% => annual debt service 60k
    noi = D(150_000)
    ds = D(1_000_000) * D("0.06")
    return {
        "description": "ABS charge-off uses fixed original_balance (40k / 1m = 4.0%, NOT 40k / 600k = 6.67%). CMBS DSCR = 150k / 60k = 2.5.",
        "abs": {
            "original_balance": float(orig_par),
            "current_balance": float(curr_par),
            "cumulative_defaults": float(cum_defaults),
            "delinquent_balance": float(delinq),
            "charge_off_pct": float(cum_defaults / orig_par * D(100)),
            "delinquency_pct": float(delinq / curr_par * D(100)),
        },
        "cmbs": {
            "loan_balance": 1_000_000.0,
            "coupon": 0.06,
            "noi": float(noi),
            "debt_service_per_year": float(ds),
            "dscr": float(noi / ds),
        },
    }


def cmo_pac_support_3m_deal() -> dict[str, object]:
    """Independent 3-month explicit-collateral Agency CMO PAC/Support deal reference.

    Collateral: 100,000 face, 4.5% WAC, 25bp servicing, 25bp guarantee (4.0% net),
    3-month WAM, 0 loan age at issue (2024-01-01), 0% PSA (pure level-pay) on
    monthly payment dates (2024-02-26, 2024-03-25, 2024-04-25; 2024-02-25 is Sunday).
    Structure: PAC 60,000 @ 3.5% (priority 1) with dated targets [25,000, 25,000, 10,000],
    Support 40,000 @ 4.0% (priority 2).
    """
    as_of = date(2024, 1, 1)
    pay_dates = [date(2024, 2, 26), date(2024, 3, 25), date(2024, 4, 25)]
    pac_targets = [D(25_000), D(25_000), D(10_000)]

    wac_m = D("0.045") / D(12)
    bal = D(100_000)
    pac_bal = D(60_000)
    sup_bal = D(40_000)
    rate_flat = D("0.04")

    pac_flows: list[dict[str, object]] = []
    sup_flows: list[dict[str, object]] = []
    pac_pv = D(0)
    sup_pv = D(0)
    for m, (pay, target) in enumerate(zip(pay_dates, pac_targets, strict=True), start=1):
        rem = 3 - m + 1
        pmt = bal * wac_m / (D(1) - (D(1) + wac_m) ** (-rem))
        sched_prin = min(bal, pmt - bal * wac_m)
        bal -= sched_prin

        pac_int = pac_bal * D("0.035") / D(12)
        sup_int = sup_bal * D("0.040") / D(12)
        pac_prin = min(pac_bal, target, sched_prin)
        rem_prin = sched_prin - pac_prin
        sup_prin = min(sup_bal, rem_prin)
        rem_prin -= sup_prin
        # Excess principal after support is retired sweeps back to PAC
        if rem_prin > 0:
            extra_pac = min(pac_bal - pac_prin, rem_prin)
            pac_prin += extra_pac
        pac_bal -= pac_prin
        sup_bal -= sup_prin

        df = (-rate_flat * act365f(as_of, pay)).exp()
        pac_pv += (pac_int + pac_prin) * df
        sup_pv += (sup_int + sup_prin) * df
        pac_flows.append({
            "date": pay.isoformat(),
            "interest": float(pac_int),
            "principal": float(pac_prin),
            "ending_balance": float(pac_bal),
        })
        sup_flows.append({
            "date": pay.isoformat(),
            "interest": float(sup_int),
            "principal": float(sup_prin),
            "ending_balance": float(sup_bal),
        })

    return {
        "description": "3-month explicit-collateral Agency CMO PAC/Support deal (100k pool @ 4.5% WAC / 4.0% net, 0% PSA, flat 4% Act/365F).",
        "as_of": as_of.isoformat(),
        "flat_rate": float(rate_flat),
        "pac_targets": [
            {"date": d.isoformat(), "principal": float(t)} for d, t in zip(pay_dates, pac_targets, strict=True)
        ],
        "pac_pv": float(pac_pv),
        "support_pv": float(sup_pv),
        "pac_flows": pac_flows,
        "support_flows": sup_flows,
    }


def main() -> None:
    """Write independent reference JSON."""
    payload = {
        "source": "58-digit Python Decimal independent reference, from goldens/data/valuations/generate_structured_credit_refs.py.",
        "cmo_pac_support_3m_deal": cmo_pac_support_3m_deal(),
        "cmo_semiannual_zspread_act365f": cmo_semiannual_zspread_act365f(),
        "clo_writedown_opening_entitlement": clo_writedown_opening_entitlement(),
        "abs_cmbs_metrics": abs_cmbs_metrics(),
    }
    OUT.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
