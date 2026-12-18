"""Hand-built reference values for four interest-rate regression fixtures.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_ir``.

The script reads each fixture's INPUTS (trade terms, quotes and declared
curves), recomputes the stored metrics without the engine, and prints one row
per expected field. A fixture's ``expected`` and ``tolerances`` blocks are read
only to print that final comparison; no calculation uses them. Nothing is
written. The script exits non-zero when a field fails.

Reproduces (17 fields in 4 fixtures, all under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens/``):

- ``ir_future/sofr_1m_serial.json``: npv, futures_price, implied_forward,
  convexity_adjustment, dv01
- ``ir_future/sofr_3m_quarterly.json``: npv, futures_price, implied_forward,
  convexity_adjustment, dv01
- ``bond_future/ust_ty_10y_front_month.json``: npv, futures_price,
  conversion_factor, dv01
- ``irs/usd_5y_term_irs_self_test.json``: npv, par_rate, dv01

Fields that are NOT reproductions. ``convexity_adjustment`` (both rate futures)
and ``conversion_factor`` (bond future) are fixture inputs copied to the output
unchanged. Their rows compare an input with itself and confirm nothing about
the engine.

Method and conventions

- Rate futures: the knots of the fixture's declared ``USD-SOFR-3M`` forward
  curve are interpolated linearly in log discount factor on the curve's own day
  count (ACT/360). The forward over the contract period is simple ACT/360, and the price is
  ``100 * (1 - forward - convexity_adjustment)``. DV01 is half the difference of
  the NPV under +/-1bp added to the continuously compounded zero rate.
- Bond future: cost-of-carry forward of the cheapest-to-deliver bond divided by
  its conversion factor, discounted on the fixture's declared ``USD-TREASURY``
  curve (ACT/365). Settlement is T+1 on the NYSE calendar, accrued interest
  is US 30/360, and one coupon is carried to the first delivery date.
- Swap: the discount curve is solved from three deposits (simple ACT/360 from
  spot) and nine annual-pay OIS quotes, the projection curve from eight par
  swaps (semi-annual 30/360 US fixed against quarterly three-month floating).
  Curves are piecewise linear in log discount factor against calendar days from
  the valuation date. Spot is T+2 on the Federal Reserve calendar; fixings use
  the SOFR calendar; rolls are modified following. The stored DV01 moves all 20
  quotes by +/-1bp and solves both curves again. A second DV01, from a direct
  +/-1bp move of both zero curves, is printed as a diagnostic and compared with
  nothing.

Hard-coded values that mirror the fixtures or production choices rather than
being read or derived here

- Swap terms: notional 10,000,000, fixed rate 4.25%, 60 months, unadjusted
  accrual dates. The fixture's instrument block is not read.
- Bond future: previous and next coupon dates 2025-11-15 and 2026-05-15, and
  the bond's semi-annual frequency (the ``0.5`` coupon factor).
- The futures' curve is taken by position, the second ``prior_market`` entry,
  not looked up by the instrument's curve identifier.
- Quote roles are taken by position in the fixture's ``market_data`` list:
  the first 3 are deposits, the next 9 OIS, the remaining 8 swaps.
- Solver: a secant-style update with a 1e-6 bump, at most 12 iterations, stop
  below 3e-14. The projection curve is swept 4 times and then every swap quote
  is checked to 1e-12. The sweep count is a fixed choice; nothing here shows the
  result is independent of it.
- The OIS final overnight observation is held at the previous business day's
  fixing, and OIS payments fall two business days after the accrual end.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1. QuantLib supplies calendars, day counts and date arithmetic only.
"""

from bisect import bisect_right
from collections.abc import Callable
from dataclasses import dataclass
from functools import partial
from itertools import pairwise
import json
import math
from pathlib import Path

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
FIXTURES = ROOT / "finstack-quant/valuations/tests/golden/data/pricing/regression_goldens"
FUTURES_FIXTURES = ("ir_future/sofr_1m_serial", "ir_future/sofr_3m_quarterly", "bond_future/ust_ty_10y_front_month")
SWAP_FIXTURE = "irs/usd_5y_term_irs_self_test"
EXPECTED_FIELD_COUNT = 17

