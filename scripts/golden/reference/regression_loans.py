"""Hand-built reference values for two convertible-bond fixtures and one term-loan fixture.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_loans``
(the module imports its sibling ``regression_ir`` for the curve solve).

The script reads each fixture's INPUTS, recomputes the stored metrics without
the engine, and prints one row per expected field. A fixture's ``expected`` and
``tolerances`` blocks are read only to print that final comparison; no
calculation uses them. Nothing is written. The script exits non-zero when a
field fails.

Reproduces (11 fields in 3 fixtures, all under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens/``):

- ``convertible/conv_bond_atm_3y.json``: npv, clean_price, dv01
- ``convertible/conv_bond_distressed.json``: npv, clean_price, dv01
- ``term_loan/term_loan_b_5y_floating.json``: npv, discount_margin, ytm, dv01, cs01

What the convertible rows do and do not show. For both convertibles the
lattice value equals a plain risky discounted cashflow of the coupons and
principal, to about 1e-10 on the first fixture and 2e-9 on the second (the
script prints both differences). The conversion option is therefore never
exercised in either case, and these rows confirm bond discounting with default
risk only; they say nothing about conversion. ``clean_price`` is given the same
number as ``npv``: no accrued interest is removed and no price scaling is applied.

What the term-loan rows do and do not show. The loan's ``npv`` is implied by
the quote: it is the quoted clean price plus accrued interest, discounted from
settlement to the valuation date. It is not a present value of the loan's
cashflows, and its row agrees with the fixture to the last digit for that
reason. ``ytm`` and ``discount_margin`` are solved to that same quoted price.

Method and conventions

- Curves: the discount and three-month projection curves are solved by
  ``regression_ir`` from the swap fixture's 20 quotes. The script first checks
  that each fixture here carries the same calibration steps and rate quotes.
- Convertibles: semi-annual coupons, US 30/360, on an unadjusted forward
  schedule from issue to maturity; payment dates roll following on a
  weekends-only calendar. Survival is from piecewise-constant hazard rates on
  ACT/365 time. The lattice is Cox-Ross-Rubinstein in the share price with
  dividend yield and default-compensated drift, conversion allowed at every
  step. DV01 is half the difference under +/-1bp of continuously compounded
  ACT/365 zero rate.
- Term loan: quarterly floating coupons, ACT/360, on the fixture's declared
  discount curve (linear in log discount factor, ACT/365 time). Each period's
  index is the simple ACT/360 forward over the three-month index period from
  the solved projection curve; the first period uses the fixture's fixing.
  Settlement is T+2 on a weekends-only calendar. The dirty price is the quoted
  clean price plus accrued interest to settlement. ``ytm`` is an annually
  compounded ACT/360 yield and ``discount_margin`` a quarterly compounded spread
  over the curve's quarterly zero rate, both solved to the dirty price. DV01
  moves the discount and projection curves by +/-1bp with the margin held; CS01
  moves the margin by +/-1bp.

Hard-coded values that mirror the fixtures or production choices rather than
being read or derived here

- Valuation date 2026-04-30 (not read from the fixtures).
- Lattice: 200 steps. Nothing here shows the value is independent of the step
  count; it matters little only because the option is not exercised.
- Root finding: bisection on [-0.1, 0.3], 64 halvings.
- Coupon frequencies (6 and 3 months), day counts and calendars above.
- The first fixing series in the loan's market data is taken as the
  current coupon's index.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1. QuantLib supplies calendars, day counts and schedules only.
"""

from collections.abc import Callable, Iterator
from itertools import pairwise
from math import exp, fsum, sinh, sqrt

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from scripts.golden.reference.regression_ir import (
    ComparisonRow,
    SwapMarket,
    bootstrap_discount_curve,
    bootstrap_projection_curve,
    compare_fixture,
    curve_discount,
    iso_date,
    load_fixture,
    load_swap_market,
    print_comparison,
)

