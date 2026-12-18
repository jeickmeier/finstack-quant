"""Offline reference values for the rates calibration benchmark preflight checks.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.calibration_rates``.
The script reads no file, writes no file and does not import the engine or
QuantLib; every input is a constant below. Arithmetic is IEEE double and each
value is printed with ``repr`` on its own labelled line.

Reproduces, under ``finstack-quant/calibration/benches/``:

- ``calibration.rs:433`` FRA PV 7158.554404900133 (tolerance USD 0.10).
- ``calibration.rs:212-215`` deposit discount factors 0.9962640099626402,
  0.9887537945712228, 0.9775178339302297 and 0.9548567523575009 (tolerance
  2e-8).
- ``support/ois.rs:13-15`` 0.9962640099626402, 0.9886342906405293 and
  0.9543959190446859 (tolerance 3e-8).
- ``calibration.rs:433`` FRA direct DV01 246.4331877652603 (vs pinned
  246.43318776417846, tolerance USD 0.10; differs by 1.08e-9 USD).
- ``support/fras.rs:11-12`` projection factors 0.9769149568393545 and
  0.9650766828629029 (tolerance 5e-8).
- ``global_calibration.rs:269-272`` and ``:302-303`` the four deposit factors
  of the 2025-01-02 curve, written there with 12 decimals.
- ``calibration.rs:367`` cash-strip discount factors 0.987776268675145 and
  0.9755814999260692, and ``calibration.rs:437-438`` cash-strip FRA PV
  7316.861249445525 and DV01 -243.53402663890938 (tolerance USD 0.10). These
  four come from the two formulas in ``cash_strip_value``; they were not in
  the worksheet this script was written from, but in the script that wrote
  the literals into the bench.

Tool versions the numbers were produced with: Python 3.14.8, NumPy 2.5.1,
macOS arm64.

Conventions, all hard-coded:

- FRA: USD 10 million, fixed rate 4.7%, paying fixed, a 90 to 180 day period
  taken as a quarter of a year. The projection curve chains three 92-day
  simple ACT/360 rates (4.95%, 5.00%, 5.10%) from a spot day 4 days after the
  base date, with knots at days 0, 96, 188 and 280 and monotone cubic
  (PCHIP) interpolation of the factors. The spot factor is the curve's own
  value at day 4, found by repeating the construction 15 times; the count is
  a constant and no convergence test is applied. Discounting to day 90 is
  log-linear between a 31-day deposit at 5.25% and a 92-day deposit at 5.2%,
  both from spot. Direct FRA DV01 (``calibration.rs:433``) applies parallel
  ``+/-1 bp`` continuous zero shifts ``exp(-s * t)`` on ACT/365F discount
  (``90/365``) and ACT/360 projection (``90/360`` and ``180/360``) clocks to the
  calibrated base factors, because ``USD-SOFR-3M`` has no ``short_rate_quotes``.
  The quote-bumped re-bootstrap DV01 is also printed for reference.
- Deposits and OIS: simple ACT/360 from a spot date 2 or 4 days after the base
  date; the spot factor comes from the first deposit with discount factors
  linear between the base date and its maturity. The 1Y OIS swap in
  ``support/ois.rs:15`` exchanges par on day 366 (2026-01-02, 364 days after
  spot day 2) at 4.7% simple ACT/360: ``spot / (1 + 0.047 * 364 / 360)``.
- FRA projection factors: 181 days at 4.7% simple ACT/360, then 92 days at
  4.8%.
- Cash strip: two consecutive 90-day simple rates of 4.95% and 5.00%, each
  period a quarter of a year; the DV01 is half the PV at both rates 1 bp
  lower less the PV at both 1 bp higher.

The interpolation never evaluates the last curve segment, and the slope at
the last knot is not computed.
"""

import math

import numpy as np

FRA_NOTIONAL = 1e7
FRA_FIXED_RATE = 0.047
SPOT_ITERATIONS = 15
PROJECTION_KNOT_DAYS = [0, 96, 188, 280]
DEPOSIT_CASES = [(30, 2), (32, 4)]
PROJECTION_LABEL_DAYS = [181, 273]


def pchip(days: list[int], values: list[float], day: int) -> float:
    """Monotone cubic interpolation of ``values`` at ``day``; valid before the last segment only."""
    widths = np.diff(days)
    slopes = np.diff(values) / widths
    first = ((2 * widths[0] + widths[1]) * slopes[0] - widths[0] * slopes[1]) / (widths[0] + widths[1])
    left_weight = 2 * widths[1:] + widths[:-1]
    right_weight = widths[1:] + 2 * widths[:-1]
    derivatives = [first, *((left_weight + right_weight) / (left_weight / slopes[:-1] + right_weight / slopes[1:]))]
    index = np.searchsorted(days, day) - 1
    position = (day - days[index]) / widths[index]
    return (
        values[index]
        + (values[index + 1] - values[index]) * position * position * (3 - 2 * position)
        + widths[index]
        * position
        * (1 - position)
        * ((1 - position) * derivatives[index] - position * derivatives[index + 1])
    )


