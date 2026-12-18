"""Reference worksheet for the two credit regression goldens (single-name CDS and CDX mezzanine tranche).

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_credit``.
The script imports no engine code. It reads the INPUTS of two fixtures under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens`` and
reads each fixture's ``expected`` and ``tolerances`` only to print the final
comparison table; it writes no file.

Reproduces:

- ``cds/usd_5y_cds_self_test.json`` ``expected``: npv, dv01, cs01 (3 fields).
- ``cds_tranche/cdx_ig_5y_3_7_mezz.json`` ``expected``: npv, par_spread,
  risky_pv01, dv01, cs01 (5 fields).

Method

- Discounting. The CDS case bootstraps its curve from the fixture's deposit and
  OIS quotes: T+2 spot on the Federal Reserve calendar, Modified Following
  ends, ACT/360, annual OIS periods paid two business days after the period
  end, the SOFR compound telescoped with the last observation frozen to the
  preceding one (one-day lockout on the SOFR calendar), one knot per quote at
  the last payment date, log-linear discount factors on ACT/365 time, each knot
  solved by 48 bisection steps. The CDX case reads the fixture's declared
  ``USD-OIS`` knots and interpolates them log-linearly with flat-forward
  extrapolation.
- Hazard rates. Piecewise-constant daily intensities are bootstrapped to the
  fixture's ``cds_quote`` par spreads, each by 48 bisection steps on
  ``[0, 0.2]``. A quote instrument pays its protection with no lag, accrues
  ACT/360 with coupons on the 20th of March, June, September and December
  adjusted Following on the Federal Reserve calendar, and rebates accrued
  premium at T+3.
- CDS. Daily default mass under a constant hazard and log-linear discount
  factor within each day, default payment two NYSE business days after the
  default date, premium accrued from the valuation date, coupon dates adjusted
  on the NYSE calendar.
- Tranche. Quarterly periods from the valuation date for five years, payment
  dates adjusted Following on the NYSE calendar, ACT/360. The expected tranche
  loss is the one-factor Gaussian copula with an exact finite-pool binomial
  loss distribution, integrated over the market factor by Gauss-Legendre
  quadrature, taken as the difference of two base tranches.
- DV01 and CS01 are central differences of the NPV under +/-1bp moves. The CDS
  DV01 moves the deposit and OIS quotes and refits the curve; the CDX DV01
  applies a +/-1bp continuous zero-rate shift (ACT/365) to the declared
  discount factors. CS01 moves every CDS quote by +/-1bp. Hazard rates are
  refitted in all four bumps.

Hard-coded values. None of the following is read from a fixture; each is a
constant in this file that mirrors the fixture or a production choice:

- The valuation date 2026-04-30, the notional 10,000,000 and the 100bp coupon.
- The quote instruments' accrual start 2026-03-20. It is the standard roll
  date preceding the valuation date and appears in neither fixture.
- The quote maturities: 20 June of 2027, 2029, 2031, 2033 and 2036 for the CDS
  case; 20 September 2026 followed by 20 June of 2027, 2029, 2031 and 2036 for
  the CDX case. They are assigned to the fixture's quotes in file order.
- The loss given default 0.6 (the CDS fixture states recovery 0.4; the tranche
  spec states none), the CDS maturity 2031-06-20, the two-day default
  settlement lag and the T+3 rebate date.
- The tranche terms: 3%-7% attachment, 125 names, base correlations 0.25 at 3%
  and 0.35 at 7%, twenty quarterly periods. The correlations are not read from
  the fixture's ``CDX.NA.IG.BASECORR`` curve, and the index hazard curve the
  fixture declares is not used: intensities come from its CDS quotes.
- The numerical budgets: 48 bisection steps, a 260-point Gauss-Legendre rule on
  ``[-11, 11]`` and the three-term series for the mean default time in a day.

Comparison. A field passes when ``|computed - expected| <= tolerance.abs`` or
``|computed - expected| / max(|expected|, 1e-12) <= tolerance.rel``, the rule of
``finstack-quant/valuations/tests/golden/tolerance.rs``. The CDX fields carry
``abs = 1e-9`` and ``rel = 5e-9``; npv, par_spread, risky_pv01, dv01 and cs01
all differ from the fixture by more than 1e-9 and pass on the relative
tolerance only (the script lists them). The three CDS fields pass on their
absolute tolerances.

Numbers produced with QuantLib 1.43 and NumPy 2.5.1 on Python 3.14. QuantLib
supplies date arithmetic and holiday calendars only.
"""

