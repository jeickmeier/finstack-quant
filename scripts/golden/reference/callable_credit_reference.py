"""Two-factor binomial worksheet for the callable credit-risky term loan, with shared schedule and curve helpers.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.callable_credit_reference``.
The script reads no file, imports nothing from the engine and writes nothing.
``callable_credit_bond`` and ``credit_grid_reference`` import ``coupon_schedule``,
``calibrated_lattice`` and ``flat_forwards`` from this module.

Reproduces (all in finstack-quant/valuations/tests/instruments/common/test_callable_credit_baseline.rs):

- :201 and :483  ``9_860_053.533_008_205`` = "term loan, base" PV at the valuation date (USD, 1e-6)
- :211  ``(98.622_148_774_827_56, -1.193_346_438_109_448_5)`` = OAS #1 solved by bisection on ``loan_value``
- :212  ``(99.0, -14.821_080_152_522_96)`` = OAS #2 solved by bisection on ``loan_value``
- :213  ``(98.5, 3.175_626_208_560_093)`` = clean round-quote OAS solved by bisection on ``loan_value``
- :485  ``10_019_591.537_650_866`` = "term loan, call friction 0.05" PV at the valuation date (USD, 1e-6)
- :498  ``10_097_637.879_646`` = "term loan, no call" PV at the valuation date (USD, 1e-6)
- :520  ``8_825_617.752_459_338`` = "term loan, hazard 8%" PV at the valuation date (USD, 1e-6)
- :248  ``1_003_777.736_412_344_4`` = "bond schedule" deterministic PV (USD, 1e-6)

Not pinned by any test found: the settlement-date values of the friction,
no-call and stressed runs, and the "loan schedule" deterministic PV.

Model, as written in this file:

- Valuation date 2025-01-01, loan settlement 2025-01-03. Flat 4% continuously
  compounded rate and flat 3% hazard (8% in the stressed run), 40% recovery.
  These are ``discount_curve`` and ``hazard_curve`` of the test file; the
  recovery is paid continuously as ``0.4 * hazard * dt * (1 - exp(-g)) / g``
  with ``g`` the step's rate-plus-hazard exponent.
- Loan: USD 10,000,000, 6% fixed, quarterly, ACT/360 (QuantLib ``Actual360``),
  Modified Following on QuantLib ``WeekendsOnly``, effective-dated call from
  2027-01-01 onward at 102% of par plus accrued (``callable_credit_loan`` in
  the test file; ``LoanCallSchedule`` entries remain active on subsequent steps
  until superseded).
- Bond schedule (used by the deterministic line here and by the importing
  modules): 6% fixed, semiannual, 30/360 US (QuantLib ``Thirty360.USA``),
  Modified Following on QuantLib ``UnitedStates.FederalReserve``.
- Lattice: two independent binomial factors on 100 equal steps (matching the
  default ``TermLoanTreePricer`` resolution; 400-step converged diagnostic is
  also printed) from settlement to 2030-01-01 in ACT/365 time, each node
  branching up/down with probability one half. Rate at a node is the flat
  forward plus ``rate_vol * x`` plus the Ho-Lee term
  ``log(cosh(rate_vol * sqrt(dt) * dt * step)) / dt``; hazard is
  ``max(shift + hazard_vol * x, 0)`` with ``shift`` found by Newton at each
  step so that the probability-weighted default probability over the step
  equals ``1 - exp(-hazard * dt)``. Rate volatility 0.01 and hazard volatility
  0.20 are ``BASELINE_RATE_VOL`` and ``BASELINE_HAZARD_VOL`` of the test file.
- PV at the valuation date is the settlement-date value times
  ``exp(-0.04 * 2 / 365)``.
- Deterministic lines: coupons, par and a continuous 40% recovery discounted
  at the single flat rate 0.07 in ACT/365 time from 2025-01-01. The 0.07 is a
  literal here; it is the 4% rate plus the 3% hazard.
- OAS solver: bisects ``loan_value(oas).settlement_value / 1e5 - accrued * 100 - target_clean_px == 0``
  to 1e-15 decimal spread tolerance.

Produced with Python 3.14.8, numpy 2.5.1 and QuantLib 1.43 (float64 throughout).
"""

