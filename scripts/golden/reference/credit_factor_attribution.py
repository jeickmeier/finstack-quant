"""Offline reference values for the credit-factor attribution and carry tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.credit_factor_attribution``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. Arithmetic is IEEE double and each value is printed
with ``repr`` on its own labelled line.

The script joins two calculations. ``print_worksheet`` is the worksheet
calculation: spread moves are taken at their nominal size and bucket
sensitivities bump the quotes that fit the curve. ``print_requote`` is the
re-quoted calculation: the opening contracts are re-quoted on the closing
date off the opening hazard curve, spread moves are measured between those
par spreads and the closing curve's, and the closing-date key rates are
taken around the re-quoted spreads.

Reproduces, under ``finstack-quant/attribution/tests/attribution/`` (test
tolerance USD 0.01):

- ``carry_credit_factor.rs`` lines 294, 298, 307, 308, 318, 322, 325, 326,
  333, 344, 345, 348, 351, 352, 360, 363, 368, 386, 387 and 395: the one-month
  carry, coupon, pull-to-par, roll-down, rates and credit split and the four
  factor shares (worksheet part).
- ``credit_factor_waterfall_parallel.rs`` lines 286, 379, 472, 504, 692,
  702-704, 759-762, 804, 811, 890, 891 and 973, and ``credit_factor_linear.rs``
  lines 298, 299, 304, 305 and 476 (worksheet part).
- ``credit_factor_waterfall_parallel.rs:694`` -64549.5730883081, ``:805``
  -9.1185494556994, ``:806`` -40953.08773363456 and ``:811`` 0.14346947664
  and -40943.825714702216; ``credit_factor_linear.rs:300-301`` the same last
  two, ``:477`` 14931.639991261149 and ``:478`` 2378.981587770944 (re-quoted
  part). The worksheet part alone misses these by 0.06 to 0.12.
- ``credit_factor_waterfall_parallel.rs:693`` -6952.07228835672: the re-quoted
  opening key-rate amount at 5% less 100 times the worksheet CS01 at 6%. The
  script prints that difference on its own line.
- ``credit_rolled_moves.rs`` lines 95, 96, 99, 144, 145 and 148: the CDS
  revaluation, the opening tangent plus gamma, and the closing tangent
  (re-quoted part; literals carry 8 decimals).

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43
(calendar only), macOS arm64.

Conventions, all hard-coded:

- Dates: QuantLib's US Federal Reserve calendar, following adjustment.
- Rates: flat, continuously compounded on ACT/365F.
- CDS: quarterly coupon dates on the 20th of March, June, September and
  December, paid on the adjusted date, ACT/360 with the last period one day
  longer, accrued premium on default, an accrued rebate at three business
  days, 40% recovery. The hazard rate is piecewise constant per calendar day
  between quote maturities and the legs are integrated in closed form on each
  piece.
- Hazard fit: 56 bisection steps on an annual ACT/360 hazard in [0, 0.3]. The
  step count is a constant; no convergence test is applied.
- Bond: USD 1 million face, 5% semi-annual coupons of 25,000 on the adjusted
  first of January and July through January 2034, recovery of 40% of par on
  default.
- Sensitivities are half the difference between a 1 bp rise and a 1 bp fall of
  the quotes, with a refit of the hazard curve at each.
- The carry section's yield uses 30/360 times and continuous compounding and
  is found with the same bisection.

The carry section's factor shares and the worksheet's step moves are derived
from the anchor factor state (50 bp, 30 bp, 20 bp, 8 bp adder) and issuer
loadings (1.1, 0.9, 1.05) against the market shocks (+10 bp, +25 bp, +15 bp,
and +60 bp total spread move).
"""

from collections.abc import Callable, Sequence
from datetime import date, timedelta
from math import exp, expm1

import QuantLib as ql  # type: ignore[import-not-found]