from collections.abc import Callable
from functools import cache
import json
import math
from pathlib import Path
import statistics

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
GOLDENS = ROOT / "finstack-quant/valuations/tests/golden/data/pricing/regression_goldens"
CDS_FIXTURE = GOLDENS / "cds/usd_5y_cds_self_test.json"
CDX_FIXTURE = GOLDENS / "cds_tranche/cdx_ig_5y_3_7_mezz.json"
CDX_DISCOUNT_CURVE_ID = "USD-OIS"

VALUATION = ql.Date(30, 4, 2026)
QUOTE_ACCRUAL_START = ql.Date(20, 3, 2026)
CDS_MATURITY = ql.Date(20, 6, 2031)
FED = ql.UnitedStates(ql.UnitedStates.FederalReserve)
NYSE = ql.UnitedStates(ql.UnitedStates.NYSE)
SOFR = ql.UnitedStates(ql.UnitedStates.SOFR)

NOTIONAL = 1e7
COUPON = 0.01
LOSS_GIVEN_DEFAULT = 0.6
POOL_NAMES = 125
ATTACHMENT = 0.03
DETACHMENT = 0.07
TRANCHE_WIDTH = 0.04
ATTACHMENT_CORRELATION = 0.25
DETACHMENT_CORRELATION = 0.35
TRANCHE_PERIODS = 20
BISECTION_STEPS = 48
QUADRATURE_ORDER = 260
QUADRATURE_HALF_WIDTH = 11
REL_DENOM_MIN = 1e-12
EXPECTED_CASES = 2
EXPECTED_FIELDS = 8

NORMAL = statistics.NormalDist()
_RAW_NODES, _RAW_WEIGHTS = np.polynomial.legendre.leggauss(QUADRATURE_ORDER)
FACTOR_NODES = _RAW_NODES * QUADRATURE_HALF_WIDTH
FACTOR_WEIGHTS = _RAW_WEIGHTS * (QUADRATURE_HALF_WIDTH * np.exp(-FACTOR_NODES * FACTOR_NODES / 2) / np.sqrt(2 * np.pi))

Curve = Callable[..., np.ndarray]


def bisect(function: Callable[[float], float], low: float = 0.0, high: float = 0.2) -> float:
    """Root of an increasing function on ``[low, high]`` after a fixed 48 bisection steps."""
    for _ in range(BISECTION_STEPS):
        middle = (low + high) * 0.5
        if function(middle) < 0:
            low = middle
        else:
            high = middle
    return (high + low) * 0.5


def market_data(fixture: dict) -> list[dict]:
    """Market quotes declared by a fixture's calibration envelope."""
    return fixture["market"]["envelope"]["market_data"]


def cds_spreads(fixture: dict) -> np.ndarray:
    """Par CDS spreads in basis points, in the fixture's file order."""
    return np.array([row["spread_bp"] for row in market_data(fixture) if row["kind"] == "cds_quote"])


def log_linear_curve(times: list[float] | np.ndarray, factors: list[float] | np.ndarray) -> Curve:
    """Discount curve taking days from the valuation date.

    Args:
        times: Knot times in ACT/365 years.
        factors: Discount factors at the knots.

    Returns:
        A function of day counts, log-linear between knots and extended beyond
        the last knot at the last segment's forward rate.
    """

    def curve(days: object) -> np.ndarray:
        years = np.asarray(days) / 365
        return np.exp(
            np.interp(years, times, np.log(factors))
            + np.maximum(years - times[-1], 0) * np.log(factors[-1] / factors[-2]) / (times[-1] - times[-2])
        )

    return curve


def declared_discount_curve(fixture: dict) -> Curve:
    """Log-linear curve through the ``USD-OIS`` knots the CDX fixture declares."""
    (declared,) = [
        curve
        for curve in fixture["market"]["envelope"]["prior_market"]
        if curve["kind"] == "discount_curve" and curve["id"] == CDX_DISCOUNT_CURVE_ID
    ]
    times, factors = np.array(declared["knot_points"]).T
    return log_linear_curve(times, factors)


