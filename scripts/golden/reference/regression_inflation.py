"""Reference worksheet for the three inflation regression goldens (two zero-coupon swaps, one linked bond).

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_inflation``.
The script imports no engine code. It reads the INPUTS of three fixtures under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens`` and
reads each fixture's ``expected`` and ``tolerances`` only to print the final
comparison table; it writes no file.

Reproduces the ``expected`` block of (12 fields):

- ``inflation_swap/inflation_zc_swap_5y.json``: npv, par_rate, dv01,
  inflation01.
- ``inflation_linked_bond/inflation_linked_bond_5y.json``: npv, dv01,
  index_ratio, real_yield, real_duration, breakeven_inflation.
- ``inflation_swap/usd_5y_zcis_self_test.json``: npv, dv01.

Method. All arithmetic is 48-digit decimal; results are converted to double
precision only for printing and comparison. Time is ACT/365 from the
valuation date.

- Curves. Discount factors and CPI levels are interpolated log-linearly
  between the declared knots. The two declared-market cases share one market:
  the script takes the ``US-CPI`` and ``USD-OIS`` knots from the swap fixture
  and the CPI fixings from the bond fixture, and raises if the bond fixture
  declares different knots.
- Reference CPI. Three-month lag with linear interpolation between the two
  bracketing monthly values by day of month. A monthly value is the published
  fixing when the fixture has one, otherwise the CPI curve at the first of
  the month (ACT/365 from the curve's base date 2024-01-15).
- Declared-market swap, fixed rate paid: ``N * DF(T) * (I(T)/I0 - (1+K)^5)``;
  the par rate is ``(I(T)/I0)^(1/5) - 1``. DV01 is the closed-form central
  difference of a +/-1bp continuous zero-rate shift. Inflation01 is the
  central difference under a +/-1bp move of every CPI knot's annually
  compounded zero inflation rate measured from the curve's base level.
- Linked bond. Semiannual 1.25% real coupons on the 15th of January and July
  with a short final period to 2031-04-30, ACT/365 accrual, payment dates
  adjusted Following on the NYSE calendar (QuantLib), each cashflow scaled by
  reference CPI over the base CPI. DV01 is the central difference of a
  +/-1bp continuous zero-rate shift. The real yield solves the quoted clean
  price plus accrued by twelve Newton steps on semiannually compounded
  discounting at the adjusted payment times; real duration is its central
  difference; breakeven is the nominal semiannual-equivalent five-year
  discount rate over the real yield.
- Calibrated swap, fixed rate received. The discount curve is bootstrapped
  from the fixture's deposit and OIS quotes: T+2 spot on the Federal Reserve
  calendar, Modified Following ends, ACT/360, annual OIS periods paid two
  business days after the period end, the SOFR compound telescoped with a
  one-day lockout (SOFR calendar), one knot per quote, log-linear in days,
  each knot solved by a secant-type iteration to 1e-37. The NPV is
  ``N * DF(5Y) * ((1+K)^5 - (1+par)^5)`` with the par rate read from the
  fixture's five-year inflation quote.

Hard-coded values that mirror the fixtures and are not read from them: the
valuation date 2026-04-30, the maturity 2031-04-30, the CPI base date
2024-01-15 and the curve and bond base CPI 300; the notionals 1,000,000
(declared market) and 10,000,000 (calibrated); the fixed rates 2.25% and
2.2%; the bond's 12,500 annual coupon amount, its coupon dates and its clean
price 1,012,500 (101.25%). The declared-market swap's base index
312.49179121221636 IS read from that fixture's ``spec.base_cpi``; the
original worksheet carried it as a literal of the same digits and the results
are bit-identical. Numerical budgets fixed in this file: twelve Newton steps
for the real yield, at most seven iterations per bootstrap knot.

Comparison. A field passes when ``|computed - expected| <= tolerance.abs`` or
``|computed - expected| / max(|expected|, 1e-12) <= tolerance.rel``, the rule of
``finstack-quant/valuations/tests/golden/tolerance.rs``.

Numbers produced with QuantLib 1.43 on Python 3.14. QuantLib supplies date
arithmetic and holiday calendars only.
"""