FED_CALENDAR = ql.UnitedStates(ql.UnitedStates.FederalReserve)
OPENING = date(2025, 1, 1)
CLOSING = date(2025, 1, 2)
ONE_DAY = timedelta(1)
MONTH_END = date(2025, 1, 31)
QUOTE_TENORS = (1, 3, 5, 10)
TWIST_TENORS = (1, 2, 3, 5, 7, 10, 30)
TWIST_MOVES_BP = (60, 45, 30, 15, 5, -5, -10)
BISECTION_MAX_STEPS = 80
BISECTION_TOL = 1e-14
FINAL_COUPON_YEAR = 2034
WORKSHEET_CASES = (
    (60, 120, 0.05),
    (120, [180, 140, 100, 60], 0.05),
    (100, 200, 0.06),
    (150, 150, 0.08),
)
ANCHOR_LEVELS_BP = (50.0, 30.0, 20.0)
ANCHOR_ADDER_BP = 8.0
ISSUER_BETAS = (1.1, 0.9, 1.05)
FACTOR_WEIGHTS = tuple(beta * level for beta, level in zip(ISSUER_BETAS, ANCHOR_LEVELS_BP, strict=True)) + (
    ANCHOR_ADDER_BP,
)
TOTAL_ANCHOR_SPREAD_BP = sum(FACTOR_WEIGHTS)
FACTOR_SHOCKS_BP = (10.0, 25.0, 15.0)
TOTAL_SPREAD_MOVE_BP = 60.0
SYSTEMATIC_STEP_MOVES_BP = tuple(beta * shock for beta, shock in zip(ISSUER_BETAS, FACTOR_SHOCKS_BP, strict=True))
STEP_MOVES_BP = (*SYSTEMATIC_STEP_MOVES_BP, TOTAL_SPREAD_MOVE_BP - sum(SYSTEMATIC_STEP_MOVES_BP))
CDS_CONTRACT_MATURITY = date(2029, 3, 20)

Hazards = list[tuple[date, float]]


def adjust(day: date, business_days: int = 0) -> date:
    """``day`` moved forward ``business_days`` on the Federal Reserve calendar (0 adjusts only)."""
    return FED_CALENDAR.advance(ql.Date(day.day, day.month, day.year), business_days, ql.Days).to_date()


def solve(function: Callable[[float], float], low: float = 0, high: float = 0.3) -> float:
    """Root of an increasing ``function`` on [``low``, ``high``] with explicit convergence check."""
    f_low = function(low)
    f_high = function(high)
    if not f_low < 0 < f_high:
        raise ValueError((f_low, f_high))
    for _ in range(BISECTION_MAX_STEPS):
        middle = (low + high) / 2
        f_mid = function(middle)
        if f_mid > 0:
            high = middle
        else:
            low = middle
        if high - low <= BISECTION_TOL and abs(f_mid) <= 1e-12:
            return middle
    raise RuntimeError(f"Bisection failed to converge: interval [{low}, {high}], residual={function((low + high) / 2)}")


def cds_legs(valuation: date, rate: float, hazards: Hazards, maturity: date) -> tuple[float, float]:
    """Protection leg (40% recovery) and premium leg per unit spread and notional.

    ``hazards`` are (end date, hazard per calendar day) pieces. The premium
    leg is net of the accrued rebate paid three business days after
    ``valuation``.
    """
    daily_rate = rate / 365

    def discount(day: date) -> float:
        """Discount factor from ``valuation`` to ``day``."""
        return exp(-daily_rate * (day - valuation).days)

    start = max(
        adjust(date(year, month, 20))
        for year in [valuation.year - 1, valuation.year]
        for month in [3, 6, 9, 12]
        if adjust(date(year, month, 20)) <= valuation + ONE_DAY
    )
    premium = -(valuation + ONE_DAY - start).days / 360 * discount(adjust(valuation, 3))
    protection = 0
    alive = 1
    left = valuation
    accrual_start = start
    coupons = [
        date(year, month, 20)
        for year in range(valuation.year, maturity.year + 1)
        for month in (3, 6, 9, 12)
        if start < date(year, month, 20) <= maturity
    ]
    for coupon in coupons:
        payment = adjust(coupon)
        end = coupon + ONE_DAY if coupon == maturity else payment
        last = end - ONE_DAY
        for piece_end, hazard in hazards:
            if piece_end <= left:
                continue
            right = min(last, piece_end)
            days = (right - left).days
            decay = daily_rate + hazard
            integral = -expm1(-decay * days) / decay
            time_integral = (integral - days * exp(-decay * days)) / decay
            default_density = alive * discount(left) * hazard
            premium += (
                default_density
                * ((left + ONE_DAY - accrual_start).days * integral + 0.5 * integral + time_integral)
                / 360
            )
            protection += default_density * integral
            alive *= exp(-hazard * days)
            left = right
            if left == last:
                break
        premium += alive * discount(payment) * (end - accrual_start).days / 360
        accrual_start = end
    return 0.6 * protection, premium


