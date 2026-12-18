"""Decimal cashflow worksheet for the revolving-credit deterministic, hazard and stochastic-hazard values.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.revolver_reference``.
The script reads no file, imports nothing from the engine and writes nothing; it
prints present values in USD at 48 significant Decimal digits.

Reproduces, in finstack-quant/valuations/fixed-income/tests/revolving_credit/revolving_credit_parity.rs:

- :469-472  payment frequency 1, 3, 6 and 12 months (``frequency`` lines); :293 repeats the quarterly value
- :408-412  the five fee tiers (``tier`` lines)
- :462      constant USD 4,500,000 draw (``fixed45``)
- :457      scheduled draws and repayment (``events``)
- :347      deterministic hazard value ``5_133_913.405_249_307`` (``hazard``)
- :329      floating-rate value ``5_180_094.528_168_947`` (``floating``)
- :357      stochastic-hazard mean ``5_134_429.560_482_834``; the comment at :353-354 quotes the
  path standard deviation 6,022.28 and the 302.0 band is about five of the printed
  10,000-path standard errors

and in finstack-quant/valuations/fixed-income/tests/revolving_credit/test_pricing_review.rs:

- :74   7% bullet with recovery, ``9_972_404.234_947_67`` (``annual``)
- :285  DV01 ``-154.120_813_012_509_63`` USD per bp (second value of the ``dv01`` line)

The pins are binary doubles. Each equals the nearest double of the printed
decimal except :329 and :357 of revolving_credit_parity.rs (one unit in the last
place, 9.3e-10 USD) and :285 of test_pricing_review.rs (2.8e-14).

The first value of the ``dv01`` line (the unbumped PV of that facility) was not
matched to a literal in either file.

Conventions, all written into this file:

- Valuation date 2025-01-01; period dates are the 1st of each month, 25 of them.
  Payment dates roll modified-following on a weekends-only calendar (QuantLib
  ``WeekendsOnly``). Accrual, discount and hazard time are ACT/360 unless stated.
- ``USD-OIS`` discount curve of ``create_test_market`` in revolving_credit_parity.rs
  (lines 37-51): knots 1, 0.995, 0.99, 0.98, 0.96, 0.90 at 0, 90, 180, 360, 720 and
  1800 days, Hagan-West monotone-convex interpolation written out here in Decimal.
  The interpolation raises ``ValueError`` where the two forward offsets of an
  interval do not have opposite signs (the worksheet asserted this).
- ``USD-SOFR-3M`` forward curves: the knots below are copied from the two test
  setups cited beside them, log-linear in the pseudo discount factor. They are
  declared inputs of those tests, inlined so that this script reads no test source.
- Facility: USD 10,000,000 commitment, drawn amount per case, fixed 5% or forward
  plus 200 bp, fees in bp per year (commitment fee on the undrawn amount, usage
  fee on the drawn amount, 5 bp facility fee on the commitment) accrued on ACT/360
  balance-days. Scheduled draws are paid out at their date and repaid at maturity.
- DV01 case (test_pricing_review.rs): two years of quarterly coupons, flat 4%
  continuously compounded ACT/360 discounting, first coupon fixed at 6% (the 4%
  fixing plus 200 bp), a parallel shift in bp applied to the discount exponent and
  to each forward accrual; the value is the central difference of +/-1 bp.
- Hazard: survival ``exp(-(0.012 * min(d, 360) + 0.015 * max(0, d - 360)) / 360)``;
  recovery adds 0.2 x drawn x (sum of the two endpoint discount factors) x default
  probability per month, i.e. 40% recovery at the mean endpoint discount factor.
- ``annual``: flat 5% continuously compounded ACT/365F discounting, hazard 1/30 per
  year on ACT/365F, USD 10,700,000 surviving principal plus 7% coupon at day 365,
  and USD 2,000,000 x (endpoint discount factors) x monthly default probability.
- Stochastic hazard: the Laplace transform of a quarterly trapezoidal integral
  of a CIR intensity on ACT/365F, matching production's synthesized
  ``revolving_credit/pricing/unified.rs`` defaults (reversion speed 0.1,
  ``DEFAULT_CREDIT_SPREAD_IMPLIED_VOL = 0.3`` so variance coefficient is
  ``0.09`` x mean intensity over the 360-day year). The initial intensity is
  0.012 and the long-run level is chosen so the one-year mean matches the
  deterministic survival. ``intensity_parameters`` converts the 1-year
  survival rate using the ACT/360 horizon ``365/360`` while
  ``joint_survival`` integrates quarterly trapezoids on ACT/365F (``/ 730`` and
  ``/ 365``). The mean reprices ``hazard`` with that transform as the survival
  function; the second moment combines the per-date cashflow weights with the
  two-date transform.
- ``mc_anchors``: independent deterministic DCF and OU-mean anchors for
  ``tests/revolving_credit/mc.rs`` (``2_120_974.44`` and ``6_151_255.60`` USD)
  plus converged 50k-pair MarketAnchored MC sensitivity (``pv_frozen`` vs
  ``pv_high_vol`` under ``sigma_u = 0.20, implied_vol = 0.30, corr = 0.8``).

Arithmetic is ``decimal`` at 48 significant digits. Produced with Python 3.14.8
and QuantLib 1.43 (QuantLib supplies the weekend roll only).
"""