def fra_calibrated_factors(shift: float = 0) -> tuple[float, float, float]:
    """Calibrated (discount_90, proj_90, proj_180) factors with quotes moved by ``shift``."""
    spot = (1 + (0.0525 + shift) * 31 / 360) ** (-4 / 31)
    discount = spot / (1 + (0.052 + shift) * 92 / 360)
    discount = (spot / (1 + (0.0525 + shift) * 31 / 360)) ** (6 / 61) * discount ** (55 / 61)
    growth = [1 + (0.0495 + shift) * 92 / 360, 1 + (0.05 + shift) * 92 / 360, 1 + (0.051 + shift) * 92 / 360]
    spot_projection = 1
    for _ in range(SPOT_ITERATIONS):
        factors = [
            1,
            spot_projection / growth[0],
            spot_projection / growth[0] / growth[1],
            spot_projection / growth[0] / growth[1] / growth[2],
        ]
        spot_projection = pchip(PROJECTION_KNOT_DAYS, factors, 4)
    return discount, pchip(PROJECTION_KNOT_DAYS, factors, 90), pchip(PROJECTION_KNOT_DAYS, factors, 180)


def fra_value(shift: float = 0) -> float:
    """FRA PV in USD with every quoted rate moved by ``shift`` (decimal)."""
    discount, p90, p180 = fra_calibrated_factors(shift)
    forward = (p90 / p180 - 1) * 4
    return FRA_NOTIONAL * discount * (forward - FRA_FIXED_RATE) * 0.25 / (1 + forward * 0.25)


def fra_zero_shifted_value(zero_shift: float) -> float:
    """FRA PV in USD under parallel continuous zero-rate shift (ACT/365F discount, ACT/360 proj)."""
    discount_90, p90, p180 = fra_calibrated_factors(0)
    d90 = discount_90 * math.exp(-zero_shift * 90 / 365)
    f90 = p90 * math.exp(-zero_shift * 90 / 360)
    f180 = p180 * math.exp(-zero_shift * 180 / 360)
    forward = (f90 / f180 - 1) * 4
    return FRA_NOTIONAL * d90 * (forward - FRA_FIXED_RATE) * 0.25 / (1 + forward * 0.25)


def cash_strip_factor(shift: float) -> float:
    """Discount factor over the first 90-day period at 4.95% plus ``shift``."""
    return 1 / (1 + (0.0495 + shift) * 0.25)


def cash_strip_value(shift: float) -> float:
    """FRA PV in USD on the two-period cash strip with both rates moved by ``shift`` (decimal)."""
    return FRA_NOTIONAL * cash_strip_factor(shift) * 0.25 * (0.05 + shift - 0.047) / (1 + (0.05 + shift) * 0.25)


def print_fra() -> None:
    """Print the FRA PV, direct zero-shift DV01, and quote-bumped DV01."""
    print(f"FRA PV (USD): {float(fra_value())!r}")
    direct_dv01 = (fra_zero_shifted_value(1e-4) - fra_zero_shifted_value(-1e-4)) / 2
    print(f"FRA DV01, direct parallel 1 bp continuous zero shift (USD): {float(direct_dv01)!r}")
    print(f"FRA DV01, quote-bumped 1 bp on all quotes (USD): {float((fra_value(1e-4) - fra_value(-1e-4)) / 2)!r}")


def print_deposits() -> None:
    """Print the spot factor, deposit discount factors for both spot lags, and 1Y OIS factor."""
    for first_days, spot_days in DEPOSIT_CASES:
        spot = (1 + (first_days - spot_days) * 0.045 / 360) / (1 + first_days * 0.045 / 360)
        label = f"deposits, spot at day {spot_days}"
        print(f"{label}: spot discount factor: {spot!r}")
        for days, rate in [(first_days, 0.045), (90, 0.046), (90, 0.0455), (180, 0.046), (366, 0.0465), (270, 0.0462)]:
            factor = spot / (1 + (days - spot_days) * rate / 360)
            print(f"{label}: discount factor at day {days} for simple rate {rate}: {factor!r}")
        if spot_days == 2:
            ois_1y = spot / (1 + 0.047 * 364 / 360)
            print(f"{label}: 1Y OIS swap discount factor at day 366 (4.7% par): {ois_1y!r}")


def print_projection_factors() -> None:
    """Print the two FRA projection factors once per worksheet label."""
    for label_day in PROJECTION_LABEL_DAYS:
        first = 1 / (1 + 0.047 * 181 / 360)
        print(f"projection factors (worksheet label {label_day}): factor at day 181: {first!r}")
        print(
            f"projection factors (worksheet label {label_day}): factor at day 273: {first / (1 + 0.048 * 92 / 360)!r}"
        )


def print_cash_strip() -> None:
    """Print the cash-strip factors, FRA PV and DV01 (not part of the worksheet)."""
    print(f"cash strip: discount factor at day 90: {cash_strip_factor(0)!r}")
    print(f"cash strip: discount factor at day 180: {cash_strip_factor(0) / 1.0125!r}")
    print(f"cash strip: FRA PV (USD): {cash_strip_value(0)!r}")
    print(
        f"cash strip: FRA DV01, half of PV at -1 bp less PV at +1 bp (USD): {(cash_strip_value(-0.0001) - cash_strip_value(0.0001)) / 2!r}"
    )


def main() -> None:
    """Print every reference value, one labelled line each."""
    print_fra()
    print_deposits()
    print_projection_factors()
    print_cash_strip()


if __name__ == "__main__":
    main()