def shifted_curve(curve: Curve, shift_bp: int) -> Curve:
    """Curve after a continuous ACT/365 zero-rate shift given in basis points."""

    def shifted(days: object) -> np.ndarray:
        return curve(days) * np.exp(-np.asarray(days) * shift_bp / 3650000)

    return shifted


@cache
def premium_schedule(days: int, traded: bool) -> tuple:
    """Daily default grid and premium schedule of a CDS ending ``days`` after the valuation date.

    Args:
        days: Calendar days from the valuation date to the maturity.
        traded: True for the fixture's trade (NYSE calendar, accrual from the
            valuation date, default paid two business days later); False for a
            quote instrument (Federal Reserve calendar, accrual from
            2026-03-20, default paid on the day).

    Returns:
        Day offsets discounting the start and the end of each daily default
        interval, days of premium accrued at a mid-day default, coupon payment
        offsets, period ends, accrual days per period, the T+3 rebate offset
        and the rebated accrual days.
    """
    calendar = NYSE if traded else FED
    start = 0 if traded else QUOTE_ACCRUAL_START - VALUATION
    maturity = VALUATION + days
    coupons = [
        ql.Date(20, month, year)
        for year in range(2026, maturity.year() + 1)
        for month in (3, 6, 9, 12)
        if VALUATION < ql.Date(20, month, year) <= maturity
    ]
    pay = np.array([calendar.adjust(date) - VALUATION for date in coupons])
    ends = pay.copy()
    ends[-1] = days + 1
    starts = np.r_[start, ends[:-1]]
    day = np.arange(1, days + 1)
    accrued = day - starts[np.searchsorted(ends, day, side="right")] + 0.5
    rebate_day = calendar.advance(VALUATION, 3, ql.Days) - VALUATION
    if traded:
        interval_start = interval_end = np.array([
            calendar.advance(VALUATION + int(offset), 2, ql.Days) - VALUATION for offset in day
        ])
    else:
        interval_start, interval_end = day - 1, day
    return interval_start, interval_end, accrued, pay, ends, ends - starts, rebate_day, 1 - start


def cds_legs(days: int, curve: Curve, traded: bool = False) -> Callable[[np.ndarray], tuple[float, float]]:
    """Protection and premium legs of a CDS as a function of its daily hazards.

    For a piecewise-constant hazard and a log-linear discount factor the daily
    default mass is exponential, and its mean time within the day follows the
    series of ``1/z - 1/expm1(z)``. ACT/360 accrual on default carries the
    additional half day.

    Args:
        days: Calendar days from the valuation date to the maturity.
        curve: Discount curve taking day offsets.
        traded: Selects the trade's conventions over a quote instrument's.

    Returns:
        A function mapping daily hazards to the protection-leg value per unit
        notional and the risky annuity per unit coupon.
    """
    interval_start, interval_end, accrued, pay, ends, accrual_days, rebate_day, rebate = premium_schedule(days, traded)
    start_factors = curve(interval_start)
    log_ratio = np.log(start_factors / curve(interval_end))
    weights = accrual_days / 360 * curve(pay)

    def legs(hazard: np.ndarray) -> tuple[float, float]:
        z = hazard + log_ratio
        survival = np.exp(-np.r_[0, np.cumsum(hazard)])
        mass = survival[:-1] * start_factors * hazard * (-np.expm1(-z) / z)
        annuity = (
            survival[ends - 1] @ weights
            - rebate / 360 * curve(rebate_day)
            + mass @ (accrued + 0.5 - z / 12 + z**3 / 720) / 360
        )
        return mass.sum() * LOSS_GIVEN_DEFAULT, annuity

    return legs


def extend_hazard(hazard: np.ndarray, days: int, annual: float) -> np.ndarray:
    """Daily hazards extended to ``days`` at a constant annual ACT/365 intensity."""
    return np.r_[hazard, np.full(days - len(hazard), annual / 365)]


def quote_residual(
    legs: Callable[[np.ndarray], tuple[float, float]], hazard: np.ndarray, days: int, spread_bp: float
) -> Callable[[float], float]:
    """Value of a par CDS quote as a function of the intensity of its last segment."""

    def residual(annual: float) -> float:
        protection, annuity = legs(extend_hazard(hazard, days, annual))
        return protection - spread_bp * annuity / 10000

    return residual


