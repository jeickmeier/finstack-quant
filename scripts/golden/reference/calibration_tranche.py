"""Offline reference values for the CDS tranche and base-correlation benchmark preflight checks.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.calibration_tranche``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. The curve interpolation, discount bootstrap, hazard
fit and survival function are imported from
``scripts.golden.reference.calibration_cds``.

Reproduces, under ``finstack-quant/calibration/benches/``:

- ``credit_cs01_pricing.rs:754`` tranche PV -809978.0318905 (tolerance
  USD 1.0) and ``:755`` tranche CS01 -37579.175643 (tolerance USD 0.25).
- ``credit_cs01_pricing.rs:867`` correlation delta 19630.670130 (tolerance
  USD 0.25) and ``:869`` tranche par spread 703.294676 bp (tolerance 0.001).
- ``credit_calibration.rs:359-363`` the five index survival probabilities
  (literals carry 12 decimals).
- ``credit_calibration.rs:386-391`` the five base correlations (tolerance
  1e-6, matching ``reference_envelopes.rs:411`` and
  ``performance/base_correlation.rs:202``).

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

Conventions, all hard-coded:

- Pool: 125 equal names, 40% recovery, one Gaussian factor. The loss
  distribution at each coupon date is a conditional binomial integrated with
  224-point Gauss-Legendre over plus and minus ten standard deviations
  (converged; agrees with 160-point over +/-9 sigma to ~1e-13).
- Tranche legs: quarterly dates on the 20th of March, June, September and
  December with the last date at maturity, ACT/360 accrual on the outstanding
  tranche notional, and loss in each period paid at the conditional mean
  default time of a constant hazard over the period, rounded to a whole day.
- First case: base date 2025-01-01, five year 3% to 7% tranche, notional
  USD 10 million, 500 bp running coupon, valued for the protection seller;
  index par spreads 60, 75, 90, 110 and 130 bp at 365, 1,095, 1,825, 2,555
  and 3,650 days; discount factors 0.95, 0.87, 0.78, 0.70 and 0.60 at those
  days, log-linear; payment dates adjusted for weekends only. CS01 is half the
  PV difference for all spreads 1 bp up and down, the correlation delta half
  the difference between correlations 0.26 and 0.24.
- Second case: base date 2026-05-08, discount curve from the six-quote
  bootstrap with linear discount factors, index par spreads 50, 75, 100, 110
  and 120 bp at the June 20 maturities 1, 3, 5, 7 and 10 years out, payment
  dates on QuantLib's US settlement calendar, 100 bp running coupon. Each
  base correlation is solved in turn by QuantLib ``Brent`` on [0.02, 0.7] so
  that protection less premium, divided by the discount factor at day 5,
  equals the quoted upfront; lower detachments keep their solved value.

The five upfront quotes are inputs declared in
``finstack-quant/calibration/examples/market_bootstrap/05_cdx_base_correlation.json``
(``upfront_fraction``, lines 272, 292, 312, 332 and 352). That file's
description says the quotes were produced by pricing each tranche at
correlations 0.20, 0.21, 0.22, 0.23 and 0.24, so the base correlations printed
here are a round trip of those quotes through a second implementation.
"""

from collections.abc import Sequence
from math import comb, pi, sqrt
from statistics import NormalDist

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

from scripts.golden.reference.calibration_cds import (
    BASE_DATE,
    US_SETTLEMENT,
    WEEKENDS_ONLY,
    DiscountFunction,
    calibrate,
    interpolation,
    par_curve,
    root,
    survival,
)

POOL_NAMES = 125
QUADRATURE_POINTS = 224
QUADRATURE_RANGE = 10
DEFAULT_COUNTS = np.arange(126)
COMBINATIONS = np.array([float(comb(125, int(count))) for count in DEFAULT_COUNTS])
TRANCHE_DISCOUNT_KNOTS = [(0, 1.0), (365, 0.95), (1095, 0.87), (1825, 0.78), (2555, 0.70), (3650, 0.60)]
TRANCHE_QUOTE_DAYS = [365, 1095, 1825, 2555, 3650]
TRANCHE_SPREADS_BP = [60, 75, 90, 110, 130]
TRANCHE_CASES = [(0, 0.25), (1, 0.25), (-1, 0.25), (0, 0.26), (0, 0.24)]
INDEX_BASE = ql.Date(8, 5, 2026)
INDEX_SPREADS_BP = [50, 75, 100, 110, 120]
DETACHMENTS = [0.03, 0.07, 0.10, 0.15, 0.30]
# upfront_fraction of the five tranche quotes in
# finstack-quant/calibration/examples/market_bootstrap/05_cdx_base_correlation.json.
UPFRONT_FRACTIONS = [0.6683840994, 0.2868463538, 0.1068773173, 0.0241734717, -0.0322877182]


def factor_quadrature() -> tuple[np.ndarray, np.ndarray]:
    """Gauss-Legendre nodes on the factor range and weights times the standard normal density."""
    nodes, weights = np.polynomial.legendre.leggauss(QUADRATURE_POINTS)
    nodes *= QUADRATURE_RANGE
    weights *= QUADRATURE_RANGE * np.exp(-nodes * nodes / 2) / sqrt(2 * pi)
    return nodes, weights


FACTOR_NODES, FACTOR_WEIGHTS = factor_quadrature()


