"""Offline reference values for the CDS and CDS index spread-risk benchmark preflight checks.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.calibration_credit_risk``.
The script reads no file, writes no file and does not import the engine; every
input is a constant below. The curve interpolation, CDS legs and hazard fit
are imported from ``scripts.golden.reference.calibration_cds``.

Reproduces, in ``finstack-quant/calibration/benches/credit_cs01_pricing.rs``
(literals carry 10 decimals; tolerances are those of the bench helpers:
USD 0.20 on PV and CS01, USD 0.0001 on DV01):

- ``:107-110`` the four hazard rates of the single-name curve.
- ``:151``, ``:260-263`` and ``:316`` single-name CDS PV and par-quote CS01
  for the 1, 3, 5 and 10 year contracts.
- ``:156-159`` the 5 year contract's CS01 to each of the four quotes.
- ``:339-371`` discount-curve DV01 with the hazard curve held (parallel,
  the sum of the buckets and the 11 buckets) for the 5 and 10 year contracts.
- ``:377-409`` the same with the hazard curve refitted after each bump.
- ``:562-565`` and ``:602-619`` CDS index PV, par spread, risky PV01 and
  par-quote CS01.

Does not reproduce: ``credit_cs01_pricing.rs:153``, the 5 year bucketed CS01
total 4529.5874120408. It is the sum of the four 5 year quote CS01 values
printed here (4529.587412040804 when added in the order printed), but the
script does not print that sum.

Tool versions the numbers were produced with: Python 3.14.8, QuantLib 1.43,
NumPy 2.5.1, macOS arm64.

Conventions, all hard-coded:

- Base date 2025-01-01, notional USD 10 million, 100 bp running coupon, 40%
  recovery, premium accrual from the base date (no accrued rebate). Contracts
  mature on 1 January 2026, 2028, 2030 and 2035; the par quotes that fit the
  hazard curve mature 365, 1,095, 1,825 and 3,650 days after the base date.
- Single name: discount factors 0.98, 0.94, 0.88 and 0.70 at those four day
  counts, linear in the factor; quotes 100, 110, 120 and 150 bp.
- Index: discount factors 0.98, 0.96, 0.88 and 0.70 at 1, 2, 5 and 10 years,
  interpolated with a monotone-convex forward scheme on ACT/365F and tabulated
  on whole days; quotes 120, 150, 180 and 210 bp.
- CS01 is half the PV difference between refits with the quotes 1 bp higher
  and 1 bp lower. DV01 is half the PV difference between continuously
  compounded zero-rate shifts of +1 bp and -1 bp on ACT/365F; a bucket shift
  is a triangular weight on the key times 0.25, 0.5, 1, 2, 3, 4, 5, 6, 7, 8
  and 10 years, flat outside the first and last.
"""

from math import exp

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from scripts.golden.reference.calibration_cds import (
    BASE_DATE,
    DiscountFunction,
    calibrate,
    cds_legs,
    interpolation,
)

QUOTE_NODES = np.array([365, 1095, 1825, 3650])
SINGLE_NAME_DISCOUNT = interpolation(list(zip([0, *QUOTE_NODES], [1.0, 0.98, 0.94, 0.88, 0.70], strict=True)))
BUCKET_YEARS = [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0]
SINGLE_NAME_QUOTES_BP = (100.0, 110.0, 120.0, 150.0)
INDEX_QUOTES_BP = (120.0, 150.0, 180.0, 210.0)
CONTRACT_YEARS = (1, 3, 5, 10)
INDEX_GRID_DAYS = 3700
LAST_KNOT_YEARS = 10
STEEP_RATIO = 2


def segment_shape(position: float, left: float, right: float) -> float:
    """Integrated forward adjustment within a segment at ``position`` in [0, 1].

    ``left`` and ``right`` are the instantaneous forwards at the segment's
    ends less its average forward.
    """
    if abs(right / left) > STEEP_RATIO:
        width = 3 * left / (left - right)
        return left * position + (right - left) * max(0, position - 1 + width) ** 3 / (3 * width**2)
    if abs(left / right) > STEEP_RATIO:
        return -segment_shape(1 - position, right, left)
    return position * (1 - position) * (left * (1 - position) - right * position)