CONVERTIBLE_FIXTURES = ("convertible/conv_bond_atm_3y", "convertible/conv_bond_distressed")
LOAN_FIXTURE = "term_loan/term_loan_b_5y_floating"
EXPECTED_FIELD_COUNT = 11

BASE = iso_date("2026-04-30")
WEEKENDS_ONLY = ql.WeekendsOnly()
SOFR = ql.UnitedStates(ql.UnitedStates.SOFR)
THIRTY_360_US = ql.Thirty360(ql.Thirty360.USA)

ONE_BASIS_POINT = 0.0001
LATTICE_STEPS = 200
BISECTION_LOWER = -0.1
BISECTION_UPPER = 0.3
BISECTION_ITERATIONS = 64


def bisect_root(function: Callable[[float], float]) -> float:
    """Root of a decreasing function on [-0.1, 0.3] after 64 halvings.

    Raises:
        ValueError: When the function is not positive at -0.1 and negative at 0.3.
    """
    lower, upper = BISECTION_LOWER, BISECTION_UPPER
    if not function(lower) > 0 > function(upper):
        raise ValueError("root is not bracketed by [-0.1, 0.3]")
    for _ in range(BISECTION_ITERATIONS):
        middle = (lower + upper) / 2
        if function(middle) > 0:
            lower = middle
        else:
            upper = middle
    return (lower + upper) / 2


def coupon_schedule(spec: dict, months: int) -> list[ql.Date]:
    """Unadjusted forward schedule from the instrument's issue date to maturity every ``months`` months."""
    return list(
        ql.Schedule(
            iso_date(spec["issue_date"]),
            iso_date(spec["maturity"]),
            ql.Period(months, ql.Months),
            WEEKENDS_ONLY,
            ql.Unadjusted,
            ql.Unadjusted,
            ql.DateGeneration.Forward,
            False,
        )
    )


def survival(hazards: list[list[float]], time: float) -> float:
    """Survival probability to ``time`` (ACT/365 years) from piecewise-constant hazard knots ``(end, rate)``."""
    start = 0
    total = 0
    for end, hazard in hazards:
        total += max(min(end, time) - start, 0) * hazard
        start = end
    return exp(-total)


def lattice_value(
    terms: dict, dates: list[ql.Date], amounts: list[tuple[float, float]], discount: Callable[[ql.Date], float]
) -> float:
    """Convertible value on a Cox-Ross-Rubinstein lattice under a zero-rate shift ``terms["bump"]``.

    Plain CRR with separate date-specific cash flows and the stock compensated
    for default. Every step allows voluntary conversion.

    Raises:
        RuntimeError: When a step's up probability is outside (0, 1).
    """
    face, bump, hazards = terms["face"], terms["bump"], terms["hazards"]
    steps = LATTICE_STEPS
    days = dates[-1] - BASE
    step_years = days / (365 * steps)
    grid = [BASE + round(i * days / steps) for i in range(steps + 1)]
    factors = np.array([
        discount(day) * survival(hazards, (day - BASE) / 365) * exp(-bump * (day - BASE) / 365) for day in grid
    ])
    coupons = np.zeros(steps + 1)
    for time, amount in amounts:
        i = round(time * 365 * steps / days)
        coupons[i] += amount * exp(-bump * time) / factors[i]
    coupons[steps] -= face
    up = exp(terms["vol"] * sqrt(step_years))
    values = np.full(steps + 1, face)
    for i in range(steps, -1, -1):
        conversion = terms["ratio"] * terms["spot"] * up ** (2 * np.arange(i + 1) - i)
        values = np.maximum(values, conversion) + coupons[i]
        if i:
            risky = factors[i] / factors[i - 1]
            probability = (exp(-terms["dividend_yield"] * step_years) / risky - 1 / up) / (up - 1 / up)
            if not 0 < probability < 1:
                raise RuntimeError(f"lattice probability {probability} at step {i} is outside (0, 1)")
            values = risky * (probability * values[1:] + (1 - probability) * values[:-1])
    return float(values[0])