def fit_piece_to_spread(valuation: date, rate: float, hazards: Hazards, maturity: date, spread_bp: float) -> float:
    """Annual ACT/360 hazard on the piece ending at ``maturity`` that zeroes the CDS value at ``spread_bp``."""

    def value(annual_hazard: float) -> float:
        """Protection less premium at the trial hazard."""
        protection, premium = cds_legs(valuation, rate, [*hazards, (maturity, annual_hazard / 360)], maturity)
        return protection - spread_bp * 1e-4 * premium

    return solve(value)


def bootstrap(
    valuation: date, rate: float, spreads_bp: Sequence[float], tenors: Sequence[int] = QUOTE_TENORS
) -> Hazards:
    """Hazard pieces fitted to ``spreads_bp`` at 20 December maturities ``tenors`` years after 2024."""
    hazards: Hazards = []
    for tenor, spread_bp in zip(tenors, spreads_bp, strict=True):
        maturity = date(2024 + tenor, 12, 20)
        annual_hazard = fit_piece_to_spread(valuation, rate, hazards, maturity, spread_bp)
        hazards.append((maturity, annual_hazard / 360))
    return hazards


def bond(valuation: date, rate: float, hazards: Hazards) -> float:
    """PV in USD of the 5% bond with recovery of 40% of par on default."""
    cash = [
        (adjust(date(year, month, 1)), 1.025e6 if year == FINAL_COUPON_YEAR else 25000)
        for year in range(2025, 2035)
        for month in [1, 7]
        if year < FINAL_COUPON_YEAR or month == 1
    ]

    def survival(day: date) -> float:
        """Survival probability from ``valuation`` to ``day``."""
        probability = 1
        left = valuation
        for piece_end, hazard in hazards:
            if left >= day:
                break
            if piece_end > left:
                probability *= exp(-hazard * (min(piece_end, day) - left).days)
                left = piece_end
        return probability

    def discount(day: date) -> float:
        """Discount factor from ``valuation`` to ``day``."""
        return exp(-rate * (day - valuation).days / 365)

    value = sum(amount * discount(day) * survival(day) for day, amount in cash if day > valuation)
    left = valuation
    for piece_end, hazard in hazards:
        if piece_end <= left:
            continue
        decay = rate / 365 + hazard
        right = min(piece_end, cash[-1][0])
        value += 4e5 * discount(left) * survival(left) * hazard * (-expm1(-decay * (right - left).days)) / decay
        left = right
        if right == cash[-1][0]:
            break
    return value


def bond_value(
    valuation: date,
    rate: float,
    curve_date: date,
    spreads_bp: float | Sequence[float],
    tenors: Sequence[int] = QUOTE_TENORS,
) -> float:
    """Bond PV on ``valuation`` with the hazard curve fitted on ``curve_date``; a single spread means flat."""
    quotes = [spreads_bp] * len(tenors) if isinstance(spreads_bp, (int, float)) else spreads_bp
    return bond(valuation, rate, bootstrap(curve_date, rate, quotes, tenors))


def bucket_value(
    valuation: date,
    rate: float,
    curve_date: date,
    spread_bp: float,
    tenors: Sequence[int],
    bucket: int,
    shift_bp: int,
) -> float:
    """Bond PV with the flat quote at position ``bucket`` moved by ``shift_bp``."""
    quotes = [spread_bp + shift_bp * (bucket == position) for position in range(len(tenors))]
    return bond_value(valuation, rate, curve_date, quotes, tenors)