from dataclasses import dataclass
from datetime import date, timedelta
from functools import lru_cache
from itertools import pairwise
import math

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

VALUATION_DATE = date(2025, 1, 1)
SETTLEMENT_DATE = date(2025, 1, 3)
SETTLEMENT_LAG_DAYS = 2
MATURITY = date(2030, 1, 1)
CALL_DATE = date(2027, 1, 1)
COUPON_RATE = 0.06
CALL_PRICE = 1.02
FLAT_RATE = 0.04
HAZARD_RATE = 0.03
STRESSED_HAZARD_RATE = 0.08
RISKY_RATE = 0.07
RECOVERY = 0.4
RATE_VOL = 0.01
HAZARD_VOL = 0.2
LOAN_STEPS = 100
LOAN_NOTIONAL = 1e7
BOND_NOTIONAL = 1e6
CALL_FRICTION = 0.05
NEWTON_ITERATIONS = 32
NEWTON_TOLERANCE = 1e-13
SCHEDULE_MONTHS = 61
BOND_PERIOD_MONTHS = 6
LOAN_PERIOD_MONTHS = 3


@dataclass(frozen=True)
class CouponSchedule:
    """Coupon amounts per unit notional keyed by payment date, with the accrual periods behind them."""

    cash: dict[date, float]
    periods: list[tuple[date, date, date]]
    coupon_rate: float
    day_count: ql.DayCounter

    def year_fraction(self, start: date, end: date) -> float:
        """Accrual year fraction between two dates on the schedule's day count."""
        return self.day_count.yearFraction(ql_date(start), ql_date(end))

    def accrued(self, on: date) -> float:
        """Accrued coupon per unit notional on ``on``, zero on an accrual start and on or after its payment date."""
        return sum(
            self.coupon_rate * self.year_fraction(start, min(on, end))
            for start, end, payment in self.periods
            if start < on < payment
        )


@dataclass(frozen=True)
class LoanValue:
    """Loan values in USD on the USD 10,000,000 notional, with the accrued fraction at settlement."""

    pv_at_valuation: float
    settlement_value: float
    accrued_at_settlement: float


def ql_date(day: date) -> ql.Date:
    """Convert a ``datetime.date`` to a QuantLib date."""
    return ql.Date(day.day, day.month, day.year)