def convertible_rows(name: str, discount: Callable[[ql.Date], float]) -> list[ComparisonRow]:
    """Recompute one convertible fixture and compare it with the fixture's expected block.

    Args:
        name: Fixture path below the fixture root, without ``.json``.
        discount: Risk-free discount factor to a date.
    """
    fixture = load_fixture(name)
    spec = fixture["instrument"]["instrument"]["spec"]
    envelope = fixture["market"]["envelope"]
    hazards = next(curve["knot_points"] for curve in envelope["prior_market"] if curve["id"] == spec["credit_curve_id"])
    face = float(spec["notional"]["amount"])
    rate = float(spec["cashflow_spec"]["fixed"]["rate"])
    dates = coupon_schedule(spec, 6)
    amounts = []
    for start, end in pairwise(dates):
        payment = WEEKENDS_ONLY.adjust(end, ql.Following)
        time = (payment - BASE) / 365
        coupon = rate * face * THIRTY_360_US.yearFraction(start, end)
        amounts.append((time, (coupon + face * (end == dates[-1])) * discount(payment) * survival(hazards, time)))
    risky_dcf = fsum(amount for _, amount in amounts)
    scalars = {item["id"]: item["scalar"] for item in envelope["market_data"] if item["kind"] == "price"}
    # Each USD 1mm face converts into ten shares, implying a USD 100,000 strike.
    terms = {
        "face": face,
        "hazards": hazards,
        "spot": float(scalars[spec["spot_id"]]["price"]["amount"]),
        "vol": scalars[spec["vol_surface_id"]]["unitless"],
        "dividend_yield": scalars[spec["div_yield_id"]]["unitless"],
        "ratio": spec["conversion"]["ratio"],
    }
    lattice = lattice_value({**terms, "bump": 0}, dates, amounts, discount)
    dv01 = (
        lattice_value({**terms, "bump": ONE_BASIS_POINT}, dates, amounts, discount)
        - lattice_value({**terms, "bump": -ONE_BASIS_POINT}, dates, amounts, discount)
    ) / 2
    label = fixture["metadata"]["name"]
    print(f"{label}: lattice value less plain risky DCF (USD) {lattice - risky_dcf!r}")
    dcf_dv01_gap = dv01 + fsum(amount * sinh(ONE_BASIS_POINT * time) for time, amount in amounts)
    print(f"{label}: lattice DV01 less plain risky DCF DV01 (USD per bp) {dcf_dv01_gap!r}")
    return compare_fixture(fixture, {"npv": lattice, "clean_price": lattice, "dv01": dv01})