def bucket_cs01(
    valuation: date, rate: float, curve_date: date, spread_bp: float, tenors: Sequence[int] = QUOTE_TENORS
) -> list[float]:
    """Bond PV change in USD for +1 bp on each quote in turn, from a flat curve."""
    result = []
    for bucket in range(len(tenors)):
        up = bucket_value(valuation, rate, curve_date, spread_bp, tenors, bucket, 1)
        down = bucket_value(valuation, rate, curve_date, spread_bp, tenors, bucket, -1)
        result.append((up - down) * 0.5)
    return result


def parallel_cs01(
    valuation: date, rate: float, curve_date: date, spread_bp: float, tenors: Sequence[int] = QUOTE_TENORS
) -> float:
    """Bond PV change in USD for +1 bp on a flat quote curve."""
    return (
        bond_value(valuation, rate, curve_date, spread_bp + 1, tenors)
        - bond_value(valuation, rate, curve_date, spread_bp - 1, tenors)
    ) * 0.5


def par_spread(valuation: date, rate: float, hazards: Hazards, maturity: date) -> float:
    """Par spread in bp of the CDS maturing on ``maturity``."""
    protection, premium = cds_legs(valuation, rate, hazards, maturity)
    return protection * 1e4 / premium


def fit_piece_to_quote(valuation: date, rate: float, hazards: Hazards, maturity: date, quote_bp: float) -> float:
    """Annual ACT/360 hazard on the piece ending at ``maturity`` at which the par spread equals ``quote_bp``."""

    def error(annual_hazard: float) -> float:
        """Par spread at the trial hazard less the quote, in bp."""
        return par_spread(valuation, rate, [*hazards, (maturity, annual_hazard / 360)], maturity) - quote_bp

    return solve(error)


def fit(valuation: date, rate: float, maturities: Sequence[date], quotes_bp: Sequence[float]) -> Hazards:
    """Hazard pieces whose par spreads equal ``quotes_bp`` at ``maturities``."""
    hazards: Hazards = []
    for maturity, quote_bp in zip(maturities, quotes_bp, strict=True):
        annual_hazard = fit_piece_to_quote(valuation, rate, hazards, maturity, quote_bp)
        hazards.append((maturity, annual_hazard / 360))
    return hazards


def instrument_value(valuation: date, rate: float, hazards: Hazards, is_cds: bool) -> float:
    """PV in USD of the USD 10 million 100 bp CDS to 2029-03-20, or of the bond."""
    if is_cds:
        protection, premium = cds_legs(valuation, rate, hazards, CDS_CONTRACT_MATURITY)
        return (protection - 0.01 * premium) * 1e7
    return bond(valuation, rate, hazards)


def key_rates(
    valuation: date, rate: float, maturities: Sequence[date], quotes_bp: Sequence[float], is_cds: bool
) -> list[float]:
    """PV change in USD for +1 bp on each par quote in turn, refitting the curve."""
    result = []
    for bucket in range(len(maturities)):
        bumped = []
        for step in (1, -1):
            quotes = [quote + step * (bucket == position) for position, quote in enumerate(quotes_bp)]
            bumped.append(instrument_value(valuation, rate, fit(valuation, rate, maturities, quotes), is_cds))
        result.append((bumped[0] - bumped[1]) * 0.5)
    return result


def parallel_value(
    valuation: date, rate: float, maturities: Sequence[date], quotes_bp: Sequence[float], shift_bp: int
) -> float:
    """CDS PV in USD with every par quote moved by ``shift_bp`` and the curve refitted."""
    quotes = [quote + shift_bp for quote in quotes_bp]
    return instrument_value(valuation, rate, fit(valuation, rate, maturities, quotes), True)


def print_list(label: str, values: Sequence[float]) -> None:
    """Print each element of ``values`` on its own line."""
    for position, value in enumerate(values, 1):
        print(f"{label} [{position} of {len(values)}]: {value!r}")