def index_discount(days: np.ndarray) -> np.ndarray:
    """Index discount factors at ``days`` from the monotone-convex forward scheme."""
    knot_years = [0.0, 1.0, 2.0, 5.0, 10.0]
    knot_factors = [1.0, 0.98, 0.96, 0.88, 0.7]
    widths = np.diff(knot_years)
    averages = -np.diff(np.log(knot_factors)) / widths
    forwards = (averages[1:] * widths[:-1] + averages[:-1] * widths[1:]) / (widths[:-1] + widths[1:])
    forwards = np.r_[1.5 * averages[0] - 0.5 * forwards[0], forwards, 1.5 * averages[-1] - 0.5 * forwards[-1]]

    def discount(years: float) -> float:
        """Discount factor at ``years``, with a flat forward after ten years."""
        if years >= LAST_KNOT_YEARS:
            return knot_factors[-1] * exp(-forwards[-1] * (years - 10))
        segment = np.searchsorted(knot_years, years, side="right") - 1
        position = (years - knot_years[segment]) / widths[segment]
        return knot_factors[segment] * exp(
            -widths[segment]
            * (
                averages[segment] * position
                + segment_shape(
                    position, forwards[segment] - averages[segment], forwards[segment + 1] - averages[segment]
                )
            )
        )

    return np.vectorize(discount)(np.array(days) / 365)


def tabulated_index_discount() -> DiscountFunction:
    """Index discount function that looks whole days up in a table built once."""
    grid = index_discount(np.arange(INDEX_GRID_DAYS))

    def discount(day: int) -> np.ndarray:
        """Tabulated discount factor at whole day ``day``."""
        return grid[np.asarray(day)]

    return discount


def contract_days() -> list[int]:
    """Days from the base date to each contract maturity."""
    return [ql.Date(1, 1, 2025 + years) - BASE_DATE for years in CONTRACT_YEARS]


def prices(discount: DiscountFunction, hazard: np.ndarray) -> np.ndarray:
    """Per contract: PV in USD, par spread in bp and 1,000 times the risky annuity."""
    result = []
    for maturity_days in contract_days():
        protection, annuity = cds_legs(BASE_DATE, maturity_days, discount, 0)(hazard)
        result.append((1e7 * (protection - 0.01 * annuity), protection / annuity * 1e4, 1e3 * annuity))
    return np.array(result)


def quote_risk(discount: DiscountFunction, quotes_bp: np.ndarray, quote_index: int | None) -> np.ndarray:
    """PV change in USD per contract for +1 bp on one quote, or on all quotes when ``quote_index`` is None."""

    def point(shift_bp: int) -> np.ndarray:
        """Contract PVs after refitting with the quote shift ``shift_bp``."""
        shifted = quotes_bp.copy()
        if quote_index is None:
            shifted += shift_bp
        else:
            shifted[quote_index] += shift_bp
        return prices(discount, calibrate(BASE_DATE, QUOTE_NODES, discount, shifted))[:, 0]

    return (point(1) - point(-1)) / 2


def rate_risk(base_hazard: np.ndarray, quotes_bp: np.ndarray, bucket: int | None, refit: bool) -> np.ndarray:
    """PV change in USD of the 5 and 10 year single-name contracts for +1 bp on the zero curve.

    ``bucket`` None is a parallel shift; otherwise the index of the key time.
    ``refit`` refits the hazard curve to the quotes on each shifted curve.
    """

    def point(shift_bp: int) -> np.ndarray:
        """PVs of the last two contracts on the curve shifted by ``shift_bp``."""

        def shifted_discount(day: np.ndarray) -> np.ndarray:
            """Single-name discount factor at ``day`` on the shifted curve."""
            years = np.array(day) / 365
            weight = 1.0 if bucket is None else np.interp(years, BUCKET_YEARS, np.eye(len(BUCKET_YEARS))[bucket])
            return SINGLE_NAME_DISCOUNT(day) * np.exp(-shift_bp * years * weight * 1e-4)

        hazard = calibrate(BASE_DATE, QUOTE_NODES, shifted_discount, quotes_bp) if refit else base_hazard
        return prices(shifted_discount, hazard)[2:, 0]

    return (point(1) - point(-1)) / 2


