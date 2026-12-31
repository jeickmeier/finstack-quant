"""Regenerate ``model_prices.json`` from closed forms, quadrature and NumPy simulation.

Run from the repository root::

    uv run --no-sync python -m goldens.data.models.generate_model_prices

The script imports nothing from the engine. Each simulated reference sets its own
band: ``BAND`` standard errors of the engine run plus its own, both from the
reference samples, so the engine's reported error plays no part in it.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import numpy as np
import QuantLib as ql

OUT = Path(__file__).resolve().parent / "model_prices.json"
CALL, PUT = ql.Option.Call, ql.Option.Put
SEED = 20261230
BAND = 4.0
Case = dict[str, Any]


def norm_cdf(x: float) -> float:
    """Standard normal distribution function."""
    return 0.5 * math.erfc(-x / math.sqrt(2.0))


def norm_pdf(x: float) -> float:
    """Standard normal density."""
    return math.exp(-0.5 * x * x) / math.sqrt(2.0 * math.pi)


def legendre(low: float, high: float, order: int, panels: int = 1) -> tuple[np.ndarray, np.ndarray]:
    """Gauss-Legendre nodes and weights on equal panels of an interval."""
    nodes, weights = np.polynomial.legendre.leggauss(order)
    edges = np.linspace(low, high, panels + 1)
    half = 0.5 * np.diff(edges)
    middle = edges[:-1] + half
    return (middle[:, None] + half[:, None] * nodes).ravel(), (half[:, None] * weights).ravel()


def simulated(samples: np.ndarray, paths: int) -> dict[str, float]:
    """Mean of the samples, and the band for an engine run of ``paths`` paths."""
    deviation = float(samples.std(ddof=1))
    return {
        "expected": float(samples.mean()),
        "tolerance": BAND * deviation * math.sqrt(1.0 / paths + 1.0 / len(samples)),
    }


def cap_floor_strip() -> Case:
    """Quarterly 20-year cap and floor under Hull-White with a stepped volatility."""
    kappa, strike, accrual, periods = 0.05, 0.04, 0.25, 80
    vol_times, vols = [0.0, 2.0, 5.0, 10.0], [0.012, 0.010, 0.0085, 0.0075]
    knots = [(0.0, 1.0)] + [(t, math.exp(-r * t)) for t, r in ((5.0, 0.035), (10.0, 0.038), (25.0, 0.04))]
    times, factors = zip(*knots, strict=True)

    def discount(t: float) -> float:
        return math.exp(np.interp(t, times, np.log(factors)))

    def rate_variance(t: float) -> float:
        # Integral of sigma(s)^2 exp(-2 kappa (t - s)) over each volatility step before t.
        total = 0.0
        for start, stop, vol in zip(vol_times, [*vol_times[1:], math.inf], vols, strict=True):
            if start < t:
                end = min(stop, t)
                total += vol**2 * (math.exp(-2 * kappa * (t - end)) - math.exp(-2 * kappa * (t - start))) / (2 * kappa)
        return total

    loading = -math.expm1(-kappa * accrual) / kappa

    def strip(kind: int) -> float:
        return math.fsum(
            ql.blackFormula(
                kind,
                1 + strike * accrual,
                discount(fixing) / discount(fixing + accrual),
                loading * math.sqrt(rate_variance(fixing)),
                discount(fixing + accrual),
            )
            for fixing in (accrual * (i + 1) for i in range(periods))
        )

    return {
        "model": "hull_white_cap_floor",
        "kappa": kappa,
        "vol_times": vol_times,
        "vols": vols,
        "discount_knots": knots,
        "strike": strike,
        "accrual": accrual,
        "periods": periods,
        "cap": strip(CALL),
        "floor": strip(PUT),
        "tolerance": 1e-12,
    }


def expected_prepayment() -> Case:
    """Mean monthly prepayment rate by loan age when the refinancing incentive is zero."""
    base_cpr, log_loading = 0.06, 0.08
    nodes, weights = np.polynomial.hermite_e.hermegauss(60)
    weights = weights / weights.sum()
    rates = []
    for month in range(1, 61):
        annual = np.minimum(base_cpr * min(month / 30, 1.0) * np.exp(log_loading * nodes), 1.0)
        rates.append(float(weights @ -np.expm1(np.log1p(-annual) / 12)))
    return {
        "model": "refinancing_burnout_expected_smm",
        "base_cpr": base_cpr,
        "refi_sensitivity": 2.0,
        "refi_slope": 20.0,
        "pool_coupon": 0.055,
        "burnout_rate": 0.15,
        "log_loading": log_loading,
        "expected": rates,
        "tolerance": 1e-11,
    }


def variance_gamma() -> list[Case]:
    """One-year at-the-money calls when the gamma clock is almost deterministic."""
    spot, strike, rate, dividend, vol, nu = 100.0, 100.0, 0.03, 0.01, 0.20, 1e-4
    clock, weights = legendre(1 - 12 * math.sqrt(nu), 1 + 12 * math.sqrt(nu), 200)
    shape = 1 / nu
    density = np.exp((shape - 1) * np.log(clock) - clock / nu - shape * math.log(nu) - math.lgamma(shape))
    cases = []
    for theta in (0.0, -0.10):
        compensator = math.log1p(-theta * nu - 0.5 * vol**2 * nu) / nu
        # Given the clock g, the log return is normal with mean theta g and variance vol^2 g.
        price = math.fsum(
            weight
            * ql.blackFormula(
                CALL,
                strike,
                spot * math.exp(rate - dividend + compensator + (theta + 0.5 * vol**2) * g),
                vol * math.sqrt(g),
                math.exp(-rate),
            )
            for g, weight in zip(clock, weights * density, strict=True)
        )
        cases.append({
            "model": "variance_gamma",
            "spot": spot,
            "strike": strike,
            "rate": rate,
            "dividend_yield": dividend,
            "expiry": 1.0,
            "vol": vol,
            "theta": theta,
            "nu": nu,
            "expected": price,
            "tolerance": 1e-8,
        })
    return cases


def autocallable(rng: np.random.Generator) -> Case:
    """Three-year quarterly autocallable with memory coupons and a knock-in put."""
    spot, rate, dividend, vol, notional = 100.0, 0.05, 0.02, 0.20, 100.0
    call_level, coupon_level, knock_in, coupon = 1.05, 0.80, 0.70, 0.02
    observations, dt, paths = 12, 0.25, 100_000
    values = []
    for _ in range(8):
        z = rng.standard_normal((500_000, observations))
        level = np.exp(np.cumsum((rate - dividend - 0.5 * vol**2) * dt + vol * math.sqrt(dt) * z, axis=1))
        value = np.zeros(len(level))
        unpaid = np.zeros(len(level))
        alive = np.ones(len(level), dtype=bool)
        for i in range(observations):
            discount = math.exp(-rate * dt * (i + 1))
            unpaid += coupon
            paid = alive & (level[:, i] >= coupon_level)
            value[paid] += unpaid[paid] * discount
            unpaid[paid] = 0.0
            called = alive & (level[:, i] >= call_level)
            value[called] += discount
            alive &= ~called
        # The knock-in is observed on the coupon dates only.
        final = level[:, -1]
        redemption = np.where(level.min(axis=1) <= knock_in, np.minimum(final, 1.0), 1.0)
        value[alive] += redemption[alive] * math.exp(-rate * dt * observations)
        values.append(notional * value)
    return {
        "model": "autocallable",
        "spot": spot,
        "rate": rate,
        "dividend_yield": dividend,
        "vol": vol,
        "observation_times": [dt * (i + 1) for i in range(observations)],
        "payment_df_ratios": [math.exp(rate * dt * (observations - 1 - i)) for i in range(observations)],
        "discount_factor": math.exp(-rate * dt * observations),
        "autocall_barrier": call_level,
        "coupon_barrier": coupon_level,
        "coupon": coupon,
        "final_barrier": knock_in,
        "notional": notional,
        "paths": paths,
        **simulated(np.concatenate(values), paths),
    }


def cir_call() -> Case:
    """Call on a square-root variance, from its noncentral chi-square density."""
    kappa, theta, vol, initial, strike, rate, paths = 2.0, 0.04, 0.3, 0.04, 0.04, 0.04, 100_000
    scale = vol**2 * -math.expm1(-kappa) / (4 * kappa)
    degrees = 4 * kappa * theta / vol**2
    centre = initial * math.exp(-kappa) / scale

    def density(value: np.ndarray) -> np.ndarray:
        x = value / scale
        total = np.zeros_like(x)
        for count in range(120):
            half = 0.5 * degrees + count
            log_weight = -0.5 * centre + count * math.log(0.5 * centre) - math.lgamma(count + 1)
            total += np.exp(log_weight + (half - 1) * np.log(0.5 * x) - 0.5 * x - math.lgamma(half))
        return total / (2 * scale)

    nodes, weights = legendre(strike, 1.5, 32, 200)
    mass = weights * density(nodes)
    discount = math.exp(-rate)
    mean = float(mass @ (nodes - strike))
    second = float(mass @ (nodes - strike) ** 2)
    deviation = math.sqrt(second - mean**2)
    return {
        "model": "cir_call",
        "kappa": kappa,
        "theta": theta,
        "vol": vol,
        "initial": initial,
        "strike": strike,
        "discount_factor": discount,
        "steps": 52,
        "paths": paths,
        "expected": discount * mean,
        "tolerance": BAND * discount * deviation / math.sqrt(paths),
    }


def credit_line_call(rng: np.random.Generator) -> Case:
    """Call on a credit line's utilization, whose target rises with the simulated spread."""
    kappa, theta, vol, sensitivity, initial = 0.8, 0.50, 0.15, 0.20, 0.40
    spread_kappa, spread_theta, spread_vol, spread_0 = 0.50, 0.02, 0.08, 0.02
    correlation, strike, rate, paths = 0.35, 0.50, 0.03, 50_000
    steps = 520
    dt = 1.0 / steps
    values = []
    for _ in range(8):
        drawn = np.full(100_000, initial)
        spread = np.full(100_000, spread_0)
        for _ in range(steps):
            z = rng.standard_normal((2, 100_000))
            shock = correlation * z[0] + math.sqrt(1 - correlation**2) * z[1]
            floored = np.maximum(spread, 0.0)
            target = np.clip(theta + sensitivity * (floored / spread_0 - 1), 0.0, 1.0)
            drawn = np.clip(drawn + kappa * (target - drawn) * dt + vol * math.sqrt(dt) * z[0], 0.0, 1.0)
            spread = spread + spread_kappa * (spread_theta - floored) * dt + spread_vol * np.sqrt(floored * dt) * shock
        values.append(math.exp(-rate) * np.maximum(drawn - strike, 0.0))
    return {
        "model": "credit_line_call",
        "utilization": {"kappa": kappa, "theta": theta, "vol": vol, "spread_sensitivity": sensitivity},
        "spread": {"kappa": spread_kappa, "theta": spread_theta, "vol": spread_vol},
        "initial_utilization": initial,
        "initial_spread": spread_0,
        "rate": rate,
        # Utilization, short rate, spread. The short rate does not enter the payoff.
        "correlation": [[1.0, 0.15, correlation], [0.15, 1.0, -0.10], [correlation, -0.10, 1.0]],
        "strike": strike,
        "discount_factor": math.exp(-rate),
        "steps": 260,
        "paths": paths,
        **simulated(np.concatenate(values), paths),
    }


