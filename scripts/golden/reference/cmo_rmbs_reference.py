"""Standalone reference script for CMO/RMBS 360-period ledgers and stochastic-tranche baseline PVs.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.cmo_rmbs_reference``

The script imports no engine code (no ``finstack_quant``) and writes no files.
It independently verifies:

1. ``finstack-quant/valuations/structured-credit/src/cmo/tests/accrual_cashflows.json``:
   360 monthly rows ``[A, B, Z, excess_interest, collateral_cash]`` for
   ``AgencyCmo::example_accrual()`` at ``as_of = 2024-01-15`` (USD 100m pool,
   4.5% WAC, 4.0% net pass-through after 25 bp servicing + 25 bp guarantee,
   100 PSA using whole elapsed months of 30.4375 days at month-end,
   sequential A 40m @ 3.5%, B 30m @ 4.0%, accrual Z 30m @ 4.0% compounded
   monthly during the accretion phase).
2. ``finstack-quant/valuations/structured-credit/tests/structured_credit/unit/mortgage_pool.in``:
   360 monthly rows ``(payment_date, interest, principal, defaults, recoveries,
   closing_par)``, 12 post-maturity recovery settlements, and principal WAL
   (ACT/365F from 2024-01-01) for a USD 10m 6% 30/360 level-pay mortgage pool
   at 150 PSA and 100 SDA with severity vector ``[0.45, 0.50, 0.55, 0.60]``,
   12-month recovery lag, and QuantLib NYSE Modified Following collection dates.
3. ``finstack-quant/valuations/tests/instruments/structured_credit/unit/stochastic_tranche_pv_tests.rs``:
   The six pinned scenario-shock baseline and -10% shocked PVs (deal, SR, EQ)
   in ``registry_scenario_shock_reaches_stochastic_details_and_measures_once``
   (USD 1m 6% 30/360 pool, 24 monthly collections on QuantLib NYSE dates,
   800k senior @ 5% ACT/360, 200k equity residual, discount curve
   ``[(0, 1.0), (5, 0.90)]`` ACT/365F).

Produced with Python 3.14 and QuantLib (no SciPy).
"""

from __future__ import annotations

import calendar
from datetime import date
import json
from pathlib import Path
import re

import QuantLib as ql  # type: ignore[import-not-found]

ROOT = Path(__file__).resolve().parents[3]
ACCRUAL_JSON = ROOT / "finstack-quant/valuations/structured-credit/src/cmo/tests/accrual_cashflows.json"
MORTGAGE_IN = ROOT / "finstack-quant/valuations/structured-credit/tests/structured_credit/unit/mortgage_pool.in"


def to_ql(d: date) -> ql.Date:
    return ql.Date(d.day, d.month, d.year)


def from_ql(d: ql.Date) -> date:
    return date(d.year(), d.month(), d.dayOfMonth())


def add_months(d: date, months: int) -> date:
    """Add calendar months clamping day to month-end."""
    total = (d.year * 12 + (d.month - 1)) + months
    yr, m0 = divmod(total, 12)
    mo = m0 + 1
    day = min(d.day, calendar.monthrange(yr, mo)[1])
    return date(yr, mo, day)


def psa_cpr(age_months: int, multiplier: float) -> float:
    """Standard PSA CPR: min(age, 30) * 0.2% * multiplier."""
    return 0.002 * min(max(age_months, 0), 30) * multiplier


def sda_cdr(age_months: int, multiplier: float) -> float:
    """Standard SDA CDR curve (peak 0.60% at month 30, ramp down to 0.03% by month 120)."""
    if age_months <= 0:
        base = 0.0
    elif age_months <= 30:
        base = 0.0002 * age_months
    elif age_months <= 60:
        base = 0.0060
    elif age_months <= 120:
        base = 0.0060 - (0.0060 - 0.0003) * (age_months - 60) / 60.0
    else:
        base = 0.0003
    return base * multiplier


def annual_to_monthly(rate: float) -> float:
    return 1.0 - (1.0 - rate) ** (1.0 / 12.0)


