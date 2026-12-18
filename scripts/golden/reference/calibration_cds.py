"""Offline reference values for the credit and global calibration benchmark preflight checks.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.calibration_cds``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. ``calibration_credit_risk`` and
``calibration_tranche`` import the curve and CDS functions defined here.

Reproduces:

- ``finstack-quant/calibration/src/lib.rs:22`` and
  ``finstack-quant/calibration/tests/calibration/reference_envelopes.rs:192``:
  the 35-day discount factor 0.9949202818482888 (tolerance 1e-8).
- ``finstack-quant/calibration/benches/credit_calibration.rs:135-182``:
  survival probabilities of the base five-quote CDS curve, of the curve with
  every quote 1 bp higher and of the five curves with one quote 1 bp higher
  (literals carry 12 decimals).
- ``credit_calibration.rs:415-419`` (quotes times eight), ``:426-430``
  (100 bp running with upfront) and ``:437-441`` (long tenors).
- ``finstack-quant/calibration/benches/global_calibration.rs:269-284`` and
  ``:302-309``: discount factors of the 16-quote curve (12 decimals; the test
  tolerance on the swap pillars is 1e-5), and ``:319-324`` the six survival
  probabilities fitted on it.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

Conventions, all hard-coded:

- Discount curve: QuantLib's US SOFR calendar, spot two business days after
  the base date, deposits simple ACT/360 from spot, annual par swaps on
  ACT/360 with modified-following accrual ends and payment two business days
  later. Each swap adds one knot at its last payment day. Knots are
  interpolated on actual days, log-linearly in the discount factor for the
  2026-05-08 curve and linearly in it for the 2025-01-02 curve, and
  extrapolated with the last segment's slope.
- CDS: quarterly coupon dates on the 20th of March, June, September and
  December, adjusted with QuantLib's US settlement calendar, ACT/360 with the
  last period one day longer, 40% recovery, cash settlement three business
  days after the base date. Default is integrated day by day at the geometric
  mean of the day's two discount factors, with accrued premium to the default
  day. The hazard rate is piecewise constant between quote maturities on
  ACT/365F and flat after the last one.
- Root finding: QuantLib ``Brent`` with accuracy 1e-13, started at the
  midpoint of the bracket: discount factors in [0.1, 1], hazard rates in
  [0.00001, 1].

Choices that are not read from a market convention and are reported as found
in the worksheet: the hazard curve for the 2025-01-02 case discounts on only
nine of that curve's seventeen knots (days 0, 32, 90 and the six swap knots
from day 371 to day 2,197), linearly in the discount factor and extrapolated
on the last segment's slope to day 5,556; and the hazard array is padded 500
days past the last maturity.
"""

from collections.abc import Callable, Sequence

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

US_SETTLEMENT = ql.UnitedStates(ql.UnitedStates.Settlement)
WEEKENDS_ONLY = ql.WeekendsOnly()
BASE_DATE = ql.Date(1, 1, 2025)
SOLVER_ACCURACY = 1e-13
LOSS_GIVEN_DEFAULT = 0.6
HAZARD_PADDING_DAYS = 500
ISSUER_BASE = ql.Date(8, 5, 2026)
GLOBAL_BASE = ql.Date(2, 1, 2025)
ISSUER_SPREADS_BP = (80.0, 110.0, 130.0, 145.0, 155.0)
UPFRONT_FRACTIONS = (0.005, 0.008, 0.011, 0.014, 0.017)
GLOBAL_SPREADS_BP = (80, 120, 150, 170, 190, 210)
CASE_LABELS = {
    "upfront": "100 bp running with upfront",
    "distressed": "quotes times eight",
    "long": "long tenors",
    "parallel": "all quotes up 1 bp",
}

DiscountFunction = Callable[..., np.ndarray]
LegFunction = Callable[[np.ndarray], tuple[float, float]]


def root(function: Callable[[float], float], low: float, high: float) -> float:
    """Root of ``function`` in [``low``, ``high``] by QuantLib Brent, started at the midpoint."""
    return ql.Brent().solve(function, SOLVER_ACCURACY, (low + high) / 2, low, high)


def interpolation(nodes: Sequence[tuple[float, float]], linear: bool = True) -> DiscountFunction:
    """Discount function of day count through ``nodes``; linear or log-linear in the factor."""
    days = np.array([day for day, _ in nodes])
    values = np.array([value for _, value in nodes])
    values = values if linear else np.log(values)

    def discount(day: float) -> np.ndarray:
        """Discount factor at ``day``, extrapolated on the last segment's slope."""
        result = np.interp(day, days, values) + np.maximum(day - days[-1], 0) * (values[-1] - values[-2]) / (
            days[-1] - days[-2]
        )
        return result if linear else np.exp(result)

    return discount


