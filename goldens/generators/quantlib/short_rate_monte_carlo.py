"""Hull-White Bermudan swaption priced by least-squares Monte Carlo.

The external QuantLib finite-difference reference is shared with the tree fixture.
An independent Gaussian simulation refits the holder policy for each parallel
shift and each replication. Its between-replication standard deviation measures
the complete estimator's sampling uncertainty, including movement of the fitted
exercise policy. The qualification preserves the original dollar error limits.
The path count is large enough for three deviations of the DV01 to fit inside its
limit: at 100,000 groups the limit was 1.5 deviations, so about one seed in ten failed.
"""

from __future__ import annotations

from collections.abc import Callable
from datetime import date
import math
from typing import Any

import numpy as np

from .common import VALUATION_DATE
from .short_rate import (
    EXERCISE_DATES,
    FLAT_RATE,
    MEAN_REVERSION,
    NOTIONAL,
    SIGMA,
    STRIKE,
    build_hull_white_bermudan_swaption,
)

CAPTURED_ON = "2026-12-31"
PATHS = 400_000
REPLICATIONS = 24
DEVIATION_SEED = 42
SWAP_END = date(2032, 4, 30)
REFERENCE_ERROR = 1e-6
# Dollar error ceilings of the previously qualified 12,500-group fixture.
MAX_DV01_ERROR = 42.93430310526479
MAX_NPV_ERROR = 7245.074944566462


def _round_up(value: float) -> float:
    """Round a positive number up to two significant figures."""
    scale = 10.0 ** (math.floor(math.log10(value)) - 1)
    return math.ceil(value / scale) * scale


def _integrated_variance(start: float, end: float) -> float:
    """Variance of the Hull-White factor's time integral contribution between two times."""
    span = end - start
    a = MEAN_REVERSION
    return SIGMA**2 / a**2 * (span + 2.0 / a * math.exp(-a * span) - 0.5 / a * math.exp(-2.0 * a * span) - 1.5 / a)


def _rollback(
    exercise: np.ndarray,
    payments: np.ndarray,
    states: list[np.ndarray],
    log_discounts: list[np.ndarray],
    shift: float,
) -> float:
    """Value the physical payer swaption by refitting its policy on the simulated panel."""
    accruals = payments - exercise
    rate = FLAT_RATE + shift
    pv = np.zeros(2 * PATHS)
    for i in reversed(range(len(exercise))):
        now = exercise[i]
        annuity = np.zeros_like(pv)
        bond = np.ones_like(pv)
        for j in range(i, len(payments)):
            maturity = payments[j]
            b = -math.expm1(-MEAN_REVERSION * (maturity - now)) / MEAN_REVERSION
            convexity = 0.5 * (
                _integrated_variance(now, maturity)
                - _integrated_variance(0.0, maturity)
                + _integrated_variance(0.0, now)
            )
            bond = np.exp(-rate * (maturity - now) - b * states[i] + convexity)
            annuity += accruals[j] * bond
        swap_rate = (1.0 - bond) / annuity
        intrinsic = NOTIONAL * annuity * (swap_rate - STRIKE)
        df = np.exp(log_discounts[i] - rate * now)
        if i == len(exercise) - 1:
            pv = df * np.maximum(intrinsic, 0.0)
        else:
            itm = intrinsic > 0.0
            current = swap_rate[itm]
            coordinate = (current - current.mean()) / current.std()
            coeffs = np.polynomial.polynomial.polyfit(coordinate, pv[itm] / df[itm], 3)
            fitted = np.polynomial.polynomial.polyval(coordinate, coeffs)
            exercised = np.flatnonzero(itm)[intrinsic[itm] > fitted]
            pv[exercised] = df[exercised] * intrinsic[exercised]
    return float(pv.mean())


