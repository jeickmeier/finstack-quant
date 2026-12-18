"""Closed-form Hull-White (Jamshidian) and deterministic-credit values for the bonds of ``hw_reference``.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.hw_base``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below or in ``scripts.golden.reference.hw_reference``,
whose ``schedule``, ``discount_factor`` and ``bisect`` it imports. QuantLib
supplies payment-date adjustment only, through ``schedule``.

Reproduces, in
``finstack-quant/valuations/fixed-income/src/bond/metrics/price_yield_spread/embedded_option_value.rs``:

- ``embedded_option_value.rs:445`` -10.883_184_326_674_204 (tolerance 1e-8 USD) = the deterministic credit line

Does not reproduce: any other pin. The three closed-form lines, the
volatility-sensitivity line and the solved-spread line are not asserted by
any test. They are closed-form counterparts of the lattice values in
``hw_reference`` and differ from them: for the small bond the call value here
is -52.45712015714582 against the pinned lattice value -52.46502388396085,
and for the large bond the solved spread here is -0.000798871831529747
against the pinned 0.003817377093587538.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

What is calculated, all on hard-coded inputs:

- Cash flows, payment times and curves are those of ``hw_reference``: the
  small bond (USD 1,000, exercise at 2 years, log-linear curve) and the large
  bond (USD 1,000,000, exercise at 3 years, ``0.82 ** (t / 7)``). A spread is
  continuously compounded from time zero.
- Closed-form lines: a European call on the payments after the exercise time,
  struck at face with no accrued amount, by Jamshidian's decomposition under
  one-factor Hull-White with mean reversion 3%. The critical state is found
  by 60 bisection steps on [-12, 12] standard deviations; the normal
  distribution function is ``statistics.NormalDist().cdf``. The put follows
  from put-call parity. Payments are discounted at their adjusted payment
  times; a final payment after maturity is not moved to maturity.
- Volatility sensitivity is half the difference of the large bond's call
  value between 3% and 1% volatility at a 30 bp spread.
- The solved spread sets the large bond's callable value to USD 1,030,000 by
  60 bisection steps on [-0.01, 0.04].
- Deterministic credit line: the small bond with zero volatility, a 25 bp
  spread and a 2% hazard rate added to the discount rate. The value is the
  face discounted to the exercise time, less the discounted payments after
  it, less 40% recovery of face on default: ``face * 0.4 * 0.02`` times the
  integral of the risky discount factor from the exercise time to the last
  payment time, taken exactly for a log-linear factor on each of the two
  pieces split at 5 years.

Hard-coded modelling choices, none read from the instrument or solved for:
the 3% mean reversion, the 2% hazard rate and 40% recovery, the par strike
(the large bond's lattice strike in ``hw_reference`` adds USD 25,000), the
bisection counts and brackets, the split of the recovery integral at 5 years
and the USD 1,030,000 target.
"""

import math
from statistics import NormalDist

import numpy as np

from scripts.golden.reference.hw_reference import bisect, discount_factor, schedule

MEAN_REVERSION = 0.03
HAZARD_RATE = 0.02
RECOVERY_RATE = 0.4
CURVE_KINK_YEARS = 5

normal_cdf = np.vectorize(NormalDist().cdf)


def risky_factor(time: float | np.ndarray, spread: float, *, small: bool, credit: bool) -> float | np.ndarray:
    """Curve discount factor at ``time`` years times the spread and, if ``credit``, the hazard-rate factor."""
    return discount_factor(time, small=small) * np.exp(-(spread + (HAZARD_RATE if credit else 0)) * time)


def closed_form_values(sigma: float, spread: float = 0, *, small: bool) -> tuple[float, float, float, float]:
    """Callable value, call value (holder's view), put value and straight value in USD."""
    face, times, amounts = schedule(small=small)
    exercise = 2 if small else 3
    present_values = amounts * risky_factor(times, spread, small=small, credit=False)
    later = times > exercise
    reversion = MEAN_REVERSION
    deviations = (
        sigma
        / reversion
        * (1 - np.exp(-reversion * (times[later] - exercise)))
        * np.sqrt((1 - np.exp(-2 * reversion * exercise)) / (2 * reversion))
    )
    strike = face * risky_factor(exercise, spread, small=small, credit=False)
    critical = bisect(
        lambda state: (
            (present_values[later] * np.exp(deviations * state - 0.5 * deviations * deviations)).sum() - strike
        ),
        -12,
        12,
    )
    call = present_values[later] @ normal_cdf(deviations - critical) - strike * normal_cdf(-critical)
    put = call - sum(present_values[later]) + strike
    return present_values.sum() - call, -call, put, present_values.sum()


def log_linear_integral(start: float, end: float, spread: float) -> float:
    """Integral over [``start``, ``end``] of the small bond's risky factor, exact if its log is linear there."""
    start_factor = risky_factor(start, spread, small=True, credit=True)
    end_factor = risky_factor(end, spread, small=True, credit=True)
    return (end_factor - start_factor) * (end - start) / math.log(end_factor / start_factor)


def deterministic_credit_value(spread: float) -> float:
    """Small bond: strike less later payments and recovery, all risky-discounted, in USD."""
    face, times, amounts = schedule(small=True)
    exercise = 2
    present_values = amounts * risky_factor(times, spread, small=True, credit=True)
    later = times > exercise
    return (
        face * risky_factor(exercise, spread, small=True, credit=True)
        - present_values[later].sum()
        - face
        * RECOVERY_RATE
        * HAZARD_RATE
        * (
            log_linear_integral(exercise, CURVE_KINK_YEARS, spread)
            + log_linear_integral(CURVE_KINK_YEARS, times[-1], spread)
        )
    )


def listed(values: tuple[float, ...] | np.ndarray) -> str:
    """Values at full binary64 precision, space separated."""
    return " ".join(repr(float(value)) for value in values)


def main() -> None:
    """Print every value, one labelled line each."""
    for small, sigma, spread in [(True, 0.01, 0), (False, 0.02, 0.003), (False, 0.02, 0.003809)]:
        name = "small" if small else "large"
        print(
            f"{name} bond closed form [volatility, spread (decimal), then callable, call, put, straight (USD)]: "
            f"{sigma!r} {spread!r} {listed(closed_form_values(sigma, spread, small=small))}"
        )
        print(f"{name} bond payment times (ACT/365F years): {listed(schedule(small=small)[1])}")
    print(
        f"small bond deterministic credit value at a 25 bp spread (USD): {float(deterministic_credit_value(0.0025))!r}"
    )
    vega = (closed_form_values(0.03, 0.003, small=False)[1] - closed_form_values(0.01, 0.003, small=False)[1]) / 2
    print(f"large bond closed-form call value change per 0.01 of volatility at a 30 bp spread (USD): {float(vega)!r}")
    solved = bisect(lambda spread: closed_form_values(0.02, spread, small=False)[0] - 1_030_000, -0.01, 0.04)
    print(f"large bond closed-form spread solved for USD 1,030,000 (decimal): {solved!r}")


if __name__ == "__main__":
    main()
