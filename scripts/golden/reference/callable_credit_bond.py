"""Daily two-factor lattice worksheet for the callable credit-risky bond: regimes, vega and option value.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.callable_credit_bond``
(about 15 seconds). The script reads no file, imports nothing from the engine
and writes nothing. It imports the schedule and the calibrated lattice from
``scripts.golden.reference.callable_credit_reference``;
``credit_grid_reference`` imports ``BondCase``, ``bond_value`` and
``print_bond`` from this module. Monetary values are USD on a notional of
USD 1,000,000.

Reproduces (all in finstack-quant/valuations/tests/instruments/common/test_callable_credit_baseline.rs;
the cents-level pins are the printed "policy value" rounded to cents):

- :180 and :452  ``985_626.09`` = policy value, rate vol 0.01, hazard vol 0.2, rho 0.0, band 7.0
  (985626.0857421133; tolerance USD 2,893)
- :251  ``995_473.47`` = policy value, rate vol 0.01, hazard vol 0 (995473.4703625329; tolerance USD 446)
- :252  ``996_930.53`` = policy value, rate vol 0, hazard vol 0.02 (996930.5344799125; tolerance USD 614)
- :253  ``990_458.25`` = policy value, rate vol 0.01, hazard vol 0.02, rho 0.0
  (990458.2463015384; tolerance USD 718)
- :254  ``993_462.91`` = policy value, rate vol 0.01, hazard vol 0.02, rho -0.4
  (993462.9105903754; tolerance USD 588)
- :454  ``1_003_777.74`` = straight value, rate vol 0.01, hazard vol 0.2 (1003777.736604997; tolerance USD 3,055)
- :371  comment figures 995,225.20 and 970,567.15 = policy values at rate vol 0.005 and 0.025, hazard vol 0.02
- :396  ``-12_329.02`` = "embedded option vega" line (tolerance USD 1,487)
- :398  ``-19_424.97`` = "embedded option value" line (tolerance USD 1,348)

The two risk pins are differences of the three extra runs, and these
subtractions are this reference's definition of the two quantities:

- embedded option vega = (policy value at rate vol 0.025 - policy value at
  rate vol 0.005) / 2, USD per one point (0.01) of rate volatility, hazard vol
  0.02, rho 0;
- embedded option value = policy value - straight value, both at rate vol
  0.015, hazard vol 0.02, rho 0.

Not pinned by any test found: the "optimal value" column, the standard-error
columns, and the band 8.5 line (a band-width recheck of the band 7.0 line).
The deterministic line here (1003777.7364123215) is the lattice at zero
volatility; the pin at :248 is the closed-form line of
``callable_credit_reference`` (1003777.7364123444), 2.3e-8 away.

Model, as written in this file:

- Valuation date 2025-01-01, bond of ``callable_credit_reference``: 6% fixed
  semiannual 30/360 US, Modified Following on the QuantLib Federal Reserve
  calendar, callable at 102% of par plus accrued from 2027-01-01 to
  2029-01-01. Flat 4% rate, flat 3% hazard, 40% continuous recovery.
- One lattice step per calendar day (``dt = 1 / 365``) to the last payment
  date. Two binomial factors with joint up/up and down/down probability
  ``0.25 * (1 + rho)`` each and mixed probability ``0.25 * (1 - rho)`` each.
  A factor with zero volatility keeps a single state.
- "policy value": the issuer calls where a weighted least-squares quadratic
  in the node rate and hazard, fitted to the holding value with the state
  occupation probabilities as weights, exceeds the call price. The fitted
  rule is then valued exactly on the lattice. "optimal value" applies
  ``min(call price, continuation)`` node by node instead. "straight value"
  has no call.
- Standard-error columns: the lattice carries the second moment of the
  realized discounted payoff and its cross moment with the mirrored state
  (both factors reversed), giving the variance of an antithetic-pair average;
  the column is ``sqrt(variance / 20000)``.

Hard-coded here to mirror production choices, not derived:

- call decisions only on the first and last call dates, month-end days and
  coupon payment dates inside the window (30 decisions);
- the regression basis (1, r, r^2, h, h^2, r*h, reduced on a zero-volatility
  axis) and ``rcond=1e-10``;
- the divisor 20,000 in the standard error (the pricer's 20,000 paths, see
  ``estimator_paths`` at :175);
- the state band: at step ``j`` only positions within ``band * sqrt(j)`` of
  the centre are kept (7.0, rechecked at 8.5); values outside are treated as
  zero probability going forward and zero value going backward;
- the Newton cap and tolerance inside ``calibrated_lattice``.

The original worksheet also printed the wall-clock seconds of each run; those
are not printed here.

Produced with Python 3.14.8, numpy 2.5.1 and QuantLib 1.43 (float64 throughout;
the least-squares fit goes through LAPACK, so another build may differ in the
last digits).
"""