from calendar import monthrange
from collections.abc import Callable
from datetime import date
from decimal import Decimal, getcontext
from itertools import pairwise
import json
from pathlib import Path

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
GOLDENS = ROOT / "finstack-quant/valuations/tests/golden/data/pricing/regression_goldens"
DECIMAL_PRECISION = 48
VALUATION = date(2026, 4, 30)
MATURITY = date(2031, 4, 30)
CPI_BASE_DATE = date(2024, 1, 15)
CURVE_BASE_CPI = 300
BP = Decimal(".0001")
NOTIONAL = Decimal(1_000_000)
SWAP_FIXED_GROWTH = Decimal("1.0225")
BOND_ANNUAL_COUPON = Decimal(12500)
BOND_CLEAN_PRICE = Decimal(1012500)
CALIBRATED_NOTIONAL = Decimal("1e7")
CALIBRATED_FIXED_GROWTH = Decimal("1.022")
YIELD_NEWTON_STEPS = 12
KNOT_ITERATIONS = 7
KNOT_BUMP = Decimal("1e-12")
KNOT_TOLERANCE = Decimal("1e-37")
NYSE = ql.UnitedStates(ql.UnitedStates.NYSE)
FED = ql.UnitedStates(ql.UnitedStates.FederalReserve)
SOFR = ql.UnitedStates(ql.UnitedStates.SOFR)
QL_VALUATION = ql.Date(30, 4, 2026)
PERIOD_UNITS = {"weeks": ql.Weeks, "months": ql.Months, "years": ql.Years}
REL_DENOM_MIN = 1e-12
EXPECTED_CASES = 3
EXPECTED_FIELDS = 12

Knots = list[tuple]


def load(name: str) -> dict:
    """Parse the inflation fixture with the given stem, keeping floats as decimals."""
    return json.loads(next(GOLDENS.glob("inflation_*/" + name + ".json")).read_text(), parse_float=Decimal)


def years(day: date) -> Decimal:
    """ACT/365 time from the valuation date."""
    return Decimal((day - VALUATION).days) / 365


def log_linear(curve: Knots, time: Decimal, zero_shift: Decimal = Decimal(0)) -> Decimal:
    """Log-linear interpolation of a curve, times a continuous zero-rate shift factor.

    Args:
        curve: Knots as (time, value) pairs in increasing time.
        time: Time at which to interpolate.
        zero_shift: Continuous rate whose growth over ``time`` multiplies the result.

    Returns:
        The interpolated value.

    Raises:
        ValueError: If ``time`` lies outside the knots.
    """
    for (left, left_value), (right, right_value) in pairwise(curve):
        if left <= time <= right:
            return (
                left_value * (right_value / left_value) ** ((time - left) / (right - left)) * (zero_shift * time).exp()
            )
    raise ValueError(time)


def shifted_cpi_curve(cpi_curve: Knots, rate_shift: Decimal) -> Knots:
    """CPI knots after moving each knot's annually compounded zero inflation rate by ``rate_shift``."""
    return [
        (
            time,
            CURVE_BASE_CPI * ((value / CURVE_BASE_CPI) ** (1 / time) + rate_shift) ** time if time else value,
        )
        for time, value in cpi_curve
    ]