# ---------------------------------------------------------------------------
# 1. CMO Accrual Cashflows (accrual_cashflows.json)
# ---------------------------------------------------------------------------
def verify_accrual_cashflows() -> int:
    ledger = json.loads(ACCRUAL_JSON.read_text())
    assert len(ledger) == 360

    issue_date = date(2024, 1, 1)
    wac = 0.045
    pass_through = 0.040
    r_m = wac / 12.0
    collat_bal = 100_000_000.0
    bal_a, bal_b, bal_z = 40_000_000.0, 30_000_000.0, 30_000_000.0
    c_a, c_b, c_z = 0.035, 0.04, 0.04

    max_err = 0.0
    for idx, row in enumerate(ledger):
        period_start = add_months(issue_date, idx)
        yr, mo = period_start.year, period_start.month
        period_end = date(yr, mo, calendar.monthrange(yr, mo)[1])
        # Age in whole elapsed months of 30.4375 days at period_end, floored at 1
        elapsed_days = (period_end - issue_date).days
        age_months = max(int(elapsed_days / 30.4375), 1)
        smm = annual_to_monthly(psa_cpr(age_months, 1.0))

        rem = 360 - idx
        if rem <= 1:
            sched_prin = collat_bal
        else:
            pmt = collat_bal * r_m / (1.0 - (1.0 + r_m) ** (-rem))
            sched_prin = min(pmt - collat_bal * r_m, collat_bal)
        post_sched = max(collat_bal - sched_prin, 0.0)
        prepay = post_sched * smm
        collat_int = collat_bal * pass_through / 12.0
        collat_cash = sched_prin + prepay + collat_int
        collat_bal = max(post_sched - prepay, 0.0)

        # Waterfall (monthly 1/12)
        accretion_phase = (bal_a > 1e-12) or (bal_b > 1e-12)
        int_a = bal_a * c_a / 12.0
        int_b = bal_b * c_b / 12.0
        int_z = bal_z * c_z / 12.0
        avail_int = collat_int - int_a - int_b
        if accretion_phase:
            # Z capitalizes interest, redirecting cash from avail_int to principal!
            z_acc = min(int_z, avail_int)
            avail_int -= z_acc
            bal_z += z_acc
            prin_pool = sched_prin + prepay + z_acc
            cash_z = 0.0
        else:
            z_paid = min(int_z, avail_int)
            avail_int -= z_paid
            prin_pool = sched_prin + prepay
            cash_z = z_paid

        prin_a = min(bal_a, prin_pool)
        bal_a -= prin_a
        prin_pool -= prin_a
        prin_b = min(bal_b, prin_pool)
        bal_b -= prin_b
        prin_pool -= prin_b
        prin_z = min(bal_z, prin_pool)
        bal_z -= prin_z

        cash_a = int_a + prin_a
        cash_b = int_b + prin_b
        if accretion_phase:
            cash_z += prin_z  # 0 until A & B retire
        else:
            cash_z += prin_z
        excess_int = avail_int

        computed = [cash_a, cash_b, cash_z, excess_int, collat_cash]
        for c_val, r_val in zip(computed, row):
            err = abs(c_val - r_val)
            max_err = max(max_err, err)
            if err >= 1e-5:
                raise AssertionError(f"accrual_cashflows row {idx}: {computed} vs {row} (err={err})")

    print(f"[PASS] accrual_cashflows.json: 360 rows x 5 cols verified, max_err={max_err:.3e}")
    return 360 * 5