def bootstrap_hazard(spreads_bp: np.ndarray, curve: Curve, index: bool) -> np.ndarray:
    """Daily hazards repricing the par CDS quotes.

    Quote instruments pay protection with no lag. The index's first quote (3M)
    rolls to 20 September 2026.

    Args:
        spreads_bp: Par spreads in basis points, shortest maturity first.
        curve: Discount curve taking day offsets.
        index: True for the CDX quote set, False for the single-name set.

    Returns:
        One hazard per calendar day out to the last quote's maturity.
    """
    years = [2027, 2029, 2031, 2036] if index else [2027, 2029, 2031, 2033, 2036]
    pillars = [ql.Date(20, 6, year) - VALUATION for year in years]
    if index:
        pillars = [ql.Date(20, 9, 2026) - VALUATION, *pillars]
    hazard = np.array([])
    for spread_bp, days in zip(spreads_bp, pillars, strict=True):
        annual = bisect(quote_residual(cds_legs(days, curve), hazard, days, spread_bp))
        hazard = extend_hazard(hazard, days, annual)
    return hazard


def expected_base_loss(default_probability: np.ndarray, correlation: float, detachment: float) -> np.ndarray:
    """Expected loss of the ``[0, detachment]`` base tranche as a fraction of the pool.

    Conditions on a standard normal market factor, sums the exact finite-pool
    binomial shortfall below the detachment and integrates with Gauss-Legendre.

    Args:
        default_probability: Cumulative default probability per date.
        correlation: Gaussian copula asset correlation of the base tranche.
        detachment: Detachment point as a fraction of the pool notional.

    Returns:
        Expected base-tranche loss per date.
    """
    threshold = (
        np.vectorize(NORMAL.inv_cdf)(default_probability)[:, None] - np.sqrt(correlation) * FACTOR_NODES
    ) / np.sqrt(1 - correlation)
    conditional = np.vectorize(NORMAL.cdf)(threshold)
    shortfall = np.zeros_like(conditional)
    for defaults in range(math.ceil(detachment * POOL_NAMES / LOSS_GIVEN_DEFAULT)):
        shortfall += (
            math.comb(POOL_NAMES, defaults)
            * conditional**defaults
            * (1 - conditional) ** (POOL_NAMES - defaults)
            * (detachment - LOSS_GIVEN_DEFAULT * defaults / POOL_NAMES)
        )
    return detachment - shortfall @ FACTOR_WEIGHTS


def tranche_values(hazard: np.ndarray, curve: Curve) -> dict[str, float]:
    """NPV (USD), par spread (bp) and risky PV01 (USD per bp) of the 3%-7% tranche, protection bought."""
    dates = [VALUATION + ql.Period(period * 3, ql.Months) for period in range(TRANCHE_PERIODS + 1)]
    pay = np.array([NYSE.adjust(date) - VALUATION for date in dates[1:]])
    offsets = np.array([date - VALUATION for date in dates])
    cumulative_hazard = np.r_[0, np.cumsum(hazard)][offsets]
    period_hazard = np.diff(cumulative_hazard)
    default_time = 1 / period_hazard - 1 / np.expm1(period_hazard)
    default_probability = -np.expm1(-cumulative_hazard[1:])
    loss = np.r_[
        0,
        (
            expected_base_loss(default_probability, DETACHMENT_CORRELATION, DETACHMENT)
            - expected_base_loss(default_probability, ATTACHMENT_CORRELATION, ATTACHMENT)
        )
        / TRANCHE_WIDTH,
    ]
    protection = np.diff(loss) @ curve(offsets[:-1] + np.rint(np.diff(offsets) * default_time))
    annuity = (np.diff(offsets) / 360 * (1 - loss[:-1] - (1 - default_time) * np.diff(loss))) @ curve(pay)
    return {
        "npv": NOTIONAL * (protection - COUPON * annuity),
        "par_spread": 10000 * protection / annuity,
        "risky_pv01": 1000 * annuity,
    }