def reference_cpi(day: date, cpi_curve: Knots, fixings: dict, rate_shift: Decimal = Decimal(0)) -> Decimal:
    """Reference CPI for a date: three-month lag, linear by day of month.

    Args:
        day: Date the index is referenced on.
        cpi_curve: Declared CPI knots, ACT/365 from the CPI base date.
        fixings: Published monthly CPI values keyed by first of month.
        rate_shift: Move of the zero inflation rate applied to projected months.

    Returns:
        The interpolated reference index.
    """
    lagged_month = day.year * 12 + day.month - 4

    def monthly(month_index: int) -> Decimal:
        month_start = date(month_index // 12, month_index % 12 + 1, 1)
        if month_start in fixings:
            return fixings[month_start]
        return log_linear(shifted_cpi_curve(cpi_curve, rate_shift), Decimal((month_start - CPI_BASE_DATE).days) / 365)

    weight = Decimal(day.day - 1) / monthrange(day.year, day.month)[1]
    return (1 - weight) * monthly(lagged_month) + weight * monthly(lagged_month + 1)


def swap_values(base_cpi: Decimal, cpi_curve: Knots, ois_curve: Knots, fixings: dict) -> dict[str, Decimal]:
    """NPV, par rate, DV01 and inflation01 of the declared-market zero-coupon swap, fixed rate paid."""
    tenor = years(MATURITY)
    growth = reference_cpi(MATURITY, cpi_curve, fixings) / base_cpi
    value = NOTIONAL * log_linear(ois_curve, tenor) * (growth - SWAP_FIXED_GROWTH**5)
    return {
        "npv": value,
        "par_rate": growth ** Decimal(".2") - 1,
        "dv01": value * ((-BP * tenor).exp() - (BP * tenor).exp()) / 2,
        "inflation01": NOTIONAL
        * log_linear(ois_curve, tenor)
        * (reference_cpi(MATURITY, cpi_curve, fixings, BP) - reference_cpi(MATURITY, cpi_curve, fixings, -BP))
        / base_cpi
        / 2,
    }


def bond_values(cpi_curve: Knots, ois_curve: Knots, fixings: dict) -> dict[str, Decimal]:
    """NPV, DV01, index ratio, real yield, real duration and breakeven of the linked bond."""
    tenor = years(MATURITY)
    dates = [date(2026 + period // 2, 1 + 6 * (period % 2), 15) for period in range(11)] + [MATURITY]
    cashflows = []
    for start, end in pairwise(dates):
        pay = NYSE.adjust(ql.Date(end.day, end.month, end.year), ql.Following).to_date()
        amount = BOND_ANNUAL_COUPON * (end - start).days / 365 + (NOTIONAL if end == MATURITY else 0)
        cashflows.append((years(pay), amount, reference_cpi(end, cpi_curve, fixings) / CURVE_BASE_CPI))

    def nominal_value(zero_shift: Decimal) -> Decimal:
        return sum(
            amount * ratio * log_linear(ois_curve, time) * (-zero_shift * time).exp()
            for time, amount, ratio in cashflows
        )

    def real_value(real_yield: Decimal) -> Decimal:
        return sum(amount / (1 + real_yield / 2) ** (2 * time) for time, amount, _ in cashflows)

    dirty = BOND_CLEAN_PRICE + BOND_ANNUAL_COUPON * (VALUATION - dates[0]).days / 365
    real_yield = Decimal(".01")
    for _ in range(YIELD_NEWTON_STEPS):
        real_yield -= (real_value(real_yield) - dirty) / (
            (real_value(real_yield + BP) - real_value(real_yield - BP)) / (2 * BP)
        )
    return {
        "npv": nominal_value(0),
        "dv01": (nominal_value(BP) - nominal_value(-BP)) / 2,
        "index_ratio": reference_cpi(VALUATION, cpi_curve, fixings) / CURVE_BASE_CPI,
        "real_yield": real_yield,
        "real_duration": (real_value(real_yield - BP) - real_value(real_yield + BP)) / (2 * BP * dirty),
        "breakeven_inflation": log_linear(ois_curve, tenor) ** (-1 / tenor) / (1 + real_yield / 2) ** 2 - 1,
    }


def knot_discount(knots: Knots, day: ql.Date) -> Decimal:
    """Discount factor on a date from knots keyed by days after the valuation date, log-linear.

    Args:
        knots: (days, discount factor) pairs in increasing days.
        day: Date to discount from.

    Returns:
        The interpolated discount factor.

    Raises:
        ValueError: If the date lies outside the knots.
    """
    days = day - QL_VALUATION
    for (left, left_factor), (right, right_factor) in pairwise(knots):
        if left <= days <= right:
            return left_factor * (right_factor / left_factor) ** (Decimal(days - left) / (right - left))
    raise ValueError(day)


def float_factor(knots: Knots, start: ql.Date, end: ql.Date) -> Decimal:
    """Compounded SOFR growth minus one over a period, with a one-day lockout.

    The compound telescopes to the lockout date, one SOFR business day before
    the period end; the remaining days accrue at the preceding observation.
    """
    lockout = SOFR.advance(end, -1, ql.Days)
    previous = SOFR.advance(lockout, -1, ql.Days)
    return (
        knot_discount(knots, start)
        / knot_discount(knots, lockout)
        * (
            1
            + (knot_discount(knots, previous) / knot_discount(knots, lockout) - 1)
            * (end - lockout)
            / (lockout - previous)
        )
        - 1
    )


def deposit_residual(knots: Knots, spot: ql.Date, end: ql.Date, quote: Decimal) -> Callable[[], Decimal]:
    """Par condition of an ACT/360 deposit on the current knots."""

    def residual() -> Decimal:
        return knot_discount(knots, spot) - (1 + quote * (end - spot) / 360) * knot_discount(knots, end)

    return residual


def swap_residual(knots: Knots, schedule: list, quote: Decimal) -> Callable[[], Decimal]:
    """Par condition of an OIS on the current knots, each period paid two business days after its end."""

    def residual() -> Decimal:
        return sum(
            (float_factor(knots, start, end) - quote * (end - start) / 360)
            * knot_discount(knots, FED.advance(end, 2, ql.Days))
            for start, end in pairwise(schedule)
        )

    return residual


def bootstrap_ois(fixture: dict) -> Knots:
    """Discount knots fitted to the fixture's deposit and OIS quotes, printing each knot as it is solved."""
    spot = FED.advance(QL_VALUATION, 2, ql.Days)
    knots: Knots = [(0, Decimal(1))]
    for item in fixture["market"]["envelope"]["market_data"]:
        if item["kind"] != "rate_quote":
            continue
        quote = item["rate"]
        tenor = item["pillar"]["tenor"]
        end = FED.adjust(spot + ql.Period(tenor["count"], PERIOD_UNITS[tenor["unit"]]), ql.ModifiedFollowing)
        if item["type"] == "deposit":
            pivot = end
            residual = deposit_residual(knots, spot, end, quote)
        else:
            pivot = FED.advance(end, 2, ql.Days)
            schedule = [
                spot,
                *[
                    FED.adjust(spot + ql.Period(year, ql.Years), ql.ModifiedFollowing)
                    for year in range(1, tenor["count"])
                    if tenor["unit"] == "years"
                ],
                end,
            ]
            residual = swap_residual(knots, schedule, quote)
        factor = (-quote * (pivot - QL_VALUATION) / 365).exp()
        knots.append((pivot - QL_VALUATION, factor))
        for _ in range(KNOT_ITERATIONS):
            knots[-1] = (pivot - QL_VALUATION, factor + KNOT_BUMP)
            bumped = residual()
            knots[-1] = (pivot - QL_VALUATION, factor)
            current = residual()
            if abs(current) < KNOT_TOLERANCE:
                break
            factor -= current * KNOT_BUMP / (bumped - current)
        print(
            f"  OIS knot {item['id']}: date {pivot}, discount factor {float(factor)!r}, residual {float(residual())!r}"
        )
    return knots


def calibrated_swap_values(fixture: dict) -> dict[str, Decimal]:
    """NPV and DV01 of the calibrated zero-coupon swap, fixed rate received."""
    tenor = years(MATURITY)
    discount = knot_discount(bootstrap_ois(fixture), ql.Date(30, 4, 2031))
    print("  5Y discount factor (48 digits) =", discount)
    par_rate = next(
        row["inflation_swap"]["rate"]
        for row in fixture["market"]["envelope"]["market_data"]
        if row["kind"] == "inflation_quote" and row["inflation_swap"]["maturity"] == "2031-04-30"
    )
    value = CALIBRATED_NOTIONAL * discount * (CALIBRATED_FIXED_GROWTH**5 - (1 + par_rate) ** 5)
    return {"npv": value, "dv01": value * ((-BP * tenor).exp() - (BP * tenor).exp()) / 2}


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
    """Print the reference values of the three inflation fixtures, then the comparison table.

    Raises:
        ValueError: If the bond fixture's declared curves differ from the swap fixture's.
    """
    getcontext().prec = DECIMAL_PRECISION
    bond = load("inflation_linked_bond_5y")
    swap = load("inflation_zc_swap_5y")
    calibrated = load("usd_5y_zcis_self_test")
    cpi_curve, ois_curve = [curve["knot_points"] for curve in swap["market"]["envelope"]["prior_market"][:2]]
    if [curve["knot_points"] for curve in bond["market"]["envelope"]["prior_market"][:2]] != [cpi_curve, ois_curve]:
        raise ValueError("reference assumes the bond and swap fixtures declare the same CPI and OIS knots")
    fixings = {
        date.fromisoformat(row["reference_month"]): row["value"]
        for row in bond["market"]["envelope"]["market_data"][0]["observations"]
    }
    base_cpi = swap["instrument"]["instrument"]["spec"]["base_cpi"]
    results = [
        (swap, swap_values(base_cpi, cpi_curve, ois_curve, fixings)),
        (bond, bond_values(cpi_curve, ois_curve, fixings)),
    ]
    print(f"{calibrated['metadata']['name']} calibration")
    results.append((calibrated, calibrated_swap_values(calibrated)))
    rows = []
    for fixture, decimals in results:
        values = {metric: float(value) for metric, value in decimals.items()}
        print(f"{fixture['metadata']['name']} reference values (USD; dv01 and inflation01 per bp; rates as decimals)")
        for metric, value in values.items():
            print(f"  {metric} = {value!r}")
        rows.extend(compare(fixture, values))
    report(rows, len(results))


if __name__ == "__main__":
    main()