FED = ql.UnitedStates(ql.UnitedStates.FederalReserve)
SOFR = ql.UnitedStates(ql.UnitedStates.SOFR)
NYSE = ql.UnitedStates(ql.UnitedStates.NYSE)
THIRTY_360_US = ql.Thirty360(ql.Thirty360.USA)

ONE_BASIS_POINT = 0.0001
DEPOSIT_QUOTE_COUNT = 3
OIS_QUOTE_COUNT = 9
SOLVER_ITERATIONS = 12
SOLVER_TOLERANCE = 3e-14
SOLVER_BUMP = 0.000001
PROJECTION_SWEEPS = 4
PAR_QUOTE_TOLERANCE = 1e-12
REL_DENOMINATOR_FLOOR = 1e-12

SWAP_NOTIONAL = 1e7
SWAP_FIXED_RATE = 0.0425
SWAP_FIXED_PV_PER_ANNUITY = 425000
SWAP_MONTHS = 60
BOND_PREVIOUS_COUPON = ql.Date(15, 11, 2025)
BOND_NEXT_COUPON = ql.Date(15, 5, 2026)


@dataclass(frozen=True)
class SwapMarket:
    """Calibration inputs shared by every curve solve.

    Attributes:
        base: Valuation date; curve knots are calendar days from it.
        spot: Spot date, two Federal Reserve business days after ``base``.
        quotes: The fixture's rate quotes in file order.
    """

    base: ql.Date
    spot: ql.Date
    quotes: list[dict]


@dataclass(frozen=True)
class ComparisonRow:
    """One expected field compared with its recomputed value."""

    fixture: str
    metric: str
    expected: float
    computed: float
    abs_diff: float
    rel_diff: float
    abs_tolerance: float | None
    rel_tolerance: float | None
    passed: bool


def load_fixture(name: str) -> dict:
    """Read one regression fixture, named by its path below the fixture root without ``.json``."""
    return json.loads((FIXTURES / (name + ".json")).read_text())


def iso_date(text: str) -> ql.Date:
    """QuantLib date from an ISO ``YYYY-MM-DD`` string."""
    return ql.DateParser.parseISO(text)


def compare_fixture(fixture: dict, computed: dict[str, float]) -> list[ComparisonRow]:
    """Compare recomputed values with a fixture's ``expected`` block.

    Uses the golden runner's rule (``finstack-quant/valuations/tests/golden/tolerance.rs``):
    a field passes when the absolute difference is within ``tolerances.abs`` or
    the relative difference, over ``max(|expected|, 1e-12)``, is within
    ``tolerances.rel``. A tolerance that is absent cannot pass.

    Raises:
        ValueError: When the recomputed fields are not exactly the expected fields.
    """
    expected_block = fixture["expected"]
    if computed.keys() != expected_block.keys():
        raise ValueError(
            f"{fixture['metadata']['name']}: computed {sorted(computed)}, expected {sorted(expected_block)}"
        )
    rows = []
    for metric, value in computed.items():
        expected = expected_block[metric]
        tolerance = fixture["tolerances"][metric]
        abs_tolerance = tolerance.get("abs")
        rel_tolerance = tolerance.get("rel")
        abs_diff = abs(value - expected)
        rel_diff = abs_diff / max(abs(expected), REL_DENOMINATOR_FLOOR)
        passed = (abs_tolerance is not None and abs_diff <= abs_tolerance) or (
            rel_tolerance is not None and rel_diff <= rel_tolerance
        )
        rows.append(
            ComparisonRow(
                fixture=fixture["metadata"]["name"],
                metric=metric,
                expected=expected,
                computed=float(value),
                abs_diff=abs_diff,
                rel_diff=rel_diff,
                abs_tolerance=abs_tolerance,
                rel_tolerance=rel_tolerance,
                passed=passed,
            )
        )
    return rows