import calendar
from dataclasses import dataclass
from datetime import date, timedelta
import math

import numpy as np

from scripts.golden.reference.callable_credit_reference import (
    CALL_PRICE,
    COUPON_RATE,
    HAZARD_RATE,
    RECOVERY,
    VALUATION_DATE,
    calibrated_lattice,
    coupon_schedule,
    flat_forwards,
)

FIRST_CALL = date(2027, 1, 1)
LAST_CALL = date(2029, 1, 1)
DAY = 1 / 365
ESTIMATOR_PATHS = 20000
LSTSQ_RCOND = 1e-10
DEFAULT_BAND = 7.0
WIDE_BAND = 8.5
USD_PER_UNIT = 1e6
REGIMES = [(0, 0), (0.01, 0), (0, 0.02), (0.01, 0.2), (0.01, 0.02), (0.01, 0.02, -0.4), (0.01, 0.20, 0.0, WIDE_BAND)]
VEGA_LOW_VOL = 0.005
VEGA_MID_VOL = 0.015
VEGA_HIGH_VOL = 0.025
VEGA_HAZARD_VOL = 0.02
VEGA_VOL_POINTS = 2


@dataclass(frozen=True)
class BondCase:
    """Contract, market and reporting scale of one callable bond."""

    origin: date
    coupon_rate: float
    call_price: float
    hazard: float
    scale: float
    unit: str


@dataclass(frozen=True)
class Band:
    """Factor volatilities, joint branch probabilities and the lower state bound kept at each step."""

    rate_vol: float
    hazard_vol: float
    bounds: list[int]
    same: float
    mixed: float


@dataclass(frozen=True)
class BondResult:
    """Scaled values of one run, with the fitted policy and lattice inputs the path check reuses."""

    rate_vol: float
    hazard_vol: float
    rho: float
    band: float
    policy_value: float
    policy_error: float
    optimal_value: float
    straight_value: float
    straight_error: float
    policy: dict[int, np.ndarray]
    coupons: np.ndarray
    calls: dict[int, float]
    risk: list[np.ndarray]
    haz: list[np.ndarray]


USD_BOND = BondCase(
    origin=VALUATION_DATE,
    coupon_rate=COUPON_RATE,
    call_price=CALL_PRICE,
    hazard=HAZARD_RATE,
    scale=USD_PER_UNIT,
    unit="USD",
)


def trim(band: Band, step: int) -> slice:
    """Slice of the full ``step + 1`` node array that lies inside the band."""
    return slice(band.bounds[step], step + 1 - band.bounds[step])


def shape(band: Band, step: int) -> tuple[int, int]:
    """Shape of the kept state grid at a step; a zero-volatility axis has length one."""
    size = step + 1 - 2 * band.bounds[step]
    return (size if band.rate_vol else 1, size if band.hazard_vol else 1)


def padding(band: Band) -> tuple[tuple[int, int], tuple[int, int]]:
    """One zero cell on each side of every stochastic axis, none on a deterministic axis."""
    return ((1, 1) if band.rate_vol else (0, 0), (1, 1) if band.hazard_vol else (0, 0))


def push_forward(band: Band, w: np.ndarray, step: int) -> np.ndarray:
    """State probabilities at ``step + 1`` from those at ``step``, dropping the edge that leaves the band."""
    t = np.pad(w, padding(band))
    if band.rate_vol and band.hazard_vol:
        v = band.same * (t[:-1, :-1] + t[1:, 1:]) + band.mixed * (t[1:, :-1] + t[:-1, 1:])
    elif band.rate_vol:
        v = 0.5 * (t[:-1] + t[1:])
    elif band.hazard_vol:
        v = 0.5 * (t[:, :-1] + t[:, 1:])
    else:
        v = t
    if band.bounds[step + 1] > band.bounds[step]:
        if band.rate_vol:
            v = v[1:-1]
        if band.hazard_vol:
            v = v[:, 1:-1]
    return v