# ---------------------------------------------------------------------------
# 2. Mortgage Pool 360-Month Amortization Ledger (mortgage_pool.in)
# ---------------------------------------------------------------------------
def parse_mortgage_pool_in() -> tuple[list[tuple], list[tuple], float]:
    text = MORTGAGE_IN.read_text()
    row_re = re.compile(r"\(d\((\d+),\s*(\d+),\s*(\d+)\),\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^)]+)\)")
    settle_re = re.compile(r"\(d\((\d+),\s*(\d+),\s*(\d+)\),\s*([^)]+)\)")
    ledger = []
    settlements = []
    in_settlements = False
    for line in text.splitlines():
        if "Recovery settlements" in line:
            in_settlements = True
            continue
        if not in_settlements:
            m = row_re.search(line)
            if m:
                y, mo, dy = int(m.group(1)), int(m.group(2)), int(m.group(3))
                vals = [float(m.group(i)) for i in range(4, 9)]
                ledger.append((date(y, mo, dy), *vals))
        else:
            m = settle_re.search(line)
            if m:
                y, mo, dy = int(m.group(1)), int(m.group(2)), int(m.group(3))
                settlements.append((date(y, mo, dy), float(m.group(4))))
    wal_m = re.search(r"Principal WAL \(years\)\.\n\s*([0-9.]+)", text)
    assert wal_m is not None
    return ledger, settlements, float(wal_m.group(1))


def verify_mortgage_pool() -> int:
    ledger, settlements, expected_wal = parse_mortgage_pool_in()
    assert len(ledger) == 360
    assert len(settlements) == 12

    nyse = ql.UnitedStates(ql.UnitedStates.NYSE)
    close = date(2024, 1, 1)
    bal = 10_000_000.0
    rate = 0.06
    r_m = rate / 12.0
    sev_vec = [0.45, 0.50, 0.55, 0.60]
    pending_claims: list[tuple[date, float]] = []

    collection_dates = [from_ql(nyse.adjust(to_ql(add_months(close, m)), ql.ModifiedFollowing)) for m in range(1, 361)]

    max_row_err = 0.0
    principal_weights = 0.0
    principal_total = 0.0

    for idx in range(360):
        month = idx + 1
        pay_date = collection_dates[idx]
        # 100 SDA on opening par
        mdr = annual_to_monthly(sda_cdr(month, 1.0))
        defaults = bal * mdr
        # Half-period interest on defaults, full period on remaining balance (30/360 = 1/12)
        interest = (bal - 0.5 * defaults) * r_m
        rem_bal = bal - defaults

        # Revalue remaining annuity at par over remaining months
        rem_months = 360 - idx
        if rem_months <= 1:
            sched_prin = rem_bal
        else:
            pmt = rem_bal * r_m / (1.0 - (1.0 + r_m) ** (-rem_months))
            sched_prin = min(pmt - rem_bal * r_m, rem_bal)
        post_sched = max(rem_bal - sched_prin, 0.0)
        smm = annual_to_monthly(psa_cpr(month, 1.5))
        prepay = post_sched * smm
        principal = sched_prin + prepay
        closing_par = max(post_sched - prepay, 0.0)

        # Schedule recovery 12 calendar months after collection date
        sev = sev_vec[min(idx, len(sev_vec) - 1)]
        rec_amt = defaults * (1.0 - sev)
        mat_date = from_ql(nyse.adjust(to_ql(add_months(pay_date, 12)), ql.ModifiedFollowing))
        pending_claims.append((mat_date, rec_amt))

        # Collect recoveries whose maturity <= pay_date
        rec_collected = sum(amt for d_mat, amt in pending_claims if d_mat <= pay_date)
        pending_claims = [(d_mat, amt) for d_mat, amt in pending_claims if d_mat > pay_date]

        bal = closing_par
        t_wal = (pay_date - close).days / 365.0
        principal_weights += t_wal * principal
        principal_total += principal

        exp_date, exp_int, exp_prin, exp_def, exp_rec, exp_bal = ledger[idx]
        assert pay_date == exp_date, f"row {idx}: {pay_date} vs {exp_date}"
        for a, b in [
            (interest, exp_int),
            (principal, exp_prin),
            (defaults, exp_def),
            (rec_collected, exp_rec),
            (closing_par, exp_bal),
        ]:
            err = abs(a - b)
            max_row_err = max(max_row_err, err)
            if err >= 1e-7:
                raise AssertionError(f"mortgage_pool row {idx} {pay_date}: {a} vs {b} (err={err})")

    # Terminal 12 settlements (each outstanding claim settles at its own maturity date)
    assert len(pending_claims) == len(settlements)
    max_settle_err = 0.0
    for k, ((p_date, amt), (exp_d, exp_amt)) in enumerate(zip(pending_claims, settlements)):
        assert p_date == exp_d, f"settlement {k}: {p_date} vs {exp_d}"
        err = abs(amt - exp_amt)
        max_settle_err = max(max_settle_err, err)
        if err >= 1e-9:
            raise AssertionError(f"settlement {k} {p_date}: {amt} vs {exp_amt}")

    wal = principal_weights / principal_total
    wal_err = abs(wal - expected_wal)
    if wal_err >= 1e-12:
        raise AssertionError(f"WAL {wal} vs {expected_wal}")

    print(
        f"[PASS] mortgage_pool.in: 360 rows + 12 settlements + WAL verified "
        f"(row_err={max_row_err:.3e}, settle_err={max_settle_err:.3e}, wal_err={wal_err:.3e})"
    )
    return 360 * 5 + 12 + 1