def loan_rows(name: str, projection: Callable[[ql.Date], float]) -> list[ComparisonRow]:
    """Recompute the term-loan fixture and compare it with the fixture's expected block.

    Args:
        name: Fixture path below the fixture root, without ``.json``.
        projection: Three-month projection curve discount factor to a date.
    """
    fixture = load_fixture(name)
    spec = fixture["instrument"]["instrument"]["spec"]
    envelope = fixture["market"]["envelope"]
    knot_times, knot_factors = np.array(
        next(curve["knot_points"] for curve in envelope["prior_market"] if curve["id"] == spec["discount_curve_id"])
    ).T

    def discount(day: ql.Date, shift: float = 0) -> float:
        """Declared-curve discount factor under a zero-rate shift (decimal, continuous ACT/365)."""
        time = (day - BASE) / 365
        return exp(np.interp(time, knot_times, np.log(knot_factors)) - shift * time)

    settle = WEEKENDS_ONLY.advance(BASE, 2, ql.Days)
    initial = next(item["observations"][0][1] for item in envelope["market_data"] if item["kind"] == "fixing_series")
    spread = float(spec["rate"]["floating"]["spread_bp"]) * 1e-4
    face = float(spec["notional_limit"]["amount"])
    fraction = float(spec["amortization"]["percent_of_remaining_per_period"]["fraction"])
    dirty = face * (
        spec["instrument_pricing_overrides"]["market_quotes"]["quoted_clean_price_pct"] / 100
        + (initial + spread) * (settle - BASE) / 360
    )
    dates = coupon_schedule(spec, 3)

    def payments(shift: float = 0) -> Iterator[tuple[ql.Date, float]]:
        """Payment date and cash (interest plus principal) per period under a projection zero-rate shift."""
        balance = face
        for start, end in pairwise(dates):
            payment = WEEKENDS_ONLY.adjust(end, ql.ModifiedFollowing)
            fixing = WEEKENDS_ONLY.advance(start, -2, ql.Days)
            index_start = SOFR.advance(fixing, 2, ql.Days)
            index_end = SOFR.advance(index_start, 3, ql.Months, ql.ModifiedFollowing, False)
            index = (
                initial
                if start == BASE
                else (
                    projection(index_start) / projection(index_end) * exp(shift * (index_end - index_start) / 365) - 1
                )
                * 360
                / (index_end - index_start)
            )
            principal = balance * (fraction if end != dates[-1] else 1.0)
            yield payment, principal + balance * (spread + index) * (end - start) / 360
            balance -= principal

    flows = list(payments())

    def settlement_value(margin: float, shift: float = 0) -> float:
        """Value at settlement with a quarterly compounded margin over the curve's quarterly zero rate."""
        total = 0.0
        for day, cash in payments(shift) if shift else flows:
            time = (day - settle) / 365
            total += cash * ((discount(day, shift) / discount(settle, shift)) ** (-0.25 / time) + margin / 4) ** (
                -4 * time
            )
        return total

    ytm = bisect_root(
        lambda rate: fsum(amount * (1 + rate) ** (-(day - settle) / 360) for day, amount in flows) - dirty
    )
    margin = bisect_root(lambda rate: settlement_value(rate) - dirty)
    dv01 = (
        settlement_value(margin, ONE_BASIS_POINT) * discount(settle, ONE_BASIS_POINT)
        - settlement_value(margin, -ONE_BASIS_POINT) * discount(settle, -ONE_BASIS_POINT)
    ) / 2
    cs01 = (settlement_value(margin + ONE_BASIS_POINT) - settlement_value(margin - ONE_BASIS_POINT)) / 2
    return compare_fixture(
        fixture,
        {"npv": dirty * discount(settle), "discount_margin": margin, "ytm": ytm, "dv01": dv01, "cs01": cs01},
    )


def calibration_inputs(fixture: dict) -> tuple[list, list]:
    """A fixture's calibration steps and rate quotes, the inputs the curve solve depends on."""
    envelope = fixture["market"]["envelope"]
    return envelope["plan"]["steps"], [item for item in envelope["market_data"] if item["kind"] == "rate_quote"]


def solved_curves() -> tuple[SwapMarket, dict[int, float], dict[int, float]]:
    """Solve the shared discount and projection curves after checking every fixture carries the same inputs.

    Raises:
        ValueError: When a fixture's calibration steps or rate quotes differ from the swap fixture's.
    """
    swap_fixture, market = load_swap_market()
    for name in (*CONVERTIBLE_FIXTURES, LOAN_FIXTURE):
        if calibration_inputs(load_fixture(name)) != calibration_inputs(swap_fixture):
            raise ValueError(f"{name} does not carry the swap fixture's calibration inputs")
    discount = bootstrap_discount_curve(market)
    return market, discount, bootstrap_projection_curve(discount, market)


def main() -> None:
    """Recompute all three fixtures and print the comparison table."""
    market, discount_curve, projection_curve = solved_curves()

    def discount(day: ql.Date) -> float:
        """Solved discount curve factor to a date."""
        return curve_discount(discount_curve, market.base, day)

    def projection(day: ql.Date) -> float:
        """Solved projection curve factor to a date."""
        return curve_discount(projection_curve, market.base, day)

    rows = []
    for name in CONVERTIBLE_FIXTURES:
        rows.extend(convertible_rows(name, discount))
    rows.extend(loan_rows(LOAN_FIXTURE, projection))
    print_comparison(rows, EXPECTED_FIELD_COUNT)


if __name__ == "__main__":
    main()