def print_ledger(
    opening_date: date,
    closing_date: date,
    rate: float,
    opening_bp: Sequence[float],
    closing_bp: Sequence[float],
    opening_roll: tuple[int, int],
    closing_roll: tuple[int, int],
    is_cds: bool = True,
    tenors: Sequence[int] = (1, 3, 5),
) -> float:
    """Print one re-quoted attribution case and return its opening-date linear amount in USD.

    The opening and closing curves are quoted at the 20th of the roll month
    ``tenors`` years after ``opening_roll`` and ``closing_roll`` (year, month).
    """
    name = "CDS" if is_cds else "bond"
    label = f"re-quoted {name} {opening_date} to {closing_date}, opening quotes {list(opening_bp)} bp"
    opening_maturities = [date(opening_roll[0] + tenor, opening_roll[1], 20) for tenor in tenors]
    closing_maturities = [date(closing_roll[0] + tenor, closing_roll[1], 20) for tenor in tenors]
    opening_curve = fit(opening_date, rate, opening_maturities, opening_bp)
    closing_curve = fit(closing_date, rate, closing_maturities, closing_bp)
    revaluation = instrument_value(closing_date, rate, closing_curve, is_cds) - instrument_value(
        closing_date, rate, opening_curve, is_cds
    )
    print(f"{label}: revaluation on the closing date (USD): {revaluation!r}")
    rolled = [par_spread(closing_date, rate, opening_curve, maturity) for maturity in opening_maturities]
    changes = [
        par_spread(closing_date, rate, closing_curve, maturity) - spread
        for maturity, spread in zip(opening_maturities, rolled, strict=True)
    ]
    print_list(f"{label}: opening contracts' par spread on the closing date (bp)", rolled)
    print_list(f"{label}: par spread change to the closing curve (bp)", changes)
    opening_linear = 0.0
    for valuation, quotes in [(opening_date, opening_bp), (closing_date, rolled)]:
        sensitivities = key_rates(valuation, rate, opening_maturities, quotes, is_cds)
        linear = sum(sensitivity * change for sensitivity, change in zip(sensitivities, changes, strict=True))
        dated = f"{label}: key rates on {valuation}"
        if valuation == opening_date:
            opening_linear = linear
        if is_cds:
            gamma = (
                (
                    parallel_value(valuation, rate, opening_maturities, quotes, 1)
                    + parallel_value(valuation, rate, opening_maturities, quotes, -1)
                    - 2 * parallel_value(valuation, rate, opening_maturities, quotes, 0)
                )
                * 0.5
                * (sum(changes) / len(changes)) ** 2
            )
            print(f"{dated}: sum of key rate times change (USD): {linear!r}")
            print(f"{dated}: parallel gamma at the mean change (USD): {gamma!r}")
            print(f"{dated}: gamma plus linear (USD): {gamma + linear!r}")
        else:
            adder = (
                parallel_cs01(CLOSING, rate, OPENING, opening_bp[0], tenors)
                * sum([end - start for start, end in zip(opening_bp, closing_bp, strict=True)])
                / len(tenors)
            )
            print_list(f"{dated}: key rate CS01 (USD per bp)", sensitivities)
            print(f"{dated}: sum of key rate times change (USD): {linear!r}")
            print(f"{dated}: worksheet CS01 times the mean nominal move (USD): {adder!r}")
            print(f"{dated}: linear less that amount (USD): {linear - adder!r}")
    return opening_linear