from bisect import bisect_right
from collections.abc import Callable
from datetime import date
from decimal import Decimal, getcontext
from functools import cache
from itertools import pairwise
import math

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

getcontext().prec = 48

VALUATION_DATE = date(2025, 1, 1)
PERIOD_DATES = [date(2025 + index // 12, index % 12 + 1, 1) for index in range(25)]
PERIOD_DAYS = [(day - VALUATION_DATE).days for day in PERIOD_DATES]
COMMITMENT = 10_000_000
FACILITY_FEE_BP = 5

DISCOUNT_KNOT_DAYS = [0, 90, 180, 360, 720, 1800]
DISCOUNT_KNOT_FACTORS = [Decimal(text) for text in ["1", ".995", ".99", ".98", ".96", ".90"]]

# USD-SOFR-3M forward-curve knots (ACT/360 years, pseudo discount factor) declared at
# finstack-quant/valuations/fixed-income/tests/revolving_credit/revolving_credit_parity.rs:57-90.
PARITY_FORWARD_KNOTS = [
    ("0.0", "1.0"),
    ("0.125", "0.996225889923667"),
    ("0.25", "0.992403996566088"),
    ("0.375", "0.988534980047098"),
    ("0.5", "0.984619506751733"),
    ("0.625", "0.980673572044391"),
    ("0.75", "0.976712928203149"),
    ("0.875", "0.972737881670257"),
    ("1.0", "0.96874873899307"),
    ("1.125", "0.964753343891434"),
    ("1.25", "0.96075941495148"),
    ("1.375", "0.956767070654488"),
    ("1.5", "0.952776428916194"),
    ("1.625", "0.948787607081793"),
    ("1.75", "0.944800721920996"),
    ("1.875", "0.940815889623161"),
    ("2.0", "0.936833225792477"),
    ("2.1875", "0.930874455974773"),
    ("2.375", "0.924942747943839"),
    ("2.5625", "0.919038067837505"),
    ("2.75", "0.91316038106241"),
    ("2.9375", "0.907309652300291"),
    ("3.125", "0.901485845514268"),
    ("3.3125", "0.89568892395513"),
    ("3.5", "0.889918850167626"),
    ("3.6875", "0.884175585996756"),
    ("3.875", "0.878459092594062"),
    ("4.0625", "0.872769330423914"),
    ("4.25", "0.867106259269804"),
    ("4.4375", "0.861469838240635"),
    ("4.625", "0.855860025777008"),
    ("4.8125", "0.850276779657507"),
    ("5.0", "0.844720057004983"),
]

# USD-SOFR-3M forward-curve knots (ACT/360 years, pseudo discount factor) declared at
# finstack-quant/valuations/fixed-income/tests/revolving_credit/test_pricing_review.rs:213-247.
REVIEW_FORWARD_KNOTS = [
    ("0.0", "1.0"),
    ("0.125", "0.994996932244156"),
    ("0.25", "0.98998795756821"),
    ("0.375", "0.984973417976586"),
    ("0.5", "0.979953654267085"),
    ("0.625", "0.9749290059945"),
    ("0.75", "0.969899811434621"),
    ("0.875", "0.964866407548615"),
    ("1.0", "0.959829129947799"),
    ("1.125", "0.954788312858801"),
    ("1.25", "0.949744289089123"),
    ("1.375", "0.944697389993104"),
    ("1.5", "0.939647945438284"),
    ("1.625", "0.934596283772186"),
    ("1.75", "0.929542731789505"),
    ("1.875", "0.92448761469972"),
    ("2.0", "0.919431256095125"),
    ("2.1875", "0.911871808744082"),
    ("2.375", "0.904363916135093"),
    ("2.5625", "0.896907329033208"),
    ("2.75", "0.88950179846074"),
    ("2.9375", "0.882147075706763"),
    ("3.125", "0.874842912336522"),
    ("3.3125", "0.867589060200745"),
    ("3.5", "0.860385271444864"),
    ("3.6875", "0.853231298518141"),
    ("3.875", "0.846126894182699"),
    ("4.0625", "0.839071811522465"),
    ("4.25", "0.832065803952015"),
    ("4.4375", "0.825108625225324"),
    ("4.625", "0.818200029444432"),
    ("4.8125", "0.811339771068008"),
    ("5.0", "0.804527604919828"),
]


def decimal_knots(knots: list[tuple[str, str]]) -> list[tuple[Decimal, Decimal]]:
    """Convert knot strings to Decimal pairs."""
    return [(Decimal(time), Decimal(factor)) for time, factor in knots]


PARITY_FORWARD_CURVE = decimal_knots(PARITY_FORWARD_KNOTS)
REVIEW_FORWARD_CURVE = decimal_knots(REVIEW_FORWARD_KNOTS)


def discount(days: int) -> Decimal:
    """USD-OIS discount factor ``days`` after the valuation date, Hagan-West monotone convex on ACT/360."""
    spacing = [right - left for left, right in pairwise(DISCOUNT_KNOT_DAYS)]
    forwards = [
        (near / far).ln() / width
        for near, far, width in zip(DISCOUNT_KNOT_FACTORS[:-1], DISCOUNT_KNOT_FACTORS[1:], spacing, strict=True)
    ]
    interior = [
        (first * next_width + second * width) / (width + next_width)
        for first, second, width, next_width in zip(forwards[:-1], forwards[1:], spacing[:-1], spacing[1:], strict=True)
    ]
    nodes = [(3 * forwards[0] - interior[0]) / 2, *interior, (3 * forwards[-1] - interior[-1]) / 2]
    interval = bisect_right(DISCOUNT_KNOT_DAYS, days) - 1
    fraction = Decimal(days - DISCOUNT_KNOT_DAYS[interval]) / spacing[interval]
    left_offset = nodes[interval] - forwards[interval]
    right_offset = nodes[interval + 1] - forwards[interval]
    if not left_offset * right_offset < 0:
        raise ValueError(f"forward offsets do not change sign in interval {interval}")
    if -right_offset / left_offset > 2:
        ratio = -3 * left_offset / (right_offset - left_offset)
        area = left_offset * (fraction - max(Decimal(0), (fraction - 1 + ratio) / ratio) ** 3)
    elif -left_offset / right_offset > 2:
        ratio = 3 * right_offset / (right_offset - left_offset)
        area = right_offset * (fraction - 1 + max(Decimal(0), (ratio - fraction) / ratio) ** 3)
    else:
        area = left_offset * fraction * (1 - fraction) ** 2 - right_offset * fraction * fraction * (1 - fraction)
    return DISCOUNT_KNOT_FACTORS[interval] * (-(area + forwards[interval] * fraction) * spacing[interval]).exp()


def forward_factor(days: int, curve: list[tuple[Decimal, Decimal]]) -> Decimal:
    """Pseudo discount factor of a forward curve ``days`` after the valuation date, log-linear on ACT/360."""
    years = Decimal(days) / 360
    for (left, left_factor), (right, right_factor) in pairwise(curve):
        if left <= years <= right:
            return left_factor * (right_factor / left_factor) ** ((years - left) / (right - left))
    raise ValueError(f"day {days} is outside the forward curve")


def payment_day(period: int) -> int:
    """Days from the valuation date to the modified-following (weekends only) payment date of ``period``."""
    period_end = PERIOD_DATES[period]
    rolled = ql.WeekendsOnly().adjust(ql.Date(1, period_end.month, period_end.year), ql.ModifiedFollowing)
    return (rolled.to_date() - VALUATION_DATE).days


def survival(days: int) -> Decimal:
    """Deterministic survival probability: 120 bp hazard for 360 days, then 150 bp, ACT/360."""
    return (-(Decimal(".012") * min(days, 360) + Decimal(".015") * max(0, days - 360)) / 360).exp()


def present_value(
    amount: int = 5000000,
    frequency: int = 3,
    commitment_fee_bp: int = 25,
    usage_fee_bp: int = 10,
    floating: bool = False,
    shift_bp: int | None = None,
    events: dict[int, int] | None = None,
    survival_probability: Callable[[int], Decimal] | None = None,
) -> Decimal:
    """Lender present value in USD of the facility's interest, fees, principal and recovery.

    Args:
        amount: Drawn balance at the valuation date, USD.
        frequency: Months per payment period.
        commitment_fee_bp: Commitment fee on the undrawn amount, bp per year.
        usage_fee_bp: Usage fee on the drawn amount, bp per year.
        floating: Use the parity forward curve plus 200 bp after the first period.
        shift_bp: When given, price the two-year DV01 facility with this parallel shift in bp.
        events: Draws (positive) or repayments (negative) in USD keyed by day offset.
        survival_probability: Survival to a day offset; adds recovery on monthly default increments.

    Returns:
        The present value in USD.
    """
    value = 0
    years = 2 if shift_bp is not None else 1
    bump = Decimal(shift_bp or 0) / 10000
    balance = amount

    def factor(days: int) -> Decimal:
        """Discount factor times survival to ``days``."""
        return (discount(days) if shift_bp is None else (-(Decimal(".04") + bump) * days / 360).exp()) * (
            survival_probability(days) if survival_probability else 1
        )

    for period in range(frequency, 12 * years + 1, frequency):
        left = PERIOD_DAYS[period - frequency]
        right = PERIOD_DAYS[period]
        balance_days = balance * (right - left)
        for day, move in (events or {}).items():
            if left <= day < right:
                value -= move * factor(day)
                balance_days += move * (right - day)
                balance += move
        rate = Decimal(".05")
        if shift_bp is not None and left == 0:
            rate = Decimal(".06")
        if (floating or shift_bp is not None) and left > 0:
            curve = PARITY_FORWARD_CURVE if shift_bp is None else REVIEW_FORWARD_CURVE
            rate = (
                forward_factor(left, curve) / forward_factor(right, curve) * (bump * (right - left) / 360).exp() - 1
            ) * 360 / (right - left) + Decimal(".02")
        fees = (
            Decimal(COMMITMENT) * (commitment_fee_bp + FACILITY_FEE_BP) * (right - left)
            + (usage_fee_bp - commitment_fee_bp) * balance_days
        ) / 10000
        value += (balance_days * rate + fees) * factor(payment_day(period)) / 360
    value += balance * factor(payment_day(12 * years))
    if survival_probability:
        value += sum(
            Decimal(".2")
            * amount
            * (discount(start) + discount(end))
            * (survival_probability(start) - survival_probability(end))
            for start, end in pairwise(PERIOD_DAYS[:13])
        )
    return value


def flat_discount(days: int) -> Decimal:
    """Flat 5% continuously compounded ACT/365F discount factor."""
    return (-Decimal(".05") * days / 365).exp()


def flat_survival(days: int) -> Decimal:
    """Survival probability at a flat hazard of 1/30 per year on ACT/365F."""
    return (-Decimal(days) / 365 / 30).exp()


def annual_recovery() -> Decimal:
    """USD value of the 7% one-year bullet: surviving USD 10,700,000 plus 40% recovery on monthly defaults."""
    return 10700000 * flat_discount(365) * flat_survival(365) + 2000000 * sum(
        (flat_discount(start) + flat_discount(end)) * (flat_survival(start) - flat_survival(end))
        for start, end in pairwise(PERIOD_DAYS[:13])
    )


@cache
def intensity_parameters() -> tuple[Decimal, Decimal, Decimal, Decimal]:
    """CIR intensity parameters: reversion speed, initial level, long-run level and variance coefficient."""
    speed = Decimal(".1")
    horizon = Decimal(365) / 360
    initial = Decimal(".012")
    average = -survival(365).ln() / horizon
    loading = (1 - (-speed * horizon).exp()) / (speed * horizon)
    long_run = (average - loading * initial) / (1 - loading)
    variance = Decimal(".09") * average
    return speed, initial, long_run, variance


def joint_survival(*days: int) -> Decimal:
    """Expected product of survival to each of ``days`` under the CIR intensity.

    The integral of the intensity is the quarterly trapezoid on ACT/365F; the
    transform is evaluated backward over the four quarters.
    """
    speed, initial, long_run, variance = intensity_parameters()
    loading = Decimal(0)
    log_scale = Decimal(0)
    for quarter in range(4, 0, -1):
        left, right = PERIOD_DAYS[quarter * 3 - 3], PERIOD_DAYS[quarter * 3]
        weight = sum(Decimal(max(0, min(day, right) - left)) / 730 for day in days)
        loading += weight
        decay = (-speed * (right - left) / 365).exp()
        scale = 1 + variance * loading * (1 - decay) / (2 * speed)
        log_scale -= 2 * speed * long_run / variance * scale.ln()
        loading = decay * loading / scale + weight
    return (log_scale - loading * initial).exp()


def point_mass(knot: int) -> Callable[[int], Decimal]:
    """Return the indicator function of the day offset ``knot`` as a Decimal."""

    def indicator(days: int) -> Decimal:
        """One at ``knot``, zero elsewhere."""
        return Decimal(int(days == knot))

    return indicator


def main() -> None:
    """Print every case, one labelled line each, values in USD."""
    for months in (1, 3, 6, 12):
        print(f"frequency {months} (payment every {months} months, PV USD) = {present_value(frequency=months)}")
    for amount, commitment_fee_bp, usage_fee_bp in [
        (0, 50, 10),
        (2500000, 40, 10),
        (5000000, 30, 15),
        (7500000, 20, 20),
        (9000000, 20, 20),
    ]:
        tier_value = present_value(amount, commitment_fee_bp=commitment_fee_bp, usage_fee_bp=usage_fee_bp)
        print(f"tier {amount} (drawn USD, PV USD) = {tier_value}")
    print(f"fixed45 (constant USD 4,500,000 draw, PV USD) = {present_value(4500000)}")
    scheduled = {PERIOD_DAYS[2]: 1000000, PERIOD_DAYS[5]: -500000, PERIOD_DAYS[8]: 2000000}
    print(f"events (scheduled draws and repayment, PV USD) = {present_value(3000000, events=scheduled)}")
    print(f"hazard (deterministic hazard with recovery, PV USD) = {present_value(survival_probability=survival)}")
    print(f"floating (forward plus 200 bp, PV USD) = {present_value(floating=True)}")
    base = present_value(shift_bp=0)
    central = (present_value(shift_bp=1) - present_value(shift_bp=-1)) / 2
    print(f"dv01 (unbumped PV USD, then central difference USD per bp) = {base} {central}")
    print(f"annual (7% bullet with recovery, PV USD) = {annual_recovery()}")

    mean = present_value(survival_probability=joint_survival)
    weights = [present_value(survival_probability=point_mass(knot)) for knot in PERIOD_DAYS[:13]]
    second_moment = sum(
        first * second * joint_survival(first_day, second_day)
        for first, first_day in zip(weights, PERIOD_DAYS[:13], strict=True)
        for second, second_day in zip(weights, PERIOD_DAYS[:13], strict=True)
    )
    deviation = (second_moment - mean * mean).sqrt()
    print(f"stochastic (CIR hazard mean PV USD) = {mean}")
    print(f"stochastic sigma (path standard deviation USD) = {deviation}")
    print(f"stochastic standard error over ten thousand paths (USD) = {(second_moment - mean * mean).sqrt() / 100}")

    # Deterministic DCF anchors and MarketAnchored sensitivity for tests/revolving_credit/mc.rs.
    cal = ql.WeekendsOnly()

    def roll_wo(d: date) -> date:
        return cal.adjust(ql.Date(d.day, d.month, d.year), ql.ModifiedFollowing).to_date()

    val_mc = date(2025, 1, 1)
    q3 = [date(2025 + i // 4, 1 + 3 * (i % 4), 1) for i in range(13)]
    df3 = lambda d: math.exp(-0.03 * (d - val_mc).days / 360.0)  # noqa: E731
    surv3 = lambda d: math.exp(-0.02 * (d - val_mc).days / 365.0)  # noqa: E731
    drawn3, undrawn3 = 2_000_000.0, 3_000_000.0
    pv_det3 = sum(
        (drawn3 * 0.055 + drawn3 * 0.0050 + undrawn3 * 0.0025)
        * ((r - l).days / 360.0)
        * df3(roll_wo(r))
        * surv3(roll_wo(r))
        for l, r in pairwise(q3)
    ) + drawn3 * df3(roll_wo(q3[-1])) * surv3(roll_wo(q3[-1]))
    m36 = [date(2025 + i // 12, 1 + i % 12, 1) for i in range(37)]
    pv_det3 += sum(0.40 * drawn3 * 0.5 * (df3(l) + df3(r)) * (surv3(l) - surv3(r)) for l, r in pairwise(m36))
    print(f"mc_anchor_3y_market_anchored (deterministic DCF, USD) = {pv_det3:.6f}")

    q1 = [date(2025 + i // 4, 1 + 3 * (i % 4), 1) for i in range(5)]
    df1 = lambda d: math.exp(-0.04 * (d - val_mc).days / 360.0)  # noqa: E731
    u_fn = lambda d: 0.7 + (0.6 - 0.7) * math.exp(-0.4 * (d - val_mc).days / 365.0)  # noqa: E731
    pv_det1 = 0.0
    for l, r in pairwise(q1):
        t0, t1 = (l - val_mc).days / 365.0, (r - val_mc).days / 365.0
        u_avg = 0.7 - 0.1 * (math.exp(-0.4 * t0) - math.exp(-0.4 * t1)) / (0.4 * (t1 - t0))
        d_avg, und_avg = 10_000_000.0 * u_avg, 10_000_000.0 * (1.0 - u_avg)
        cf = (d_avg * 0.06 + und_avg * 0.0030 + d_avg * 0.0015 + 10_000_000.0 * 0.0010) * ((r - l).days / 360.0)
        mid = l + (r - l) // 2
        pv_det1 += cf * df1(roll_wo(r)) - 10_000_000.0 * (u_fn(r) - u_fn(l)) * df1(mid)
    pv_det1 += 10_000_000.0 * u_fn(q1[-1]) * df1(roll_wo(q1[-1]))
    print(f"mc_anchor_1y_convergence (OU-mean DCF, USD) = {pv_det1:.6f}")

    # 50k antithetic pairs for MarketAnchored sensitivity (pv_frozen vs pv_high_vol)
    p3 = [roll_wo(d) for d in q3]
    rng = np.random.default_rng(12345)
    n_pairs, n_steps = 50_000, 156
    horizon = (p3[-1] - val_mc).days / 365.0
    dt = horizon / n_steps
    z1 = rng.standard_normal((n_pairs, n_steps))
    z2 = rng.standard_normal((n_pairs, n_steps))
    zu_all = np.concatenate([z1, -z1], axis=0)
    zs_all = 0.8 * zu_all + 0.6 * np.concatenate([z2, -z2], axis=0)
    df_grid = np.exp(-0.03 * np.linspace(0.0, horizon, n_steps + 1) * (365.0 / 360.0))
    q_idx = [round(((d - val_mc).days / 365.0) / horizon * n_steps) for d in p3]
    for label, sig_u, iv in (("mc_pv_frozen", 0.0, 0.20), ("mc_pv_high_vol", 0.20, 0.30)):
        u_state = np.full(2 * n_pairs, 0.4)
        s_state = np.full(2 * n_pairs, 0.012)
        e_u = math.exp(-0.5 * dt)
        sd_u = sig_u * math.sqrt((1.0 - e_u * e_u) / 1.0)
        sig_s = iv * math.sqrt(0.012)
        u_hist, s_hist = [u_state.copy()], [s_state.copy()]
        for step in range(n_steps):
            u_state = np.clip(0.4 + (u_state - 0.4) * e_u + sd_u * zu_all[:, step], 0.0, 1.0)
            s_pos = np.maximum(s_state, 0.0)
            s_state = np.maximum(
                s_state + 0.5 * (0.012 - s_pos) * dt + sig_s * np.sqrt(s_pos * dt) * zs_all[:, step],
                0.0,
            )
            u_hist.append(u_state.copy())
            s_hist.append(s_state.copy())
        u_arr = np.stack(u_hist, axis=1)
        lam = np.stack(s_hist, axis=1) / 0.60
        cum_h = np.zeros_like(lam)
        cum_h[:, 1:] = np.cumsum(0.5 * (lam[:, :-1] + lam[:, 1:]) * dt, axis=1)
        surv = np.exp(-cum_h)
        pv_mc = np.zeros(2 * n_pairs)
        for q in range(1, 13):
            i0, i1 = q_idx[q - 1], q_idx[q]
            dt360 = (q3[q] - q3[q - 1]).days / 360.0
            d_q = 5_000_000.0 * u_arr[:, i0 : i1 + 1].mean(axis=1)
            pv_mc += (
                ((d_q * 0.060 + (5_000_000.0 - d_q) * 0.0025) * dt360 - 5_000_000.0 * (u_arr[:, i1] - u_arr[:, i0]))
                * df_grid[i1]
                * surv[:, i1]
            )
        pv_mc += 5_000_000.0 * u_arr[:, -1] * df_grid[-1] * surv[:, -1]
        dp = surv[:, :-1] - surv[:, 1:]
        pv_mc += np.sum(
            0.40 * 5_000_000.0 * 0.5 * (u_arr[:, :-1] + u_arr[:, 1:]) * 0.5 * (df_grid[:-1] + df_grid[1:]) * dp,
            axis=1,
        )
        pairs = 0.5 * (pv_mc[:n_pairs] + pv_mc[n_pairs:])
        print(
            f"{label} (USD, 50k antithetic pairs) = {pairs.mean():.2f} (SE={pairs.std(ddof=1) / math.sqrt(n_pairs):.2f})"
        )


if __name__ == "__main__":
    main()
