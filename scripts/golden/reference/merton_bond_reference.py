"""Merton terminal-default worksheet for fixed, step-up and toggle-PIK bonds.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.merton_bond_reference``.
The script reads no file, imports nothing from the engine and writes nothing.
Values are per 100 of face.

Reproduces (paths under finstack-quant/valuations/fixed-income/):

- src/bond/types/tests/stepup.rs:332  ``101.011_144_397_923_25`` = "CORP-TEST" value (tolerance 0.693);
  the comment at :325 quotes its default probability 0.1618396725 and at :328 its standard error 0.13853,
  and the tolerance is its "five standard errors" figure 0.692648790779353 rounded up
- src/bond/types/tests/stepup.rs:766  ``95.188_073_285_331_44`` = "CONST 3%" value (1e-9)
- src/bond/types/tests/stepup.rs:771  ``112.590_742_552_449_6`` = "STEPUP-3TO8PCT" value (1e-9)
- src/bond/pricing/merton_mc/pricer.rs:504  ``100.223_602_756_941_92`` = "gilt" value (1e-6)
- src/bond/pricing/merton_mc/pricer.rs:429  ``104.13133133161215`` = "MERTON_SEASONED" value
- src/bond/pricing/merton_mc/pricer.rs:277  ``105.526_374_650_762_2`` = "cash bond" value (tolerance 0.49,
  its "five standard errors" figure 0.4898827140032183 rounded up); the comment at :276 quotes its default
  probability 0.0334942824
- src/bond/pricing/merton_mc/pricer.rs:367  ``116.527_289_743_34`` = toggle integral (tolerance 0.57). The pin
  has 11 decimals and is the 72-node line (116.52728974333986) rounded; the 96-node line (116.52728974333418)
  rounds to ...33 and the 128-node line (116.52728974334703) to ...35. The three agree to about 1.3e-11. The
  comment at :364 quotes the simulated standard error 0.113.

Model, as written in this file:

- Every payment time is ACT/365 from the valuation date to the payment date,
  rolled Following on the named QuantLib calendar. Discounting is flat and
  continuously compounded at the stated rate.
- Terminal-default value: all coupons before the last date are certain. At
  the last date the holder receives par plus coupon unless the asset value,
  a lognormal with log drift ``rate - vol^2 / 2``, is below the debt barrier,
  in which case the holder receives 40 (the loss is 60 plus the coupon). With ``ratio`` the
  initial asset value over the barrier, the default probability is
  ``0.5 * erfc(k / sqrt(2))`` with ``k = (log(ratio) + (rate - vol^2 / 2) * T) / (vol * sqrt(T))``.
- "standard error" is the standard error of the mean of 5,000 antithetic
  pairs of the terminal default indicator times the loss, in closed form:
  ``0.5 * loss * sqrt(2 * p * (1 - 2 * p) / 5000)``.
- Toggle bond (the "cash bond" of ``test_bond_and_config`` with an 8% toggle,
  pricer.rs:330-347): eight semiannual dates from 2025-07-15, asset/barrier 2,
  asset volatility 0.2, rate 0.03, coupon 4% of the accreted balance per
  period. On each date before the last the coupon is capitalised (balance
  times 1.04) when the asset value is below balance / 0.8, otherwise paid. At
  the last date the holder receives 1.04 times the balance if the asset value
  is above 100, else 0.4 times the balance. The integral carries the density
  of the log asset ratio on a Gauss-Legendre grid for each count of earlier
  capitalisations, with the grid split at -5, 0, 5 and at every toggle
  threshold ``log(1.04^k / 0.8)``.
- "simulated": 500,000 antithetic pairs of the same toggle rule
  (``numpy.random.default_rng(412051)``); the error printed is the standard
  deviation of the pair means over ``sqrt(5000)``.

Inputs and where they are declared:

- "CORP-TEST": ``MertonModel::new(200.0, 0.25, 100.0, 0.04, ...)``, 5% semiannual, valued 2024-01-15
  (stepup.rs:303-323): ratio 2, volatility 0.25, rate 0.04.
- "CONST 3%" and "STEPUP-3TO8PCT": ``MertonModel::new(500.0, 0.05, 100.0, 0.04, ...)``, annual coupons, valued
  2025-01-01 (stepup.rs:704-760): ratio 5, volatility 0.05, rate 0.04.
- "cash bond" and the toggle bond: ``MertonModel::new(200.0, 0.20, 100.0, 0.03, ...)``, 5% semiannual, valued
  2025-01-15 (``test_bond_and_config``, pricer.rs:253): ratio 2, volatility 0.2, rate 0.03.
- "gilt" and "MERTON_SEASONED": the tests use ``default_free_config``
  (``MertonModel::new(1.0e9, 1e-8, 1.0, 0.04, ...)``, pricer.rs:381). This script does not use those asset
  inputs; it uses ratio 5 and volatility 0.05, under which the printed default probability is below 1e-59,
  so the value is the default-free discounted value to float precision either way. Only the rate 0.04, the
  coupons and the dates are shared with the fixtures.

Hard-coded here, not derived:

- the 40 recovery per 100 and the 5,000 pairs (``MertonMcConfig::new(merton, 0.40)`` and the pricer's default
  path count, ``num_paths`` at stepup.rs:329);
- log-asset drift 0.01 and variance rate 0.04 in the toggle integral, the
  literals for ``0.03 - 0.2^2 / 2`` and ``0.2^2``;
- the terminal default test ``x > 0`` in both toggle routines, which compares
  the asset value with the original 100 of debt and not with the accreted
  balance;
- the integration range of five log units either side and the orders 72, 96
  and 128, which are this script's own choices; none is claimed to be
  converged beyond the agreement printed.

Produced with Python 3.14.8, numpy 2.5.1 and QuantLib 1.43 (float64 throughout).
"""