def print_worksheet_case(opening_bp: int, closing_bp: int | list[int], rate: float) -> float:
    """Print one worksheet attribution case and return its parallel CS01 in USD per bp."""
    label = f"worksheet bond, opening {opening_bp} bp, closing {closing_bp} bp, closing rate {rate}"
    opening_value = bond(CLOSING, rate, bootstrap(OPENING, 0.05, [opening_bp] * 4))
    replay = bond_value(CLOSING, rate, OPENING, opening_bp)
    closing_value = bond_value(CLOSING, rate, CLOSING, closing_bp)
    moved = bond_value(CLOSING, rate, OPENING, closing_bp if isinstance(closing_bp, int) else opening_bp)
    generic = bond_value(CLOSING, rate, OPENING, opening_bp + 0.11)
    print(f"{label}: PV on the closing curve (USD): {closing_value!r}")
    print(f"{label}: PV on the opening curve fitted at 5% (USD): {opening_value!r}")
    print(f"{label}: PV on the opening curve fitted at the closing rate (USD): {replay!r}")
    print(f"{label}: closing less opening PV (USD): {closing_value - opening_value!r}")
    print(f"{label}: PV change for the flat closing spread on the opening curve date (USD): {moved - replay!r}")
    print(f"{label}: remainder after that change (USD): {closing_value - opening_value - moved + replay!r}")
    print(f"{label}: PV change for +0.11 bp (USD): {generic - replay!r}")
    print(f"{label}: flat closing spread less +0.11 bp (USD): {moved - generic!r}")
    cs01 = parallel_cs01(CLOSING, rate, OPENING, opening_bp)
    closing_buckets = bucket_cs01(CLOSING, 0.05, CLOSING, opening_bp)
    opening_buckets = bucket_cs01(OPENING, 0.05, OPENING, opening_bp)
    print(f"{label}: parallel CS01 (USD per bp): {cs01!r}")
    print(f"{label}: CS01 times 60 (USD): {cs01 * 60!r}")
    print(f"{label}: CS01 times 100 (USD): {cs01 * 100!r}")
    for move_bp in STEP_MOVES_BP:
        print(f"{label}: CS01 times {move_bp} (USD): {move_bp * cs01!r}")
    print_list(f"{label}: bucket CS01 at 5% on the closing date (USD per bp)", closing_buckets)
    print(f"{label}: closing-date bucket sum times 60 (USD): {sum(closing_buckets) * 60!r}")
    print(f"{label}: that less CS01 times 60 (USD): {sum(closing_buckets) * 60 - cs01 * 60!r}")
    print_list(f"{label}: bucket CS01 at 5% on the opening date (USD per bp)", opening_buckets)
    print(f"{label}: opening-date bucket sum times 60 (USD): {sum(opening_buckets) * 60!r}")
    print(f"{label}: opening-date bucket sum times 100 (USD): {sum(opening_buckets) * 100!r}")
    nominal_move = closing_bp - opening_bp if isinstance(closing_bp, int) else 0
    print(
        f"{label}: opening-date bucket sum less CS01, times the nominal move (USD): "
        f"{(sum(opening_buckets) - cs01) * nominal_move!r}"
    )
    return cs01


def thirty_360(start: date, end: date) -> float:
    """Year fraction from ``start`` to ``end`` on 30/360 without end-of-month rules."""
    return ((end.year - start.year) * 360 + (end.month - start.month) * 30 + end.day - start.day) / 360


def street_value(valuation: date, bond_yield: float) -> float:
    """Bond cashflows after ``valuation`` discounted at ``bond_yield`` (continuous, 30/360), unadjusted dates."""
    return sum(
        (1.025e6 if year == FINAL_COUPON_YEAR else 25000)
        * exp(-bond_yield * thirty_360(valuation, date(year, month, 1)))
        for year in range(2025, 2035)
        for month in (1, 7)
        if (year < FINAL_COUPON_YEAR or month == 1) and date(year, month, 1) > valuation
    )


def solve_street_yield(target: float) -> float:
    """Yield at which ``street_value`` on the closing date equals ``target``."""

    def error(bond_yield: float) -> float:
        """Target less the discounted value at the trial yield."""
        return target - street_value(CLOSING, bond_yield)

    return solve(error)