def cheyette_call(rng: np.random.Generator) -> Case:
    """Undiscounted call on the short rate of a Cheyette model with rough volatility."""
    kappa, base_vol, hurst, eta, rho, forward, strike = 0.03, 0.005, 0.1, 1.5, -0.3, 0.03, 0.03
    steps, paths = 64, 50_000
    dt = 1.0 / steps
    power = hurst + 0.5
    grid = dt * np.arange(1, steps + 1)
    # Joint covariance of the Brownian increments (over the root of dt) and the Volterra
    # levels sqrt(2H) int_0^t (t - s)^(H - 1/2) dW, each a one-dimensional integral.
    cross = np.array([
        [
            math.sqrt(2 * hurst / dt) * ((t - i * dt) ** power - max(t - (i + 1) * dt, 0.0) ** power) / power
            if i * dt < t - 0.5 * dt
            else 0.0
            for t in grid
        ]
        for i in range(steps)
    ])
    level = np.empty((steps, steps))
    for i, s in enumerate(grid):
        # w = v^(H + 1/2) removes the singularity at the shorter horizon.
        nodes, weights = legendre(0.0, s**power, 64, 8)
        for j in range(i, steps):
            lag = grid[j] - s
            value = (
                s ** (2 * hurst)
                if j == i
                else 2 * hurst / power * float(weights @ (nodes ** (1 / power) + lag) ** (hurst - 0.5))
            )
            level[i, j] = level[j, i] = value
    joint = np.block([[np.eye(steps), cross], [cross.T, level]])
    factor = np.linalg.cholesky(joint + 1e-13 * np.eye(2 * steps))
    values = []
    for _ in range(20):
        normals = rng.standard_normal((50_000, 2 * steps)) @ factor.T
        drivers, volterra = normals[:, :steps], normals[:, steps:]
        independent = rng.standard_normal((50_000, steps))
        rate = np.zeros(50_000)
        accrued = np.zeros(50_000)
        history = np.zeros(50_000)
        for k in range(steps):
            # The variance has mean base_vol^2, and the volatility is taken at the left endpoint.
            vol = base_vol * np.exp(0.5 * eta * history - 0.25 * eta**2 * (k * dt) ** (2 * hurst))
            shock = rho * drivers[:, k] + math.sqrt(1 - rho**2) * independent[:, k]
            rate, accrued = (
                rate + (accrued - kappa * rate) * dt + vol * math.sqrt(dt) * shock,
                accrued + (vol**2 - 2 * kappa * accrued) * dt,
            )
            history = volterra[:, k]
        values.append(np.maximum(forward + rate - strike, 0.0))
    return {
        "model": "cheyette_rough_call",
        "kappa": kappa,
        "base_vol": base_vol,
        "hurst": hurst,
        "eta": eta,
        "rho": rho,
        "forward_rate": forward,
        "strike": strike,
        "steps": steps,
        "paths": paths,
        **simulated(np.concatenate(values), paths),
    }