def swap_knot(
    knots: list[tuple[int, float]],
    periods: list[tuple[int, int, int]],
    rate: float,
    linear: bool,
) -> tuple[int, float]:
    """Knot at the swap's last payment day that prices the par swap at zero."""
    pay_day = periods[-1][2]

    def target(value: float) -> float:
        """Swap value per unit notional with the trial factor at the last payment day."""
        discount = interpolation([*knots, (pay_day, value)], linear)
        return sum(
            discount(paid) * (discount(start) / discount(end) - 1 - rate * (end - start) / 360)
            for start, end, paid in periods
        )

    return pay_day, root(target, 0.1, 1.0)


def par_curve(base: ql.Date, linear: bool = False, sixteen_quotes: bool = False) -> list[tuple[int, float]]:
    """Discount knots (days from ``base``, factor) bootstrapped from deposits and annual par swaps."""
    calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
    start = calendar.advance(base, 2, ql.Days)
    if sixteen_quotes:
        deposits = [(32, 0.045), (90, 0.0455), (180, 0.046), (270, 0.0462)]
        swap_rates = [0.0475, 0.0485, 0.049, 0.0492, 0.0493, 0.0494, 0.0495, 0.0495, 0.0496, 0.0496, 0.0497, 0.0498]
        swap_years = [*range(1, 11), 12, 15]
    else:
        deposits = [(35, 0.0525), (96, 0.052)]
        swap_rates = [0.051, 0.049, 0.045, 0.041]
        swap_years = [1, 2, 5, 10]
    spot_days = start - base
    first_day, first_rate = deposits[0]
    if linear:
        spot = (1 + (first_day - spot_days) * first_rate / 360) / (1 + first_day * first_rate / 360)
    else:
        spot = (1 + (first_day - spot_days) * first_rate / 360) ** (-spot_days / (first_day - spot_days))
    knots = [(0, 1.0)] + [(day, spot / (1 + (day - spot_days) * rate / 360)) for day, rate in deposits]
    for years, rate in zip(swap_years, swap_rates, strict=True):
        periods = []
        accrual_start = start
        for year in range(1, years + 1):
            accrual_end = calendar.advance(start, year, ql.Years, ql.ModifiedFollowing)
            payment = calendar.advance(accrual_end, 2, ql.Days)
            periods.append((accrual_start - base, accrual_end - base, payment - base))
            accrual_start = accrual_end
        knots.append(swap_knot(knots, periods, rate, linear))
    return knots


def schedule(
    base: ql.Date, maturity_days: int, start: int | None = None
) -> tuple[int, float, np.ndarray, list[tuple[int, int, float]]]:
    """Premium schedule of a CDS maturing ``maturity_days`` after ``base``.

    Returns the cash-settlement day, the accrued rebate year fraction, the
    accrued year fraction for default on each day, and per coupon the last
    protected day index, the payment day and the accrual year fraction.
    ``start`` overrides the accrual start day (days from ``base``).
    """
    last = base + maturity_days
    roll = ql.Date(20, 12, base.year() - 1)
    while roll + ql.Period(3, ql.Months) <= base + 1:
        roll = roll + ql.Period(3, ql.Months)
    spot = US_SETTLEMENT.advance(base, 3, ql.Days) - base
    start = US_SETTLEMENT.adjust(roll) - base if start is None else start
    accrued = np.zeros(maturity_days)
    coupons = []
    rebate = (1 - start) / 360
    while roll < last:
        roll = roll + ql.Period(3, ql.Months)
        pay = US_SETTLEMENT.adjust(min(roll, last)) - base
        end = pay if roll < last else maturity_days + 1
        accrued[max(start - 1, 0) : end - 1] = (np.arange(max(start, 1), end) - start + 1) / 360
        coupons.append((end - 1, pay, (end - start) / 360))
        start = end
    return (spot, rebate, accrued, coupons)


def cds_legs(base: ql.Date, maturity_days: int, discount: DiscountFunction, start: int | None = None) -> LegFunction:
    """Function of the daily hazard array returning (protection leg, risky annuity) per unit notional."""
    spot, rebate, accrued, coupons = schedule(base, maturity_days, start)
    factors = discount(np.arange(maturity_days + 1))
    midpoint_factors = np.sqrt(factors[1:] * factors[:-1])
    coupon_values = np.array([discount(pay) * fraction for _, pay, fraction in coupons])
    coupon_index = np.array([index for index, _, _ in coupons])

    def legs(hazard: np.ndarray) -> tuple[float, float]:
        """Protection leg and risky annuity for the daily hazard array ``hazard``."""
        survival_curve = np.exp(-np.cumsum(hazard[:maturity_days]) / 365)
        default_mass = (np.r_[1.0, survival_curve[:-1]] - survival_curve) * midpoint_factors
        annuity = coupon_values @ survival_curve[coupon_index - 1] + default_mass @ accrued - discount(spot) * rebate
        protection = LOSS_GIVEN_DEFAULT * default_mass.sum()
        return protection, annuity

    return legs