def print_twist_and_carry() -> None:
    """Print the seven-quote twist, the flat-hazard control and the one-month carry split."""
    buckets = bucket_cs01(CLOSING, 0.05, CLOSING, 120, TWIST_TENORS)
    total = sum(move * bucket for move, bucket in zip(TWIST_MOVES_BP, buckets, strict=True))
    adder = parallel_cs01(CLOSING, 0.05, OPENING, 120, TWIST_TENORS) * sum(TWIST_MOVES_BP) / 7
    print_list("worksheet twist from 120 bp: bucket CS01 on the closing date (USD per bp)", buckets)
    print(f"worksheet twist from 120 bp: CS01 times the mean move (USD): {adder!r}")
    print(f"worksheet twist from 120 bp: sum of bucket times move (USD): {total!r}")
    print(f"worksheet twist from 120 bp: sum less CS01 amount (USD): {total - adder!r}")
    simple = bond(CLOSING, 0.05, [(date.max, 0.015 / 365)]) - bond(CLOSING, 0.05, [(date.max, 0.010 / 365)])
    print(f"bond PV at flat hazard 1.5% less at 1.0% (ACT/365F, USD): {simple!r}")
    hazards = bootstrap(OPENING, 0.05, [110] * 4)
    value = bond(OPENING, 0.05, hazards)
    month_end_value = bond(MONTH_END, 0.05, hazards)
    settled = value * exp(0.05 / 365) - 25000
    for piece_end, hazard in hazards:
        print(f"carry: hazard per calendar day to {piece_end}, 110 bp flat: {hazard!r}")
    print(f"carry: PV on 2025-01-01 (USD): {value!r}")
    print(f"carry: PV rolled one day at 5% less the coupon (USD): {settled!r}")
    print(f"carry: PV on 2025-01-31 (USD): {month_end_value!r}")
    print(f"carry: PV change plus the coupon (USD): {month_end_value - value + 25000!r}")
    bond_yield = solve_street_yield(settled)
    credit_spread = hazards[-1][1] * 0.60 * 360
    credit_share = credit_spread / (0.05 + credit_spread)
    pull = value * expm1(bond_yield * thirty_360(OPENING, MONTH_END)) - 25000 * exp(
        bond_yield * (thirty_360(OPENING, MONTH_END) - thirty_360(OPENING, CLOSING))
    )
    gross = month_end_value - value + 25000
    credit = (pull + 25000) * credit_share
    print(f"carry: yield (continuous, 30/360): {bond_yield!r}")
    print(f"carry: coupon, rates share (USD): {25000 * (1 - credit_share)!r}")
    print(f"carry: coupon, credit share (USD): {25000 * credit_share!r}")
    print(f"carry: pull to par (USD): {pull!r}")
    print(f"carry: roll down (USD): {month_end_value - value - pull!r}")
    print(f"carry: rates carry (USD): {gross - credit!r}")
    print(f"carry: credit carry (USD): {credit!r}")
    for weight in FACTOR_WEIGHTS:
        print(
            f"carry: credit carry share for weight {weight:g} of {TOTAL_ANCHOR_SPREAD_BP:g} (USD): "
            f"{credit * weight / TOTAL_ANCHOR_SPREAD_BP!r}"
        )


def print_worksheet() -> float:
    """Print the worksheet calculation and return the parallel CS01 of the 6% case."""
    six_percent_cs01 = 0.0
    for opening_bp, closing_bp, rate in WORKSHEET_CASES:
        cs01 = print_worksheet_case(opening_bp, closing_bp, rate)
        if rate == 0.06:
            six_percent_cs01 = cs01
    print_twist_and_carry()
    return six_percent_cs01


def print_requote(six_percent_cs01: float) -> None:
    """Print the re-quoted calculation and the one amount that combines both parts."""
    for opening_bp in [[60, 90, 120], [100, 100, 100]]:
        closing_bp = [102] * 3 if opening_bp[0] == 100 else opening_bp
        print_ledger(date(2026, 3, 10), date(2026, 3, 30), 0.04, opening_bp, closing_bp, (2025, 12), (2026, 6))
    for spread_bp in [60, 100]:
        linear = print_ledger(
            OPENING, CLOSING, 0.05, [spread_bp] * 4, [spread_bp * 2] * 4, (2024, 12), (2024, 12), False, QUOTE_TENORS
        )
        if spread_bp == 100:
            print(
                "re-quoted opening linear amount at 5% for 100 bp less 100 times the worksheet CS01 at 6% (USD): "
                f"{linear - six_percent_cs01 * 100!r}"
            )
    print_ledger(
        OPENING,
        CLOSING,
        0.05,
        [120] * 7,
        [180, 165, 150, 135, 125, 115, 110],
        (2024, 12),
        (2024, 12),
        False,
        TWIST_TENORS,
    )


def main() -> None:
    """Print every reference value, one labelled line each."""
    print_requote(print_worksheet())


if __name__ == "__main__":
    main()