def hull_white_callable(rng: np.random.Generator) -> Case:
    """Issuer option to redeem early on any of twelve quarters under Hull-White rates.

    The issuer pays 100 on the date it calls, or 100 one quarter after the last call
    date if it never calls. Rates and their integral are drawn jointly without step
    error, in antithetic pairs. A quadratic in the rate decides each call.
    """
    kappa, vol, rate, step, dates, groups = 0.05, 0.015, 0.03, 0.25, 12, 20_000
    decay = math.exp(-kappa * step)
    bond = (1 - decay) / kappa
    var_rate = vol**2 * (1 - decay**2) / (2 * kappa)
    var_integral = (vol / kappa) ** 2 * (step - 2 * bond + (1 - decay**2) / (2 * kappa))
    covariance = 0.5 * vol**2 * bond**2
    slope = covariance / math.sqrt(var_rate)
    residual = math.sqrt(var_integral - slope**2)

    def paths(count: int) -> tuple[np.ndarray, np.ndarray]:
        """Short rate and discount factor on each payment date, one antithetic half after the other."""
        half = rng.standard_normal((dates + 1, 2, count))
        shocks = np.concatenate([half, -half], axis=2)
        state, integral = np.zeros(2 * count), np.zeros(2 * count)
        rates, factors = [], []
        for i, (first, second) in enumerate(shocks, start=1):
            integral = integral + bond * state + slope * first + residual * second
            state = decay * state + math.sqrt(var_rate) * first
            t, b = i * step, (1 - math.exp(-kappa * i * step)) / kappa
            spread = (vol / kappa) ** 2 * (t - 2 * b + (1 - math.exp(-2 * kappa * t)) / (2 * kappa))
            rates.append(rate + 0.5 * vol**2 * b**2 + state)
            factors.append(np.exp(-rate * t - 0.5 * spread - integral))
        return np.array(rates), np.array(factors)

    def design(rates: np.ndarray) -> np.ndarray:
        scaled = (rates - rate) / vol
        return np.stack([np.ones_like(scaled), scaled, scaled**2], axis=1)

    rates, factors = paths(100_000)
    present = 100 * factors[-1]
    policy = []
    for r, factor in zip(rates[-2::-1], factors[-2::-1], strict=True):
        fit = np.linalg.lstsq(design(r), present / factor, rcond=None)[0]
        present = np.where(design(r) @ fit > 100, 100 * factor, present)
        policy.append(fit)
    rates, factors = paths(400_000)
    present = 100 * factors[-1]
    for r, factor, fit in zip(rates[-2::-1], factors[-2::-1], policy, strict=True):
        present = np.where(design(r) @ fit > 100, 100 * factor, present)
    pairs = present.reshape(2, -1).mean(axis=0)
    return {
        "model": "hull_white_callable",
        "kappa": kappa,
        "vol": vol,
        "rate": rate,
        "call_interval": step,
        "calls": dates,
        "amount": 100.0,
        "groups": groups,
        **simulated(pairs, groups),
    }