def pull_back(band: Band, w: np.ndarray, step: int) -> np.ndarray:
    """Branch-probability average at ``step`` of values held at ``step + 1``, zero outside the band."""
    t = w if band.bounds[step + 1] == band.bounds[step] else np.pad(w, padding(band))
    if band.rate_vol and band.hazard_vol:
        return band.same * (t[:-1, :-1] + t[1:, 1:]) + band.mixed * (t[1:, :-1] + t[:-1, 1:])
    if band.rate_vol:
        return 0.5 * (t[:-1] + t[1:])
    if band.hazard_vol:
        return 0.5 * (t[:, :-1] + t[:, 1:])
    return t


def mirror(t: np.ndarray) -> np.ndarray:
    """The grid with both factor axes reversed: the antithetic state."""
    return t[::-1, ::-1]


def step_moments(
    ev: np.ndarray, ev2: np.ndarray, eanti: np.ndarray, growth: np.ndarray, cash: np.ndarray
) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Mean, second moment and antithetic cross moment of ``growth * next payoff + cash``."""
    v = growth * ev + cash
    return (
        v,
        growth * growth * ev2 + cash * (2 * v - cash),
        growth * mirror(growth) * eanti + cash * mirror(v) + (v - cash) * mirror(cash),
    )


def standard_error(v: np.ndarray, v2: np.ndarray, anti: np.ndarray, scale: float) -> float:
    """Scaled standard error of the mean of 20,000 antithetic pairs from the root-node moments."""
    var = ((v2 + anti) / 2 - v * v).item()
    return math.sqrt(max(var, 0.0) / ESTIMATOR_PATHS) * scale


def bond_value(
    rate_vol: float = 0.01,
    hazard_vol: float = 0.20,
    rho: float = 0.0,
    band_width: float = DEFAULT_BAND,
    case: BondCase = USD_BOND,
    forwards: tuple[float, ...] | None = None,
) -> BondResult:
    """Value the callable bond on the daily two-factor lattice.

    Args:
        rate_vol: absolute short-rate volatility per square-root year; zero collapses the rate axis.
        hazard_vol: absolute hazard-rate volatility per square-root year; zero collapses the hazard axis.
        rho: correlation of the two binomial factors.
        band_width: number of standard deviations of state positions kept at each step.
        case: contract, market and reporting scale.
        forwards: daily continuously compounded forward rates of the discount curve; the flat 4% curve if omitted.

    Returns:
        The scaled policy, optimal and straight values with their standard errors, and the fitted policy.
    """
    schedule = coupon_schedule(True, case.coupon_rate)
    cash = schedule.cash
    steps = (max(cash) - case.origin).days
    dt = DAY
    dates = [case.origin + timedelta(days=i) for i in range(steps + 1)]
    coupons = np.array([cash.get(day, 0.0) for day in dates])
    calls = {
        i: case.call_price + schedule.accrued(day)
        for i, day in enumerate(dates)
        if FIRST_CALL <= day <= LAST_CALL
        and (day in {FIRST_CALL, LAST_CALL} or day.day == calendar.monthrange(day.year, day.month)[1] or day in cash)
    }
    risk, haz = calibrated_lattice(
        steps, dt, rate_vol, hazard_vol, case.hazard, flat_forwards(steps) if forwards is None else forwards
    )
    # At each level restrict positions to a central band; keep one state on deterministic axes.
    band = Band(
        rate_vol=rate_vol,
        hazard_vol=hazard_vol,
        bounds=[max(0, math.floor((j - band_width * math.sqrt(j)) / 2)) for j in range(steps + 1)],
        same=0.25 * (1 + rho),
        mixed=0.25 * (1 - rho),
    )
    marginal = np.ones((1, 1))
    prob = {}
    for i in range(1, max(calls) + 1):
        marginal = push_forward(band, marginal, i - 1)
        if i in calls:
            prob[i] = marginal.copy()
    v = np.full(shape(band, steps), 1 + coupons[-1])
    v2 = v * v
    anti = v * v
    opt = v
    straight = v
    straight2 = v2
    straight_anti = anti
    policy = {}
    for i in range(steps - 1, -1, -1):
        r = (risk[i][trim(band, i)] if rate_vol else risk[i][:1])[:, None]
        h = (haz[i][trim(band, i)] if hazard_vol else haz[i][:1])[None, :]
        x = (r + h) * dt
        df = np.exp(-x)
        frp = RECOVERY * h * dt * np.divide(-np.expm1(-x), x, out=np.ones_like(x), where=x != 0)
        curr = coupons[i]
        straight, straight2, straight_anti = step_moments(
            pull_back(band, straight, i),
            pull_back(band, straight2, i),
            pull_back(band, straight_anti, i),
            df,
            frp + curr,
        )
        opt = df * pull_back(band, opt, i) + frp
        ev = pull_back(band, v, i)
        if i in calls:
            k = calls[i]
            opt = np.minimum(k, opt)
            rate_state = np.broadcast_to(r, df.shape).ravel()
            hazard_state = np.broadcast_to(h, df.shape).ravel()
            columns = [np.ones_like(rate_state)]
            if rate_vol:
                columns.extend([rate_state, rate_state * rate_state])
            if hazard_vol:
                columns.extend([hazard_state, hazard_state * hazard_state])
            if rate_vol and hazard_vol:
                columns.append(rate_state * hazard_state)
            basis = np.stack(columns, axis=1)
            root_weight = np.sqrt(prob[i].ravel())
            hold = df * ev + frp
            coefficients = np.linalg.lstsq(basis * root_weight[:, None], hold.ravel() * root_weight, rcond=LSTSQ_RCOND)[
                0
            ]
            policy[i] = coefficients
            decision = (basis @ coefficients).reshape(df.shape) > k
            df = np.where(decision, 0.0, df)
            frp = np.where(decision, k, frp)
        opt += curr
        v, v2, anti = step_moments(ev, pull_back(band, v2, i), pull_back(band, anti, i), df, frp + curr)
    return BondResult(
        rate_vol=rate_vol,
        hazard_vol=hazard_vol,
        rho=rho,
        band=band_width,
        policy_value=v.item() * case.scale,
        policy_error=standard_error(v, v2, anti, case.scale),
        optimal_value=opt.item() * case.scale,
        straight_value=straight.item() * case.scale,
        straight_error=standard_error(straight, straight2, straight_anti, case.scale),
        policy=policy,
        coupons=coupons,
        calls=calls,
        risk=risk,
        haz=haz,
    )


def print_bond(result: BondResult, unit: str) -> None:
    """Print one run: inputs in the label, then the five values in ``unit``."""
    print(
        f"callable bond [rate vol {result.rate_vol!r}, hazard vol {result.hazard_vol!r}, rho {result.rho!r}, "
        f"band {result.band!r}, call decisions {len(result.calls)}]: "
        f"policy value ({unit}) = {result.policy_value!r}, "
        f"standard error of a 20,000-pair mean of the policy value ({unit}) = {result.policy_error!r}, "
        f"optimal value ({unit}) = {result.optimal_value!r}, "
        f"straight value ({unit}) = {result.straight_value!r}, "
        f"standard error of a 20,000-pair mean of the straight value ({unit}) = {result.straight_error!r}",
        flush=True,
    )


def main() -> None:
    """Print the seven regime runs, the three rate-volatility runs and the two risk differences."""
    for parameters in REGIMES:
        print_bond(bond_value(*parameters), USD_BOND.unit)
    low = bond_value(VEGA_LOW_VOL, VEGA_HAZARD_VOL)
    mid = bond_value(VEGA_MID_VOL, VEGA_HAZARD_VOL)
    high = bond_value(VEGA_HIGH_VOL, VEGA_HAZARD_VOL)
    for result in (low, mid, high):
        print_bond(result, USD_BOND.unit)
    vega = (high.policy_value - low.policy_value) / VEGA_VOL_POINTS
    option_value = mid.policy_value - mid.straight_value
    print(
        "embedded option vega, (policy value at rate vol 0.025 - policy value at rate vol 0.005) / 2 "
        f"(USD per 0.01 of rate vol) = {vega!r}"
    )
    print(f"embedded option value, policy value - straight value at rate vol 0.015 (USD) = {option_value!r}")


if __name__ == "__main__":
    main()
