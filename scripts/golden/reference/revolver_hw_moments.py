"""Closed-form Hull-White and Ornstein-Uhlenbeck moments for the revolver three-factor path test.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.revolver_hw_moments``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces, in
finstack-quant/valuations/fixed-income/src/revolving_credit/pricing/path_generator.rs
(test ``stochastic_hull_white_ignores_legacy_constant_seed_and_fits_curve``):

- :996   mean bank discount to 2027-01-11, ``0.913_105_264_740_496_5``
- :998   covariance of the 2027-01-01 short rate with that discount,
  ``-0.000_312_810_203_818_434_4``
- :1005  first-quarter utilization/short-rate correlation, ``0.698_539_154_201_042_3``
- :993   comment, standard errors 0.0000150 (discount) and 0.0000153 (covariance)
  for 1,024 antithetic pairs; :1001-1002 comment, correlation sampling error about 0.016

The 10,000-single-path block at the end is printed as the worksheet printed it;
no literal in that test file was matched against it.

Model and conventions, all written into this file and mirroring the test's setup:

- One-factor Hull-White short rate with mean reversion 0.1 and volatility 0.01
  (the test's ``hw1f_mean_reversion`` and ``hw1f_sigma``), fitted to a flat 3%
  continuously compounded curve; the test declares that curve by the knots
  ``exp(-0.03)`` at one year and ``exp(-0.15)`` at five years on ACT/365F.
- Times are ACT/365F from 2024-01-01: the short rate is observed on 2027-01-01
  and the bank discount runs to the final cash date 2027-01-11 (the test sets a
  five-day payment lag and asserts that date).
- The bank discount is ``exp(-integral of r)``; its mean is the curve discount
  factor, and its covariance with the short rate is minus that discount factor
  times the covariance of the short-rate state with its own integral (Stein's
  lemma for jointly Gaussian variables).
- Standard errors divide by 32, the square root of 1,024 pairs, and use
  ``cosh(v) - 1`` for the variance of an antithetic pair average of a unit-mean
  lognormal with log-variance ``v``. The second block divides by 100 for 10,000
  independent single paths.
- Utilization is an Ornstein-Uhlenbeck state with annual reversion speed 1.0,
  innovation correlation 0.7 with the rate state, observed after the first
  quarter of 91 days on ACT/365F. The exponents 1.1, 2 and 0.2 are the sum of
  the two speeds and twice each speed; they are literals here, as in the
  worksheet, so the arithmetic is unchanged.

Produced with Python 3.14.8 (standard library only).
"""

from datetime import date
from math import cosh, exp, sqrt

MEAN_REVERSION = 0.1
SHORT_RATE_VOLATILITY = 0.01
FLAT_RATE = 0.03
VALUATION_DATE = date(2024, 1, 1)
RATE_OBSERVATION_DATE = date(2027, 1, 1)
FINAL_CASH_DATE = date(2027, 1, 11)
FIRST_QUARTER_DAYS = 91
INNOVATION_CORRELATION = 0.7
COMBINED_REVERSION = 1.1
TWICE_UTILIZATION_REVERSION = 2
TWICE_RATE_REVERSION = 0.2
SQRT_ANTITHETIC_PAIRS = 32
SQRT_SINGLE_PATHS = 100
STANDARD_ERRORS = 5


def reversion_integral(years: float) -> float:
    """Hull-White ``B(t) = (1 - exp(-a t)) / a`` for the mean reversion ``a`` of this file."""
    return (1 - exp(-MEAN_REVERSION * years)) / MEAN_REVERSION


def main() -> None:
    """Print the moments and their sampling errors, one labelled value per line."""
    rate_time = (RATE_OBSERVATION_DATE - VALUATION_DATE).days / 365
    cash_time = (FINAL_CASH_DATE - VALUATION_DATE).days / 365
    discount = exp(-FLAT_RATE * cash_time)
    state_variance = SHORT_RATE_VOLATILITY**2 * reversion_integral(2 * rate_time) / 2
    integral_variance = (
        SHORT_RATE_VOLATILITY**2
        / MEAN_REVERSION**2
        * (cash_time - 2 * reversion_integral(cash_time) + reversion_integral(2 * cash_time) / 2)
    )
    state_integral_covariance = (
        SHORT_RATE_VOLATILITY**2
        / MEAN_REVERSION
        * (
            reversion_integral(rate_time)
            - exp(-MEAN_REVERSION * (cash_time - rate_time)) * reversion_integral(2 * rate_time) / 2
        )
    )
    covariance = -discount * state_integral_covariance
    correlation = (
        INNOVATION_CORRELATION
        * (1 - exp(-COMBINED_REVERSION * FIRST_QUARTER_DAYS / 365))
        / COMBINED_REVERSION
        / sqrt(
            (1 - exp(-TWICE_UTILIZATION_REVERSION * FIRST_QUARTER_DAYS / 365))
            / TWICE_UTILIZATION_REVERSION
            * (1 - exp(-TWICE_RATE_REVERSION * FIRST_QUARTER_DAYS / 365))
            / TWICE_RATE_REVERSION
        )
    )

    print("-- 1,024 antithetic pairs --")
    discount_error = discount * sqrt(cosh(integral_variance) - 1) / SQRT_ANTITHETIC_PAIRS
    covariance_error = (
        discount * sqrt(state_variance * integral_variance + state_integral_covariance**2) / SQRT_ANTITHETIC_PAIRS
    )
    print(f"short-rate observation time (ACT/365F years) = {rate_time!r}")
    print(f"final cash time (ACT/365F years) = {cash_time!r}")
    print(f"mean bank discount to the final cash date = {discount!r}")
    print(f"covariance of short rate and bank discount = {covariance!r}")
    print(f"first-quarter utilization/rate correlation = {correlation!r}")
    print(f"standard error of the mean discount = {discount_error!r}")
    print(f"standard error of the covariance = {covariance_error!r}")
    print(f"standard error of the correlation = {(1 - correlation**2) / SQRT_ANTITHETIC_PAIRS!r}")

    print("-- 10,000 independent single paths --")
    discount_error = discount * sqrt(exp(integral_variance) - 1) / SQRT_SINGLE_PATHS
    covariance_error = (
        discount
        * sqrt(
            state_variance * (exp(integral_variance) - 1)
            + state_integral_covariance**2 * (4 * exp(integral_variance) - 3)
        )
        / SQRT_SINGLE_PATHS
    )
    print(f"mean bank discount to the final cash date = {discount!r}")
    print(f"covariance of short rate and bank discount = {covariance!r}")
    print(f"first-quarter utilization/rate correlation = {correlation!r}")
    print(f"standard error of the mean discount = {discount_error!r}")
    print(f"standard error of the covariance = {covariance_error!r}")
    print(f"standard error of the correlation = {(1 - correlation**2) / SQRT_SINGLE_PATHS!r}")
    print(f"five standard errors of the mean discount = {STANDARD_ERRORS * discount_error!r}")
    print(f"five standard errors of the covariance = {STANDARD_ERRORS * covariance_error!r}")
    print(f"five standard errors of the correlation = {STANDARD_ERRORS * (1 - correlation**2) / SQRT_SINGLE_PATHS!r}")


if __name__ == "__main__":
    main()