def print_contract_table(label: str, table: np.ndarray) -> None:
    """Print PV, par spread, risky PV01 and par-quote CS01 for each contract."""
    columns = ("PV (USD)", "par spread (bp)", "risky annuity times 1,000", "CS01 to all quotes +1 bp (USD)")
    for years, row in zip(CONTRACT_YEARS, table, strict=True):
        for column, value in zip(columns, row, strict=True):
            print(f"{label} {years}Y, {column}: {float(value)!r}")


def print_single_name() -> None:
    """Print the single-name CDS values, quote risks, discount risks and hazard rates."""
    quotes_bp = np.array(SINGLE_NAME_QUOTES_BP)
    base_hazard = calibrate(BASE_DATE, QUOTE_NODES, SINGLE_NAME_DISCOUNT, quotes_bp)
    rows = prices(SINGLE_NAME_DISCOUNT, base_hazard).T
    parallel = quote_risk(SINGLE_NAME_DISCOUNT, quotes_bp, None)
    print_contract_table("CDS", np.column_stack([*rows, parallel]))
    quote_buckets = np.array([quote_risk(SINGLE_NAME_DISCOUNT, quotes_bp, index) for index in range(4)])
    for index, row in enumerate(quote_buckets):
        for years, value in zip(CONTRACT_YEARS, row, strict=True):
            print(f"CDS {years}Y, CS01 to quote {index + 1} of 4 +1 bp (USD): {float(value)!r}")
    rates = np.array([
        [rate_risk(base_hazard, quotes_bp, bucket, refit) for bucket in [None, *range(11)]] for refit in [False, True]
    ])
    by_contract = rates.transpose((0, 2, 1))
    bucket_sums = rates[:, 1:, :].sum(axis=1)
    for refit_index, mode in enumerate(("hazard curve held", "hazard curve refitted")):
        for contract_index, years in enumerate(CONTRACT_YEARS[2:]):
            values = by_contract[refit_index][contract_index]
            print(f"CDS {years}Y, {mode}, parallel DV01 (USD): {float(values[0])!r}")
            for key_years, value in zip(BUCKET_YEARS, values[1:], strict=True):
                print(f"CDS {years}Y, {mode}, DV01 at the {key_years} year key (USD): {float(value)!r}")
    for refit_index, mode in enumerate(("hazard curve held", "hazard curve refitted")):
        for contract_index, years in enumerate(CONTRACT_YEARS[2:]):
            total = bucket_sums[refit_index][contract_index]
            print(f"CDS {years}Y, {mode}, sum of the 11 key DV01s (USD): {float(total)!r}")
    for day, rate in zip(QUOTE_NODES, base_hazard[QUOTE_NODES - 1], strict=True):
        print(f"CDS hazard rate on the segment ending day {day} (annual, ACT/365F): {float(rate)!r}")


def print_index() -> None:
    """Print the CDS index values and par-quote CS01."""
    quotes_bp = np.array(INDEX_QUOTES_BP)
    discount = tabulated_index_discount()
    hazard = calibrate(BASE_DATE, QUOTE_NODES, discount, quotes_bp)
    rows = prices(discount, hazard).T
    parallel = quote_risk(discount, quotes_bp, None)
    print_contract_table("CDS index", np.column_stack([*rows, parallel]))


def main() -> None:
    """Print every reference value, one labelled line each."""
    print_single_name()
    print_index()


if __name__ == "__main__":
    main()