def deposit_residual(spot_days: int, end_days: int, rate: float) -> Callable[[Curve], float]:
    """Par condition of an ACT/360 deposit from spot to its end date."""

    def residual(curve: Curve) -> float:
        return curve(spot_days) - curve(end_days) * (1 + rate * (end_days - spot_days) / 360)

    return residual


def ois_residual(starts: list, ends: list, rate: float) -> tuple[Callable[[Curve], float], ql.Date]:
    """Par condition of an OIS and the date of its last payment.

    Each period pays two Federal Reserve business days after its end. The SOFR
    compound telescopes to the lockout date, one SOFR business day before the
    period end; the remaining days accrue at the preceding observation.

    Args:
        starts: Period start dates.
        ends: Period end dates.
        rate: Fixed rate as a decimal, ACT/360.

    Returns:
        The residual as a function of a discount curve, and the last payment date.
    """
    lockouts = [SOFR.advance(end, -1, ql.Days) for end in ends]
    previous = [SOFR.advance(lockout, -1, ql.Days) for lockout in lockouts]
    payments = [FED.advance(end, 2, ql.Days) for end in ends]
    start_days, end_days, lockout_days, previous_days, payment_days = [
        np.array([date - VALUATION for date in dates]) for dates in [starts, ends, lockouts, previous, payments]
    ]

    def residual(curve: Curve) -> float:
        compounded = (
            curve(start_days)
            / curve(lockout_days)
            * (
                1
                + np.expm1(np.log(curve(previous_days) / curve(lockout_days)))
                * (end_days - lockout_days)
                / (lockout_days - previous_days)
            )
        )
        return curve(payment_days) @ (compounded - 1 - rate * (end_days - start_days) / 360)

    return residual, payments[-1]


def knot_residual(
    residual: Callable[[Curve], float], times: list[float], factors: list[float]
) -> Callable[[float], float]:
    """Instrument residual as a function of minus the log of the trial last discount factor."""

    def trial(log_factor: float) -> float:
        return residual(log_linear_curve(times, [*factors, np.exp(-log_factor)]))

    return trial


def bootstrap_ois(fixture: dict, shift_bp: int = 0) -> Curve:
    """Discount curve refitted to the fixture's deposit and OIS quotes, each moved by ``shift_bp``."""
    spot = FED.advance(VALUATION, 2, ql.Days)
    times = [0.0]
    factors = [1.0]
    for row in market_data(fixture):
        if row["kind"] != "rate_quote":
            continue
        rate = row["rate"] + shift_bp * 1e-4
        tenor = row["pillar"]["tenor"]
        count = tenor["count"]
        unit = tenor["unit"]
        if unit == "weeks":
            final = FED.adjust(spot + 7 * count, ql.ModifiedFollowing)
            residual = deposit_residual(spot - VALUATION, final - VALUATION, rate)
        else:
            ends = [
                FED.adjust(spot + ql.Period(step, ql.Years if unit == "years" else ql.Months), ql.ModifiedFollowing)
                for step in (range(1, count + 1) if unit == "years" else [count])
            ]
            residual, final = ois_residual([spot, *ends[:-1]], ends, rate)
        times.append((final - VALUATION) / 365)
        factors.append(math.exp(-bisect(knot_residual(residual, times, factors), 0, 1)))
    return log_linear_curve(times, factors)


def base_values(fixture: dict, index: bool, rate_shift_bp: int, spread_shift_bp: int) -> dict[str, float]:
    """Values of a fixture's trade after bumping rates and CDS quotes and refitting hazards.

    Args:
        fixture: Parsed golden fixture.
        index: True for the CDX tranche, False for the single-name CDS.
        rate_shift_bp: Whole basis points added to the discount curve (quotes
            for the CDS, zero rates for the CDX).
        spread_shift_bp: Whole basis points added to every CDS quote.

    Returns:
        The NPV in USD and, for the tranche, par spread and risky PV01.
    """
    if index:
        curve = shifted_curve(declared_discount_curve(fixture), rate_shift_bp)
    else:
        curve = bootstrap_ois(fixture, rate_shift_bp)
    hazard = bootstrap_hazard(cds_spreads(fixture) + spread_shift_bp, curve, index)
    if index:
        return tranche_values(hazard, curve)
    days = CDS_MATURITY - VALUATION
    protection, annuity = cds_legs(days, curve, True)(hazard[:days])
    return {"npv": NOTIONAL * (protection - COUPON * annuity)}