def print_comparison(rows: list[ComparisonRow], expected_count: int) -> None:
    """Print one row per expected field and exit non-zero unless all pass.

    Raises:
        SystemExit: With status 1 when a field fails or the row count is not ``expected_count``.
    """
    print("fixture | metric | expected | computed | abs diff | rel diff | tolerance abs | tolerance rel | result")
    for row in rows:
        print(
            f"{row.fixture} | {row.metric} | {row.expected!r} | {row.computed!r} | {row.abs_diff:.3e} | "
            f"{row.rel_diff:.3e} | {row.abs_tolerance!r} | {row.rel_tolerance!r} | {'PASS' if row.passed else 'FAIL'}"
        )
    passed = sum(row.passed for row in rows)
    print(f"{passed} of {len(rows)} expected fields PASS (this script covers {expected_count})")
    if passed != len(rows) or len(rows) != expected_count:
        raise SystemExit(1)


def shifted_knot_discount(knots: tuple, base: ql.Date, day: ql.Date, shift: float) -> float:
    """Discount factor to ``day`` from a declared curve under a parallel zero-rate shift.

    Args:
        knots: ``(times, discount factors, days per year)`` of the declared curve.
        base: Valuation date.
        day: Date to discount to.
        shift: Move of the continuously compounded zero rate on the curve's day count, decimal.

    Returns:
        The discount factor, linear in log discount factor between knots.
    """
    times, factors, days_per_year = knots
    year_fraction = (day - base) / days_per_year
    return math.exp(np.interp(year_fraction, times, np.log(factors)) - shift * year_fraction)


def rate_future_price(spec: dict, knots: tuple, base: ql.Date, shift: float) -> tuple[float, dict[str, float]]:
    """Rate-future price and its auxiliary outputs under a zero-rate shift.

    The convexity adjustment is the fixture input, returned unchanged.
    """
    start = iso_date(spec["period_start"])
    end = iso_date(spec["period_end"])
    implied_forward = (
        shifted_knot_discount(knots, base, start, shift) / shifted_knot_discount(knots, base, end, shift) - 1
    ) / ql.Actual360().yearFraction(start, end)
    convexity = spec["contract_specs"]["convexity_adjustment"]
    price = 100 * (1 - implied_forward - convexity)
    return price, {"implied_forward": implied_forward, "convexity_adjustment": convexity}


def bond_future_price(spec: dict, knots: tuple, base: ql.Date, shift: float) -> tuple[float, dict[str, float]]:
    """Bond-future price by cost of carry under a zero-rate shift.

    T+1 NYSE settlement, US 30/360 bond accrual, one coupon carried to first
    delivery. The conversion factor is the fixture input, returned unchanged.
    """
    bond = spec["ctd_bond"]
    settle = NYSE.advance(base, 1, ql.Days)
    delivery = iso_date(spec["delivery_start"])
    rate = 100 * float(bond["cashflow_spec"]["fixed"]["rate"])
    clean = bond["instrument_pricing_overrides"]["market_quotes"]["quoted_clean_price_pct"]
    dirty_pv = (clean + rate * THIRTY_360_US.yearFraction(BOND_PREVIOUS_COUPON, settle)) * shifted_knot_discount(
        knots, base, settle, shift
    )
    forward = (
        dirty_pv - 0.5 * rate * shifted_knot_discount(knots, base, BOND_NEXT_COUPON, shift)
    ) / shifted_knot_discount(knots, base, delivery, shift) - rate * THIRTY_360_US.yearFraction(
        BOND_NEXT_COUPON, delivery
    )
    conversion_factor = spec["deliverable_basket"][0]["conversion_factor"]
    price = forward / conversion_factor
    return price, {"conversion_factor": conversion_factor}


def future_outputs(name: str, spec: dict, knots: tuple, base: ql.Date, shift: float) -> dict[str, float]:
    """NPV, price and auxiliary outputs of one futures fixture under a zero-rate shift."""
    terms = spec["terms"]
    pricer = rate_future_price if name.startswith("ir_future") else bond_future_price
    price, auxiliary = pricer(spec, knots, base, shift)
    return {
        "npv": (price - terms["entry_price"]) * terms["multiplier"] * terms["contracts"],
        "futures_price": price,
        **auxiliary,
    }