def distribution(thresholds: Sequence[float], correlation: float) -> np.ndarray:
    """Probability of each default count 0 to 125 at each date, given default ``thresholds``."""
    conditional = np.array([
        [NormalDist().cdf((threshold - sqrt(correlation) * factor) / sqrt(1 - correlation)) for factor in FACTOR_NODES]
        for threshold in thresholds
    ])
    return np.einsum(
        "j,ijk,k->ik",
        FACTOR_WEIGHTS,
        conditional[:, :, None] ** DEFAULT_COUNTS * (1 - conditional[:, :, None]) ** (125 - DEFAULT_COUNTS),
        COMBINATIONS,
    )


def capped_loss(thresholds: Sequence[float], detachment: float, correlation: float) -> np.ndarray | float:
    """Expected pool loss capped at ``detachment`` at each date, as a fraction of the pool."""
    if detachment == 0:
        return 0.0
    return distribution(thresholds, correlation) @ np.minimum(0.6 * DEFAULT_COUNTS / 125, detachment)


def tranche_legs(
    base: ql.Date,
    maturity_days: int,
    discount: DiscountFunction,
    hazard: np.ndarray,
    attachment: float,
    detachment: float,
    attachment_correlation: float,
    detachment_correlation: float,
    calendar: ql.Calendar = WEEKENDS_ONLY,
) -> tuple[float, float]:
    """Protection leg and premium annuity of a tranche per unit tranche notional."""
    anchor = ql.Date(20, 12, base.year() - 1)
    while anchor + ql.Period(3, ql.Months) <= base:
        anchor = anchor + ql.Period(3, ql.Months)
    dates = [anchor]
    while dates[-1] < base + maturity_days:
        dates.append(min(base + maturity_days, dates[-1] + ql.Period(3, ql.Months)))
    days = np.array([day - base for day in dates])
    pay_days = np.array([calendar.adjust(day) - base for day in dates[1:]])
    alive = survival(hazard, days[1:])
    thresholds = [NormalDist().inv_cdf(1 - probability) for probability in alive]
    loss = (
        capped_loss(thresholds, detachment, detachment_correlation)
        - capped_loss(thresholds, attachment, attachment_correlation)
    ) / (detachment - attachment)
    loss_steps = np.diff(np.r_[0, loss])
    prior = np.maximum(0, days[:-1])
    hazard_time = -np.diff(np.log(np.r_[1.0, alive]))
    default_timing = 1 / hazard_time - 1 / np.expm1(hazard_time)
    annuity = np.dot(
        (np.diff(days) * (1 - np.r_[0.0, loss[:-1]]) - (1 - default_timing) * (days[1:] - prior) * loss_steps) / 360,
        discount(pay_days),
    )
    protection = np.dot(loss_steps, discount(prior + np.round((days[1:] - prior) * default_timing)))
    return protection, annuity


def print_tranche() -> None:
    """Print the 3% to 7% tranche PV, par spread, CS01 and correlation delta."""
    discount = interpolation(TRANCHE_DISCOUNT_KNOTS, False)
    values = []
    for shift_bp, correlation in TRANCHE_CASES:
        hazard = calibrate(BASE_DATE, TRANCHE_QUOTE_DAYS, discount, np.array(TRANCHE_SPREADS_BP) + shift_bp)
        protection, annuity = tranche_legs(BASE_DATE, 1825, discount, hazard, 0.03, 0.07, correlation, correlation)
        values.append(1e7 * (0.05 * annuity - protection))
        label = f"3-7% tranche, spreads {shift_bp:+d} bp, correlation {correlation}"
        print(f"{label}: PV to the protection seller (USD): {float(values[-1])!r}")
        print(f"{label}: par spread (bp): {float(protection / annuity * 1e4)!r}")
    print(f"3-7% tranche CS01, central 1 bp (USD): {float((values[1] - values[2]) / 2)!r}")
    print(f"3-7% tranche correlation delta, central 0.01 (USD): {float((values[3] - values[4]) / 2)!r}")


def solve_correlation(
    discount: DiscountFunction,
    hazard: np.ndarray,
    maturity_days: int,
    attachment: float,
    detachment: float,
    attachment_correlation: float,
    upfront: float,
) -> float:
    """Detachment correlation at which the tranche's upfront equals ``upfront``."""

    def cash(correlation: float) -> float:
        """Upfront fraction of tranche notional at the trial correlation."""
        protection, annuity = tranche_legs(
            INDEX_BASE,
            maturity_days,
            discount,
            hazard,
            attachment,
            detachment,
            attachment_correlation,
            correlation,
            US_SETTLEMENT,
        )
        return (protection - 0.01 * annuity) / discount(5)

    def error(correlation: float) -> float:
        """Model upfront less the quoted upfront."""
        return cash(correlation) - upfront

    return root(error, 0.02, 0.7)


def print_base_correlation() -> None:
    """Print the index survival probabilities and the five solved base correlations."""
    discount = interpolation(par_curve(INDEX_BASE, True))
    nodes = [ql.Date(20, 6, 2026 + years) - INDEX_BASE for years in [1, 3, 5, 7, 10]]
    hazard = calibrate(INDEX_BASE, nodes, discount, INDEX_SPREADS_BP)
    for day, probability in zip(nodes, survival(hazard, nodes), strict=True):
        print(f"index survival probability at day {day}: {float(probability)!r}")
    attachment_correlation = 0
    attachment = 0
    for detachment, upfront in zip(DETACHMENTS, UPFRONT_FRACTIONS, strict=True):
        correlation = solve_correlation(
            discount, hazard, nodes[2], attachment, detachment, attachment_correlation, upfront
        )
        print(f"base correlation at detachment {detachment} for quoted upfront {upfront}: {float(correlation)!r}")
        attachment_correlation = correlation
        attachment = detachment


def main() -> None:
    """Print every reference value, one labelled line each."""
    print_tranche()
    print_base_correlation()


if __name__ == "__main__":
    main()