def _estimator_deviations() -> tuple[float, float]:
    """Estimate NPV and 1bp central DV01 dispersion from independent full policy fits."""
    valuation = date.fromisoformat(VALUATION_DATE)
    exercise = np.array([(date.fromisoformat(day) - valuation).days / 365 for day in EXERCISE_DATES])
    payments = np.append(exercise[1:], (SWAP_END - valuation).days / 365)
    npvs = []
    dv01s = []
    for seed in np.random.SeedSequence(DEVIATION_SEED).spawn(REPLICATIONS):
        rng = np.random.default_rng(seed)
        x = np.zeros(PATHS)
        integral = np.zeros(PATHS)
        states = []
        log_discounts = []
        previous = 0.0
        for t in exercise:
            dt = t - previous
            a = MEAN_REVERSION
            b = -math.expm1(-a * dt) / a
            state_std = SIGMA * math.sqrt(-math.expm1(-2 * a * dt) / (2 * a))
            shared = SIGMA**2 * b**2 / (2 * state_std)
            residual = math.sqrt(_integrated_variance(0.0, dt) - shared**2)
            z, w = rng.standard_normal((2, PATHS))
            integral = integral + b * x + shared * z + residual * w
            x = math.exp(-a * dt) * x + state_std * z
            states.append(np.concatenate((x, -x)))
            log_discounts.append(-np.concatenate((integral, -integral)) - 0.5 * _integrated_variance(0.0, t))
            previous = t

        npvs.append(_rollback(exercise, payments, states, log_discounts, 0.0))
        up = _rollback(exercise, payments, states, log_discounts, 0.0001)
        down = _rollback(exercise, payments, states, log_discounts, -0.0001)
        dv01s.append((up - down) / 2.0)
    return _round_up(float(np.std(npvs, ddof=1))), _round_up(float(np.std(dv01s, ddof=1)))


def build_hull_white_bermudan_swaption_monte_carlo() -> dict[str, Any]:
    """Build the Bermudan payer swaption fixture priced by least-squares Monte Carlo."""
    fixture = build_hull_white_bermudan_swaption()
    name = "usd_hull_white_5nc1_bermudan_payer_swaption_monte_carlo_quantlib"
    product = "hull_white_bermudan_swaption_monte_carlo"
    deviation, sensitivity_deviation = _estimator_deviations()
    fixture["model"] = "monte_carlo_hull_white_1f"
    meta = fixture["metadata"]
    meta["name"] = name
    meta["description"] = "Hull-White one-factor Bermudan payer swaption priced by least-squares Monte Carlo."
    meta["regen_command"] = f"uv run python -m goldens.generators.quantlib.generate --product {product}"
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    meta["source_detail"] += (
        f" Independent NumPy replications ({REPLICATIONS} seeds, {PATHS} antithetic groups each) "
        f"estimate a {deviation!r} NPV and {sensitivity_deviation!r} 1bp DV01 standard deviation "
        "after upward rounding to two significant figures. Each shift refits a cubic stopping policy."
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["id"] = name.upper().replace("_", "-")
    config = spec["instrument_pricing_overrides"]["model_config"]
    del config["tree_steps"]
    config["mc_paths"] = PATHS
    spec["metric_pricing_overrides"] = {"bump_config": {"rate_bump_bp": 10.0}}
    expected = fixture["expected"]
    del expected["hw_sigma_vega"]
    reason = (
        f"Three standard deviations of {REPLICATIONS} independently simulated cubic-policy estimates "
        f"with {PATHS} antithetic groups each, plus the QuantLib finite-difference reference's "
        "1e-6 relative error, capped at the original dollar qualification limit."
    )
    fixture["tolerances"] = {
        "dv01": {
            "abs": min(MAX_DV01_ERROR, 3 * sensitivity_deviation + REFERENCE_ERROR * abs(expected["dv01"])),
            "tolerance_reason": (
                f"{reason} Each replication refits the stopping rule on both 1bp shifts using common "
                "Gaussian paths and exact joint Hull-White factor and bank-account transitions."
            ),
        },
        "npv": {
            "abs": min(MAX_NPV_ERROR, 3 * deviation + REFERENCE_ERROR * abs(expected["npv"])),
            "tolerance_reason": reason,
        },
    }
    return fixture


SHORT_RATE_MONTE_CARLO_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "hull_white_bermudan_swaption_monte_carlo": (
        "bermudan_swaption/usd_hull_white_5nc1_bermudan_payer_swaption_monte_carlo_quantlib.json",
        build_hull_white_bermudan_swaption_monte_carlo,
    ),
}