def futures_rows(name: str) -> list[ComparisonRow]:
    """Recompute one futures fixture and compare it with the fixture's expected block.

    The curve is the fixture's second ``prior_market`` entry, taken by position.
    """
    fixture = load_fixture(name)
    spec = fixture["instrument"]["instrument"]["spec"]
    base = iso_date(fixture["metadata"]["valuation_date"])
    curve = fixture["market"]["envelope"]["prior_market"][1]
    days_per_year = 360 if curve["day_count"] == "act_360" else 365
    times, factors = np.array(curve["knot_points"]).T
    knots = (times, factors, days_per_year)
    outputs = future_outputs(name, spec, knots, base, 0)
    outputs["dv01"] = (
        future_outputs(name, spec, knots, base, ONE_BASIS_POINT)["npv"]
        - future_outputs(name, spec, knots, base, -ONE_BASIS_POINT)["npv"]
    ) / 2
    return compare_fixture(fixture, outputs)


def load_swap_market() -> tuple[dict, SwapMarket]:
    """Read the swap fixture and the calibration inputs every curve solve shares."""
    fixture = load_fixture(SWAP_FIXTURE)
    base = iso_date(fixture["metadata"]["valuation_date"])
    market = SwapMarket(
        base=base,
        spot=FED.advance(base, 2, ql.Days),
        quotes=fixture["market"]["envelope"]["market_data"],
    )
    return fixture, market


def curve_discount(curve: dict[int, float], base: ql.Date, day: ql.Date, shift: float = 0) -> float:
    """Discount factor from a solved curve.

    Args:
        curve: Log discount factors keyed by calendar days from ``base``, in insertion order.
        base: Valuation date.
        day: Date to discount to.
        shift: Parallel move of the continuously compounded ACT/365 zero rate, decimal.

    Returns:
        The discount factor, linear in log discount factor between knots and
        extrapolated on the last segment.
    """
    days = day - base
    knots = list(curve)
    index = min(bisect_right(knots, days), len(curve) - 1)
    left, right = knots[index - 1 : index + 1]
    return math.exp(curve[left] + (curve[right] - curve[left]) * (days - left) / (right - left) - shift * days / 365)


def solve_knot(
    curve: dict[int, float], base: ql.Date, pillar: ql.Date, quote: float, model_rate: Callable[[], float]
) -> None:
    """Set the curve's knot at ``pillar`` so ``model_rate()`` matches ``quote``.

    A secant-style update with a fixed 1e-6 bump, capped at 12 iterations.

    Raises:
        ValueError: When the residual is still above 3e-14 after the last iteration.
    """
    days = pillar - base
    log_discount = -0.04 * days / 365
    for _ in range(SOLVER_ITERATIONS):
        curve[days] = log_discount
        residual = model_rate() - quote
        if abs(residual) < SOLVER_TOLERANCE:
            break
        curve[days] = log_discount + SOLVER_BUMP
        log_discount -= residual * SOLVER_BUMP / (model_rate() - quote - residual)
    else:
        raise ValueError(pillar, residual)


def accrual_periods(spot: ql.Date, months: int, interval: int, adjust: bool = True) -> list[tuple[ql.Date, ql.Date]]:
    """Accrual periods of a swap leg from spot, rolled backward from the end in ``interval`` months.

    With ``adjust`` the dates are rolled modified following on the Federal Reserve calendar.
    """
    rolls = [spot + ql.Period(i, ql.Months) for i in range(months, 0, -interval)]
    dates = [spot, *rolls[::-1]]
    if adjust:
        dates = [FED.adjust(date, ql.ModifiedFollowing) for date in dates]
    return list(pairwise(dates))


def tenor_months(quote: dict) -> int:
    """Tenor in months from the last dash-separated part of a quote identifier."""
    tenor = ql.Period(quote["id"].split("-")[-1])
    return tenor.length() * (12 if tenor.units() == ql.Years else 1)


def deposit_rate(curve: dict[int, float], market: SwapMarket, end: ql.Date) -> float:
    """Simple ACT/360 deposit rate from spot to ``end`` on the curve."""
    return (
        (curve_discount(curve, market.base, market.spot) / curve_discount(curve, market.base, end) - 1)
        * 360
        / (end - market.spot)
    )