def solve_segment(
    hazard: np.ndarray, legs: LegFunction, first_day: int, last_day: int, quote_bp: float, settle: float
) -> None:
    """Set ``hazard`` on days [``first_day``, ``last_day``) so the CDS reprices its quote."""

    def error(value: float) -> float:
        """Protection less premium less upfront with the trial hazard on the segment."""
        hazard[first_day:last_day] = value
        protection, annuity = legs(hazard)
        return protection - annuity * quote_bp * 1e-4 - settle

    hazard[first_day:last_day] = root(error, 0.00001, 1.0)


def calibrate(
    base: ql.Date,
    nodes: Sequence[int],
    discount: DiscountFunction,
    quotes_bp: Sequence[float],
    upfront: Sequence[float] | None = None,
) -> np.ndarray:
    """Daily hazard array (annual rate, ACT/365F) fitted to par spreads in bp at maturities ``nodes`` in days."""
    hazard = np.zeros(nodes[-1] + HAZARD_PADDING_DAYS)
    first_day = 0
    for index, (maturity_days, quote_bp) in enumerate(zip(nodes, quotes_bp, strict=True)):
        legs = cds_legs(base, maturity_days, discount)
        settle = upfront[index] * discount(US_SETTLEMENT.advance(base, 3, ql.Days) - base) if upfront else 0.0
        solve_segment(hazard, legs, first_day, maturity_days, quote_bp, settle)
        first_day = maturity_days
    hazard[first_day:] = hazard[first_day - 1]
    return hazard


def survival(hazard: np.ndarray, days: Sequence[int]) -> np.ndarray:
    """Survival probability to each day count in ``days``."""
    return np.exp(-np.cumsum(hazard)[np.array(days) - 1] / 365)


def print_curve(label: str, knots: list[tuple[int, float]]) -> None:
    """Print one discount knot per line."""
    for day, factor in knots:
        print(f"{label}, discount factor at day {day}: {float(factor)!r}")


def print_survival(label: str, days: Sequence[int], probabilities: np.ndarray) -> None:
    """Print one survival probability per line."""
    for day, probability in zip(days, probabilities, strict=True):
        print(f"{label}, survival probability at day {day}: {float(probability)!r}")


def main() -> None:
    """Print every reference value, one labelled line each."""
    base = ISSUER_BASE
    knots = par_curve(base)
    print_curve("2026-05-08 USD OIS curve", knots)
    discount = interpolation(knots, False)
    nodes = [ql.Date(20, 6, 2026 + years) - base for years in [1, 3, 5, 7, 10]]
    long_nodes = [ql.Date(20, 6, 2026 + years) - base for years in [5, 10, 15, 20, 30]]
    for case in [None, "upfront", "distressed", "long", "parallel", 0, 1, 2, 3, 4]:
        spreads = np.array(ISSUER_SPREADS_BP)
        upfront = None
        maturities = nodes
        if case == "upfront":
            spreads[:] = 100
            upfront = list(UPFRONT_FRACTIONS)
        if case == "distressed":
            spreads *= 8
        if case == "long":
            maturities = long_nodes
        if case == "parallel":
            spreads += 1
        if isinstance(case, int):
            spreads[case] += 1
        hazard = calibrate(base, maturities, discount, spreads, upfront)
        if case is None:
            label = "base quotes"
        elif isinstance(case, int):
            label = f"quote {case + 1} of 5 up 1 bp"
        else:
            label = CASE_LABELS[case]
        print_survival(f"2026-05-08 CDS curve, {label}", maturities, survival(hazard, maturities))
    base = GLOBAL_BASE
    knots = par_curve(base, True, True)
    print_curve("2025-01-02 USD OIS curve", knots)
    discount = interpolation(knots[:3] + knots[5:11])
    maturities = [ql.Date(20, 3, 2025 + years) - base for years in [1, 3, 5, 7, 10, 15]]
    hazard = calibrate(base, maturities, discount, list(GLOBAL_SPREADS_BP))
    print_survival("2025-01-02 CDS curve", maturities, survival(hazard, maturities))


if __name__ == "__main__":
    main()