from datetime import date
from itertools import pairwise
import math

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

LOSS_PER_100 = 60
PAR = 100
PAIRS = 5000
TOGGLE_RATE = 0.03
TOGGLE_VOL = 0.2
TOGGLE_DRIFT = 0.01
TOGGLE_VARIANCE_RATE = 0.04
TOGGLE_COUPON = 0.04
TOGGLE_GROWTH = 1.04
TOGGLE_LEVERAGE = 0.8
TOGGLE_DEFAULT_FACTOR = 0.4
TOGGLE_INITIAL_RATIO = 2
TOGGLE_THRESHOLD_BASE = 80
TOGGLE_STATES = 8
TOGGLE_LAST = 7
TOGGLE_ORDERS = [72, 96, 128]
SIMULATION_SEED = 412051
SIMULATION_PAIRS = 500000


def payment_times(
    label: str, calendar: ql.Calendar, as_of: date, first: tuple[int, int, int], count: int, step: int = 6
) -> np.ndarray:
    """Print the payment dates and return their ACT/365 times from ``as_of``.

    Args:
        label: name printed with the dates.
        calendar: QuantLib calendar the unadjusted dates are rolled on, Following.
        as_of: valuation date.
        first: day, month and year of the first unadjusted payment date.
        count: number of payment dates.
        step: months between unadjusted payment dates.

    Returns:
        Times in years, one per payment date.
    """
    day, month, year = first
    dates = [
        calendar.adjust(ql.Date(day, month, year) + ql.Period(step * i, ql.Months), ql.Following).to_date()
        for i in range(count)
    ]
    print(f"{label}: payment dates {', '.join(d.isoformat() for d in dates)}")
    return np.array([(d - as_of).days / 365 for d in dates])


def print_terminal_value(
    label: str, times: np.ndarray, coupons: list[float], rate: float, vol: float, ratio: float
) -> None:
    """Print the terminal-default value, default probability and closed-form sampling error of one bond.

    Args:
        label: name printed with the values.
        times: payment times in years.
        coupons: coupon per 100 of face on each payment date.
        rate: flat continuously compounded rate, used for discounting and as the asset drift.
        vol: asset volatility.
        ratio: initial asset value over the debt barrier.
    """
    dfs = np.exp(-rate * times)
    maturity = times[-1]
    k = (math.log(ratio) + (rate - 0.5 * vol**2) * maturity) / (vol * math.sqrt(maturity))
    default_probability = 0.5 * math.erfc(k / math.sqrt(2))
    loss = (LOSS_PER_100 + coupons[-1]) * dfs[-1]
    value = dfs @ coupons + dfs[-1] * PAR - loss * default_probability
    standard_error = 0.5 * loss * math.sqrt(2 * default_probability * (1 - 2 * default_probability) / PAIRS)
    print(
        f"{label}: value (per 100 face) = {float(value)!r}, terminal default probability = {default_probability!r}, "
        f"standard error of a 5,000-pair mean (per 100 face) = {float(standard_error)!r}, "
        f"five standard errors (per 100 face) = {float(5 * standard_error)!r}"
    )


def transition_density(x: np.ndarray, dt: float) -> np.ndarray:
    """Normal density of a log-asset move ``x`` over ``dt`` years, drift 0.01 and variance rate 0.04."""
    return np.exp(-0.5 * (x - TOGGLE_DRIFT * dt) ** 2 / (TOGGLE_VARIANCE_RATE * dt)) / math.sqrt(
        2 * math.pi * TOGGLE_VARIANCE_RATE * dt
    )