def ois_par_rate(curve: dict[int, float], base: ql.Date, periods: list[tuple[ql.Date, ql.Date]]) -> float:
    """Par rate of an annual-pay OIS on the curve.

    The final overnight observation is held at the preceding business day's
    fixing, with its actual calendar-day weight; earlier overnight growth
    telescopes. Payments fall two business days after the accrual end.
    """
    annuity = floating = 0
    for start, end in periods:
        payment = FED.advance(end, 2, ql.Days)
        penultimate = SOFR.advance(end, -2, ql.Days)
        last = SOFR.advance(end, -1, ql.Days)
        locked = (curve_discount(curve, base, penultimate) / curve_discount(curve, base, last) - 1) / (
            last - penultimate
        )
        floating += curve_discount(curve, base, payment) * (
            curve_discount(curve, base, start) / curve_discount(curve, base, last) * (1 + locked * (end - last)) - 1
        )
        annuity += curve_discount(curve, base, payment) * (end - start) / 360
    return floating / annuity


def bootstrap_discount_curve(market: SwapMarket, shift: float = 0) -> dict[int, float]:
    """Solve the discount curve from the deposit and OIS quotes, each moved by ``shift`` (decimal rate).

    Knots fall on the deposits' end dates and on the OIS payment dates.
    """
    curve = {0: 0.0}
    for quote in market.quotes[:DEPOSIT_QUOTE_COUNT]:
        end = FED.advance(market.spot, ql.Period(quote["id"].split("-")[-1]), ql.ModifiedFollowing)
        solve_knot(curve, market.base, end, quote["rate"] + shift, partial(deposit_rate, curve, market, end))
    for quote in market.quotes[DEPOSIT_QUOTE_COUNT : DEPOSIT_QUOTE_COUNT + OIS_QUOTE_COUNT]:
        periods = accrual_periods(market.spot, tenor_months(quote), 12)
        solve_knot(
            curve,
            market.base,
            FED.advance(periods[-1][1], 2, ql.Days),
            quote["rate"] + shift,
            partial(ois_par_rate, curve, market.base, periods),
        )
    return curve


def swap_legs(
    discount: dict[int, float],
    projection: dict[int, float],
    market: SwapMarket,
    months: int,
    adjust: bool = True,
    shift: float = 0,
) -> tuple[float, float]:
    """Fixed annuity and floating-leg PV per unit notional of a spot-starting swap.

    Args:
        discount: Solved discount curve.
        projection: Solved three-month projection curve.
        market: Shared calibration inputs.
        months: Swap length in months.
        adjust: Roll accrual dates modified following when true.
        shift: Parallel zero-rate move applied to both curves, decimal.

    Returns:
        ``(annuity, floating)``: semi-annual 30/360 US annuity and the PV of
        quarterly floating coupons accrued by calendar days over the index period's days.
    """
    base = market.base
    annuity = floating = 0.0
    for start, end in accrual_periods(market.spot, months, 6, adjust):
        annuity += curve_discount(
            discount, base, FED.adjust(end, ql.ModifiedFollowing), shift
        ) * THIRTY_360_US.yearFraction(start, end)
    for start, end in accrual_periods(market.spot, months, 3, adjust):
        reset = SOFR.advance(start, -2, ql.Days)
        index_start = SOFR.advance(reset, 2, ql.Days)
        index_end = SOFR.advance(index_start, 3, ql.Months, ql.ModifiedFollowing)
        floating += (
            curve_discount(discount, base, FED.adjust(end, ql.ModifiedFollowing), shift)
            * (
                curve_discount(projection, base, index_start, shift)
                / curve_discount(projection, base, index_end, shift)
                - 1
            )
            * (end - start)
            / (index_end - index_start)
        )
    return annuity, floating


def swap_par_rate(discount: dict[int, float], projection: dict[int, float], market: SwapMarket, months: int) -> float:
    """Par fixed rate of a spot-starting swap on adjusted dates."""
    annuity, floating = swap_legs(discount, projection, market, months)
    return floating / annuity