def migration(states: int) -> Case:
    """Five-year rating frequencies of a chain with upgrades, downgrades and default."""
    horizon, paths = 5.0, 20_000
    generator = np.zeros((states, states))
    for i in range(states - 1):
        if i > 0:
            generator[i, i - 1] = 0.04
        if i < states - 2:
            generator[i, i + 1] = 0.05 + 0.01 * i
        # Default intensity doubles with each step down the scale.
        generator[i, -1] += 0.0004 * 2.0 ** (i * 8 / (states - 1))
        generator[i, i] = -math.fsum(generator[i])
    # Scaling and squaring of the exponential series.
    step = generator * horizon / 2**10
    term = np.eye(states)
    matrix = np.eye(states)
    for order in range(1, 20):
        term = term @ step / order
        matrix = matrix + term
    for _ in range(10):
        matrix = matrix @ matrix
    # Five binomial standard deviations, and five observations where a cell is rare.
    band = 5 * np.sqrt(np.clip(matrix * (1 - matrix), 0.0, None) / paths) + 5 / paths
    return {
        "model": "migration",
        "generator": generator.ravel().tolist(),
        "states": states,
        "horizon": horizon,
        "paths": paths,
        "expected": matrix.tolist(),
        "band": band.tolist(),
    }


def heat_step(points: int) -> Case:
    """One implicit Euler step of the heat equation on the first Dirichlet sine mode."""
    dt = 1e-3
    spacing = math.pi / (points + 1)
    decay = 1 + dt * 4 / spacing**2 * math.sin(0.5 * spacing) ** 2
    return {
        "model": "implicit_heat_step",
        "points": points,
        "dt": dt,
        "expected": [math.sin(spacing * (i + 1)) / decay for i in range(points)],
        "tolerance": 1e-12,
    }