def print_toggle_integral(times: np.ndarray, order: int) -> None:
    """Print the toggle-PIK bond value by Gauss-Legendre integration with ``order`` nodes per panel.

    The log asset ratio is integrated conditional on the number of earlier capitalised coupons.
    """
    base = math.log(TOGGLE_INITIAL_RATIO)
    z, w = np.polynomial.legendre.leggauss(order)
    cuts = sorted(set([-5.0, 0.0, 5.0] + [math.log(TOGGLE_GROWTH**k / TOGGLE_LEVERAGE) for k in range(TOGGLE_LAST)]))
    x = np.concatenate([lo + (hi - lo) * (1 + z) / 2 for lo, hi in pairwise(cuts)])
    weight = np.concatenate([(hi - lo) / 2 * w for lo, hi in pairwise(cuts)])
    marginal = np.zeros((TOGGLE_STATES, len(x)))
    marginal[0] = transition_density(x - base, times[0]) * weight
    pv = 0.0
    debt = (TOGGLE_GROWTH ** np.arange(TOGGLE_STATES))[:, None] * PAR
    pik = x[None, :] < np.log(debt / TOGGLE_THRESHOLD_BASE)
    for i, t in enumerate(times):
        if i == TOGGLE_LAST:
            pv += (
                math.exp(-TOGGLE_RATE * t)
                * (marginal * debt * np.where(x > 0, TOGGLE_GROWTH, TOGGLE_DEFAULT_FACTOR)).sum()
            )
        else:
            pv += math.exp(-TOGGLE_RATE * t) * TOGGLE_COUPON * (marginal * debt * (~pik)).sum()
            moved = np.where(pik, 0, marginal) + np.roll(np.where(pik, marginal, 0), 1, axis=0)
            marginal = (moved @ transition_density(x[None, :] - x[:, None], times[i + 1] - t)) * weight
    print(
        f"toggle bond, {order}-node integral: value (per 100 face) = {float(pv)!r}, "
        f"total probability carried to the last date = {float(marginal.sum())!r}"
    )


def print_toggle_simulation(times: np.ndarray) -> None:
    """Print the toggle-PIK bond value on 500,000 antithetic pairs and the implied error of 5,000 pairs."""
    rng = np.random.default_rng(SIMULATION_SEED)
    count = SIMULATION_PAIRS
    x = np.full((2, count), math.log(TOGGLE_INITIAL_RATIO))
    debt = np.full((2, count), 100.0)
    pv = np.zeros_like(debt)
    for i, t in enumerate(times):
        dt = t - (times[i - 1] if i else 0.0)
        z = rng.normal(size=count)
        x += TOGGLE_DRIFT * dt + TOGGLE_VOL * math.sqrt(dt) * np.stack([z, -z])
        if i == TOGGLE_LAST:
            pv += math.exp(-TOGGLE_RATE * t) * debt * np.where(x > 0, TOGGLE_GROWTH, TOGGLE_DEFAULT_FACTOR)
        else:
            pik = x < np.log(debt / TOGGLE_THRESHOLD_BASE)
            pv += math.exp(-TOGGLE_RATE * t) * TOGGLE_COUPON * debt * (~pik)
            debt *= np.where(pik, TOGGLE_GROWTH, 1.0)
    print(
        f"toggle bond, simulated on {count} antithetic pairs: mean (per 100 face) = {float(pv.mean())!r}, "
        f"implied standard error of a 5,000-pair mean (per 100 face) = "
        f"{float(pv.mean(axis=0).std() / math.sqrt(PAIRS))!r}"
    )


def main() -> None:
    """Print the six terminal-default bonds, the toggle integral at three orders and the simulation."""
    fed = ql.UnitedStates(ql.UnitedStates.FederalReserve)
    uk = ql.UnitedKingdom(ql.UnitedKingdom.Settlement)
    weekends = ql.WeekendsOnly()
    times = payment_times("CORP-TEST", fed, date(2024, 1, 15), (15, 7, 2024), 20)
    print_terminal_value("CORP-TEST", times, [2.5] * 20, 0.04, 0.25, 2)
    times = payment_times("CONST 3% and STEPUP-3TO8PCT", weekends, date(2025, 1, 1), (1, 1, 2026), 5, 12)
    print_terminal_value("CONST 3%", times, [3] * 5, 0.04, 0.05, 5)
    print_terminal_value("STEPUP-3TO8PCT", times, [3] + [8] * 4, 0.04, 0.05, 5)
    times = payment_times("gilt", uk, date(2025, 4, 14), (7, 9, 2025), 10)
    print_terminal_value("gilt", times, [2] * 10, 0.04, 0.05, 5)
    times = payment_times("MERTON_SEASONED", fed, date(2025, 4, 14), (14, 7, 2025), 7)
    print_terminal_value("MERTON_SEASONED", times, [2.5] * 7, 0.04, 0.05, 5)
    times = payment_times("cash bond and toggle bond", fed, date(2025, 1, 15), (15, 7, 2025), 8)
    print_terminal_value("cash bond", times, [2.5] * 8, 0.03, 0.2, 2)
    for order in TOGGLE_ORDERS:
        print_toggle_integral(times, order)
    print_toggle_simulation(times)


if __name__ == "__main__":
    main()