def bootstrap_projection_curve(discount: dict[int, float], market: SwapMarket, shift: float = 0) -> dict[int, float]:
    """Solve the three-month projection curve from the par swap quotes, each moved by ``shift`` (decimal rate).

    Index value-date intervals can straddle a payment-date knot, so the quotes
    are swept four times and then each is checked on the finished curve.

    Raises:
        RuntimeError: When a swap quote is not reproduced to 1e-12 after the sweeps.
    """
    projection = {0: 0.0}
    swap_quotes = market.quotes[DEPOSIT_QUOTE_COUNT + OIS_QUOTE_COUNT :]
    for _ in range(PROJECTION_SWEEPS):
        for quote in swap_quotes:
            months = tenor_months(quote)
            solve_knot(
                projection,
                market.base,
                accrual_periods(market.spot, months, 3)[-1][1],
                quote["rate"] + shift,
                partial(swap_par_rate, discount, projection, market, months),
            )
    for quote in swap_quotes:
        annuity, floating = swap_legs(discount, projection, market, tenor_months(quote))
        if not abs(floating / annuity - quote["rate"] - shift) < PAR_QUOTE_TOLERANCE:
            raise RuntimeError(f"projection curve does not reproduce quote {quote['id']}")
    return projection


def swap_values(market: SwapMarket, quote_shift: float = 0, curve_shift: float = 0) -> dict:
    """Value the fixture's swap after solving both curves.

    Args:
        market: Shared calibration inputs.
        quote_shift: Move applied to every quote before solving, decimal rate.
        curve_shift: Parallel zero-rate move applied to the solved curves, decimal.

    Returns:
        The solved curves, the fixed annuity and floating PV per unit notional,
        the NPV in USD (receive fixed) and the par rate (decimal).
    """
    discount = bootstrap_discount_curve(market, quote_shift)
    projection = bootstrap_projection_curve(discount, market, quote_shift)
    annuity, floating = swap_legs(discount, projection, market, SWAP_MONTHS, False, curve_shift)
    return {
        "discount": discount,
        "projection": projection,
        "annuity": annuity,
        "floating": floating,
        "npv": SWAP_NOTIONAL * (SWAP_FIXED_RATE * annuity - floating),
        "par_rate": floating / annuity,
    }


def print_curve(label: str, curve: dict[int, float], base: ql.Date) -> None:
    """Print a solved curve's knots as date, calendar days from the valuation date and discount factor."""
    for days, log_discount in curve.items():
        print(f"{label} knot {(base + days).ISO()} days {days} discount factor {math.exp(log_discount)!r}")


def swap_rows() -> list[ComparisonRow]:
    """Recompute the swap fixture, print its intermediates and compare it with the expected block."""
    fixture, market = load_swap_market()
    central = swap_values(market)
    print_curve("discount curve", central["discount"], market.base)
    print_curve("projection curve", central["projection"], market.base)
    print(f"swap fixed annuity (years, per unit notional) {central['annuity']!r}")
    print(f"swap fixed leg PV (USD) {SWAP_FIXED_PV_PER_ANNUITY * central['annuity']!r}")
    print(f"swap floating leg PV (USD) {-SWAP_NOTIONAL * central['floating']!r}")
    direct_dv01 = (
        swap_values(market, curve_shift=ONE_BASIS_POINT)["npv"]
        - swap_values(market, curve_shift=-ONE_BASIS_POINT)["npv"]
    ) / 2
    print(f"swap DV01 by direct curve shift, diagnostic only (USD per bp) {direct_dv01!r}")
    dv01 = (swap_values(market, ONE_BASIS_POINT)["npv"] - swap_values(market, -ONE_BASIS_POINT)["npv"]) / 2
    return compare_fixture(fixture, {"npv": central["npv"], "par_rate": central["par_rate"], "dv01": dv01})


def main() -> None:
    """Recompute all four fixtures and print the comparison table."""
    rows = []
    for name in FUTURES_FIXTURES:
        rows.extend(futures_rows(name))
    rows.extend(swap_rows())
    print_comparison(rows, EXPECTED_FIELD_COUNT)


if __name__ == "__main__":
    main()