# ---------------------------------------------------------------------------
# 3. Stochastic Tranche Scenario-Shock Baseline PVs (stochastic_tranche_pv_tests.rs)
# ---------------------------------------------------------------------------
def verify_stochastic_tranche_pv_pins() -> int:
    nyse = ql.UnitedStates(ql.UnitedStates.NYSE)
    as_of = date(2024, 1, 1)
    notional = 1_000_000.0
    sr_notional = 800_000.0
    pool_coupon = 0.06
    sr_coupon = 0.05

    # Discount curve [(0, 1.0), (5, 0.90)] ACT/365F (flat forward -> 0.90 ** (t/5))
    def df(d: date) -> float:
        t = (d - as_of).days / 365.0
        return 0.90 ** (t / 5.0)

    sr_pv = 0.0
    eq_pv = 0.0
    for m in range(1, 25):
        prev_unadj = add_months(as_of, m - 1)
        curr_unadj = add_months(as_of, m)
        pay_date = from_ql(nyse.adjust(to_ql(curr_unadj), ql.ModifiedFollowing))
        d_factor = df(pay_date)
        pool_int = notional * pool_coupon / 12.0  # 30/360 monthly = 5000.0
        # Senior earns 5% ACT/360 on unadjusted monthly accrual dates, paid on NYSE Modified Following
        sr_int = sr_notional * sr_coupon * ((curr_unadj - prev_unadj).days / 360.0)
        pool_prin = notional if m == 24 else 0.0
        sr_prin = sr_notional if m == 24 else 0.0
        eq_prin = (notional - sr_notional) if m == 24 else 0.0
        sr_cf = sr_int + sr_prin
        eq_cf = (pool_int - sr_int) + eq_prin
        sr_pv += sr_cf * d_factor
        eq_pv += eq_cf * d_factor

    deal_pv = sr_pv + eq_pv
    pins = [
        ("base_deal_pv", deal_pv, 1_076_018.841_828_336_7),
        ("shocked_deal_pv", 0.90 * deal_pv, 968_416.957_645_503_1),
        ("base_sr_pv", sr_pv, 846_356.056_198_355_7),
        ("shocked_sr_pv", 0.90 * sr_pv, 761_720.450_578_520_2),
        ("base_eq_pv", eq_pv, 229_662.785_629_981_05),
        ("shocked_eq_pv", 0.90 * eq_pv, 206_696.507_066_982_94),
    ]
    max_err = 0.0
    for label, computed, pinned in pins:
        err = abs(computed - pinned)
        max_err = max(max_err, err)
        if err >= 1e-8:
            raise AssertionError(f"{label}: {computed} vs {pinned} (err={err})")
    print(f"[PASS] stochastic_tranche_pv_tests.rs: 6 PV pins verified, max_err={max_err:.3e}")
    return len(pins)


def main() -> None:
    total = 0
    total += verify_accrual_cashflows()
    total += verify_mortgage_pool()
    total += verify_stochastic_tranche_pv_pins()
    print(f"ALL CMO/RMBS AND STOCHASTIC-TRANCHE PINS VERIFIED: {total} entries passed.")


if __name__ == "__main__":
    main()