def coupon_schedule(bond: bool, coupon_rate: float = COUPON_RATE) -> CouponSchedule:
    """Build the five-year schedule from 2025-01-01: semiannual 30/360 US bond or quarterly ACT/360 loan."""
    calendar = ql.UnitedStates(ql.UnitedStates.FederalReserve) if bond else ql.WeekendsOnly()
    day_count = ql.Thirty360(ql.Thirty360.USA) if bond else ql.Actual360()
    step = BOND_PERIOD_MONTHS if bond else LOAN_PERIOD_MONTHS
    dates = [date(2025 + i // 12, i % 12 + 1, 1) for i in range(0, SCHEDULE_MONTHS, step)]
    periods = [
        (start, end, calendar.adjust(ql_date(end), ql.ModifiedFollowing).to_date()) for start, end in pairwise(dates)
    ]
    cash = {
        payment: coupon_rate * day_count.yearFraction(ql_date(start), ql_date(end)) for start, end, payment in periods
    }
    return CouponSchedule(cash=cash, periods=periods, coupon_rate=coupon_rate, day_count=day_count)


def binomial_positions(step: int) -> np.ndarray:
    """Net up-moves ``2 * i - step`` of the ``step + 1`` nodes at a lattice step."""
    index = np.arange(step + 1)
    return 2 * index - step


def flat_forwards(steps: int) -> tuple[float, ...]:
    """Forward rates of the flat 4% continuously compounded curve, one per lattice step."""
    return (FLAT_RATE,) * steps


@lru_cache(None)
def calibrated_lattice(
    steps: int,
    dt: float,
    rate_vol: float,
    hazard_vol: float,
    hazard: float,
    forwards: tuple[float, ...],
) -> tuple[list[np.ndarray], list[np.ndarray]]:
    """Node short rates and hazard rates per step, the hazard intercept fitted by Newton at every step.

    Args:
        steps: number of lattice steps.
        dt: step length in years.
        rate_vol: absolute short-rate volatility per square-root year.
        hazard_vol: absolute hazard-rate volatility per square-root year.
        hazard: flat hazard rate the lattice is fitted to.
        forwards: continuously compounded forward rate of the discount curve over each lattice step.

    Returns:
        The rate arrays and the hazard arrays, one of length ``step + 1`` per step.

    Raises:
        ValueError: if the Newton solve at a step does not reach the tolerance within the iteration cap.
    """
    risk = []
    haz = []
    weights = np.ones(1)
    shift = hazard
    for step in range(steps):
        x = binomial_positions(step) * math.sqrt(dt)
        # Ho-Lee rate intercept on the supplied forward curve.
        risk.append(forwards[step] + rate_vol * x + math.log(math.cosh(rate_vol * math.sqrt(dt) * dt * step)) / dt)
        # Newton solve for the hazard intercept on the weighted conditional default probability.
        raw = x * hazard_vol
        for _ in range(NEWTON_ITERATIONS):
            level = np.maximum(shift + raw, 0)
            disc = np.exp(-dt * level)
            err = (np.dot(weights, -np.expm1(-dt * level)) + math.expm1(-dt * hazard)) / dt
            if abs(err) < NEWTON_TOLERANCE:
                break
            shift -= err / np.dot(weights, disc * (level > 0))
        else:
            raise ValueError(step)
        haz.append(level)
        weights *= disc
        weights = np.convolve(weights / weights.sum(), [0.5, 0.5])
    return risk, haz


def loan_value(
    oas: float = 0,
    hazard: float = HAZARD_RATE,
    call: bool = True,
    fee: float = 0,
    rate_vol: float = RATE_VOL,
    hazard_vol: float = HAZARD_VOL,
    steps: int = LOAN_STEPS,
) -> LoanValue:
    """Value the callable term loan on the two-factor lattice.

    Args:
        oas: spread added to every node rate and to the flat carry rate, as a decimal.
        hazard: flat hazard rate the lattice is fitted to.
        call: whether the borrower's call is applied.
        fee: amount per unit notional added to the exercise threshold.
        rate_vol: absolute short-rate volatility.
        hazard_vol: absolute hazard-rate volatility.
        steps: number of lattice time steps (default 100).

    Returns:
        PV at the valuation date, value at settlement and accrued fraction at settlement.
    """
    dt = (MATURITY - SETTLEMENT_DATE).days / 365 / steps
    schedule = coupon_schedule(False)
    risk, haz = calibrated_lattice(steps, dt, rate_vol, hazard_vol, hazard, flat_forwards(steps))
    coupons = np.zeros(steps + 1)
    for payment, amount in schedule.cash.items():
        t = (payment - SETTLEMENT_DATE).days / 365
        k = math.ceil(t / dt) if payment == CALL_DATE else round(t / dt)
        coupons[k] += amount * math.exp(-(FLAT_RATE + oas) * (t - k * dt))
    v = np.full((steps + 1, steps + 1), 1 + coupons[-1])
    for step in range(steps - 1, -1, -1):
        default_exponent = haz[step][None, :] * dt
        r = (risk[step][:, None] + oas) * dt
        g = default_exponent + r
        e = np.exp(-g)
        w = np.divide(-np.expm1(-g), g, out=np.ones_like(g), where=g != 0)
        v = 0.25 * e * (v[1:, 1:] + v[1:, :-1] + v[:-1, 1:] + v[:-1, :-1]) + RECOVERY * default_exponent * w
        t = step * dt
        if call and t >= (CALL_DATE - SETTLEMENT_DATE).days / 365:
            day = SETTLEMENT_DATE + timedelta(days=round(t * 365))
            cap = (CALL_PRICE + schedule.accrued(day)) * math.exp(
                -(FLAT_RATE + oas) * ((day - SETTLEMENT_DATE).days / 365 - t)
            )
            v = np.where(v > cap + fee, cap, v)
        v += coupons[step]
    settlement_value = v.item() * LOAN_NOTIONAL
    return LoanValue(
        pv_at_valuation=settlement_value * math.exp(-FLAT_RATE * SETTLEMENT_LAG_DAYS / 365),
        settlement_value=settlement_value,
        accrued_at_settlement=schedule.accrued(SETTLEMENT_DATE),
    )


def deterministic_value(schedule: CouponSchedule) -> float:
    """PV in USD per USD 1,000,000 of coupons, par and continuous recovery at the flat risky rate 0.07."""
    maturity_years = (max(schedule.cash) - VALUATION_DATE).days / 365
    pv = (
        sum(
            amount * math.exp(-RISKY_RATE * (payment - VALUATION_DATE).days / 365)
            for payment, amount in schedule.cash.items()
        )
        + math.exp(-RISKY_RATE * maturity_years)
        + RECOVERY * HAZARD_RATE * (1 - math.exp(-RISKY_RATE * maturity_years)) / RISKY_RATE
    )
    return pv * BOND_NOTIONAL


def print_loan(label: str, value: LoanValue) -> None:
    """Print one loan run: PV at valuation, value at settlement and accrued fraction."""
    print(
        f"term loan, {label}: PV at 2025-01-01 (USD) = {value.pv_at_valuation!r}, "
        f"value at settlement 2025-01-03 (USD) = {value.settlement_value!r}, "
        f"accrued at settlement (fraction of notional) = {value.accrued_at_settlement!r}"
    )


def solve_oas(
    target_clean_px: float, lo: float = -0.02, hi: float = 0.05, steps: int = LOAN_STEPS
) -> tuple[float, LoanValue]:
    """Solve for the decimal OAS matching ``target_clean_px`` (% of par) by bisection."""
    for _ in range(100):
        mid = 0.5 * (lo + hi)
        val = loan_value(mid, steps=steps)
        clean_px = val.settlement_value / 1e5 - val.accrued_at_settlement * 100.0
        if clean_px > target_clean_px:
            lo = mid
        else:
            hi = mid
        if hi - lo < 1e-15:
            break
    oas = 0.5 * (lo + hi)
    return oas, loan_value(oas, steps=steps)


def main() -> None:
    """Print the loan runs, solved OAS quotes, and deterministic schedule benchmarks."""
    print_loan("base", loan_value())
    print_loan("base (400-step convergence check)", loan_value(steps=400))
    for target_clean_px in (98.62214877482756, 99.0, 98.5):
        oas, val = solve_oas(target_clean_px)
        clean_check = val.settlement_value / 1e5 - val.accrued_at_settlement * 100.0
        print(
            f"OAS solve (clean_px={target_clean_px!r}): oas_bp={oas * 1e4!r}, "
            f"clean_check={clean_check!r}, diff={abs(clean_check - target_clean_px):.3e}"
        )
        print_loan(f"solved OAS {oas * 1e4:.12f} bp", val)
    print_loan(f"call friction {CALL_FRICTION!r}", loan_value(fee=CALL_FRICTION))
    print_loan("no call", loan_value(call=False))
    print_loan("hazard 8%", loan_value(hazard=STRESSED_HAZARD_RATE))
    for bond in [True, False]:
        name = "bond schedule" if bond else "loan schedule"
        schedule = coupon_schedule(bond)
        for payment, amount in schedule.cash.items():
            print(f"{name}: coupon paid {payment.isoformat()} (fraction of notional) = {amount!r}")
        print(f"{name}: deterministic PV at flat 7% (USD per USD 1,000,000) = {deterministic_value(schedule)!r}")


if __name__ == "__main__":
    main()