def reference_values(fixture: dict, index: bool) -> dict[str, float]:
    """Base values plus central-difference DV01 and CS01 (USD per basis point)."""
    values = base_values(fixture, index, 0, 0)
    values["dv01"] = (base_values(fixture, index, 1, 0)["npv"] - base_values(fixture, index, -1, 0)["npv"]) / 2
    values["cs01"] = (base_values(fixture, index, 0, 1)["npv"] - base_values(fixture, index, 0, -1)["npv"]) / 2
    return {metric: float(value) for metric, value in values.items()}


def compare(fixture: dict, computed: dict[str, float]) -> list[tuple]:
    """One row per expected field, judged by the golden runner's tolerance rule.

    Args:
        fixture: Parsed golden fixture; its ``expected`` and ``tolerances``
            are read here and nowhere else.
        computed: Reference values keyed by metric.

    Returns:
        Rows of fixture name, metric, expected, computed, absolute difference,
        pass flag and whether the pass rests on the relative tolerance alone.

    Raises:
        ValueError: If a tolerance entry has neither ``abs`` nor ``rel``.
    """
    name = fixture["metadata"]["name"]
    rows = []
    for metric, raw_expected in fixture["expected"].items():
        expected = float(raw_expected)
        value = float(computed[metric])
        tolerance = fixture["tolerances"][metric]
        if "abs" not in tolerance and "rel" not in tolerance:
            raise ValueError(f"{name}.{metric}: tolerance has neither abs nor rel")
        abs_diff = abs(value - expected)
        rel_diff = abs_diff / max(abs(expected), REL_DENOM_MIN)
        abs_pass = "abs" in tolerance and abs_diff <= float(tolerance["abs"])
        rel_pass = "rel" in tolerance and rel_diff <= float(tolerance["rel"])
        rows.append((name, metric, expected, value, abs_diff, abs_pass or rel_pass, rel_pass and not abs_pass))
    return rows


def report(rows: list[tuple], cases: int) -> None:
    """Print the comparison table and exit non-zero unless every expected field passes.

    Args:
        rows: Rows from :func:`compare`.
        cases: Number of fixtures compared.

    Raises:
        SystemExit: With status 1 if a field fails or the case or field count
            differs from the count this worksheet covers.
    """
    print()
    print("Comparison with fixture `expected` (pass: abs diff <= tolerance.abs or rel diff <= tolerance.rel)")
    print(f"{'fixture':<28} {'metric':<32} {'expected':>24} {'computed':>24} {'abs diff':>10} result")
    for name, metric, expected, value, abs_diff, passed, _ in rows:
        print(
            f"{name:<28} {metric:<32} {expected!r:>24} {value!r:>24} {abs_diff:>10.3e} {'PASS' if passed else 'FAIL'}"
        )
    rel_only = [f"{name}.{metric}" for name, metric, _, _, _, _, by_rel in rows if by_rel]
    print(f"passed on the relative tolerance only ({len(rel_only)}): {', '.join(rel_only) or 'none'}")
    passed_count = sum(1 for row in rows if row[5])
    print(f"{cases} cases, {len(rows)} fields, {passed_count} PASS, {len(rows) - passed_count} FAIL")
    if passed_count != len(rows) or cases != EXPECTED_CASES or len(rows) != EXPECTED_FIELDS:
        print(f"FAILED: expected {EXPECTED_CASES} cases and {EXPECTED_FIELDS} fields, all passing")
        raise SystemExit(1)


def main() -> None:
    """Print the reference values of both fixtures, then the comparison table."""
    rows = []
    for path, index in [(CDX_FIXTURE, True), (CDS_FIXTURE, False)]:
        fixture = json.loads(path.read_text())
        values = reference_values(fixture, index)
        print(f"{fixture['metadata']['name']} reference values")
        units = {"npv": "USD", "par_spread": "bp", "risky_pv01": "USD per bp of coupon"}
        for metric, value in values.items():
            print(f"  {metric} [{units.get(metric, 'USD per bp')}] = {value!r}")
        rows.extend(compare(fixture, values))
    report(rows, cases=2)


if __name__ == "__main__":
    main()