def lattice_bond() -> Case:
    """Five-year 5% annual bond, which a calibrated lattice must price off its curve."""
    zero_rates = [(0.0, 0.032), (0.5, 0.032), (1.0, 0.035), (2.0, 0.040), (5.0, 0.045), (10.0, 0.050)]
    coupon, maturity = 0.05, 5
    times = [t for t, _ in zero_rates]
    logs = [-r * t for t, r in zero_rates]
    factors = np.exp(np.interp(np.arange(1, maturity + 1), times, logs))
    return {
        "model": "lattice_bond",
        "zero_rates": zero_rates,
        "coupon": coupon,
        "maturity": maturity,
        "steps": 100,
        "expected": float(coupon * factors.sum() + factors[-1]),
        "tolerance": 1e-5,
    }


def variance_strip(count: int) -> Case:
    """Annual variance replicated from a skewed smile, with flat-volatility wings."""
    rate, expiry, low, high = 0.03, 1.0, 40.0, 220.0
    a, b, rho, m, sigma = 0.02, 0.15, -0.30, 0.02, 0.25
    forward = 100.0 * math.exp(rate * expiry)
    root = math.sqrt(expiry)
    strikes = np.linspace(low, high, count)

    def vol(strike: float) -> float:
        k = math.log(strike / forward) - m
        return math.sqrt((a + b * (rho * k + math.hypot(k, sigma))) / expiry)

    def premium(strike: float) -> float:
        # Undiscounted out-of-the-money Black premium.
        deviation = vol(strike) * root
        d1 = math.log(forward / strike) / deviation + 0.5 * deviation
        sign = 1.0 if strike >= forward else -1.0
        return sign * (forward * norm_cdf(sign * d1) - strike * norm_cdf(sign * (d1 - deviation)))

    # The quoted strikes, the forward, and 64 points on each side of it an eighth of a
    # standard deviation apart.
    width = vol(forward) * root / 8
    refined = [forward * math.exp(j * width) for j in range(-64, 65)]
    mesh = sorted({*strikes.tolist(), forward, *(k for k in refined if low < k < high)})
    heights = [premium(k) / k**2 for k in mesh]
    strip = math.fsum(0.5 * (y - x) * (p + q) for x, y, p, q in zip(mesh, mesh[1:], heights, heights[1:], strict=False))

    def wing(edge: float) -> float:
        # Mean of |S/edge - 1 - ln(S/edge)| beyond the edge, S lognormal at the edge volatility.
        deviation = vol(edge) * root
        side = 1.0 if edge > forward else -1.0
        d2 = math.log(forward / edge) / deviation - 0.5 * deviation
        return (
            forward / edge * norm_cdf(side * (d2 + deviation))
            - (1 + d2 * deviation) * norm_cdf(side * d2)
            - side * deviation * norm_pdf(d2)
        )

    return {
        "model": "variance_replication",
        "svi": {"a": a, "b": b, "rho": rho, "m": m, "sigma": sigma},
        "forward": forward,
        "expiry": expiry,
        "strikes": strikes.tolist(),
        "expected": 2 / expiry * (strip + wing(low) + wing(high)),
        "tolerance": 1e-10,
    }


def main() -> None:
    """Write the fixture."""
    rng = np.random.default_rng(SEED)
    cases = [
        cap_floor_strip(),
        expected_prepayment(),
        *variance_gamma(),
        autocallable(rng),
        cir_call(),
        credit_line_call(rng),
        cheyette_call(rng),
        migration(5),
        migration(10),
        heat_step(50),
        heat_step(200),
        lattice_bond(),
        variance_strip(64),
        variance_strip(256),
        hull_white_callable(rng),
    ]
    suite = {
        "meta": {
            "suite_id": "model_prices",
            "description": "Model prices and laws that the crate tests hold only loosely or for one period",
            "reference_source": {
                "name": "Closed forms, quadrature and NumPy simulation",
                "version": f"NumPy {np.__version__}, QuantLib {ql.__version__}",
            },
            "generated": {
                "at": "2026-12-30",
                "by": "generate_model_prices.py",
                "command": "uv run --no-sync python -m goldens.data.models.generate_model_prices",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": cases,
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
