"""Reference worksheet for the eight equity regression goldens (one index future, seven options).

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.regression_equity``.
The script imports no engine code. It reads the INPUTS of every fixture
matching ``equity*/*.json`` under
``finstack-quant/valuations/tests/golden/data/pricing/regression_goldens`` and
reads each fixture's ``expected`` and ``tolerances`` only to print the final
comparison table; it writes no file.

Reproduces the ``expected`` block of (38 fields):

- ``equity_future/spx_es_3m.json``: npv, delta, dv01, futures_price, basis.
- ``equity_option/bs_atm_call_1y.json``, ``bs_with_dividend_yield.json``: npv,
  delta, gamma, vega, theta, rho.
- ``equity_option/bs_itm_put.json``, ``bs_otm_call_25d.json``: npv, delta,
  gamma, vega.
- ``equity_option/bs_short_dated_1m.json``: npv, gamma, theta.
- ``equity_option/aapl_equity_vol_self_test.json`` (SABR surface) and
  ``aapl_equity_svi_self_test.json`` (SVI surface): npv, delta, gamma, vega,
  theta.

Method

- Options are Black-Scholes-Merton with a continuous dividend yield. Time is
  ACT/365 from the valuation date to the expiry, the rate is the continuous
  zero rate implied by the discount factor at expiry, vega is per vol point,
  theta per calendar day (ACT/365) and rho per basis point. The standard
  normal distribution function is ``erfc`` from the Python standard library.
- The six cases without calibration steps read the declared discount curve
  (first entry of ``prior_market``, log-linear in the discount factor) and the
  declared vol surface (second entry, linear in strike and then in expiry).
  The future is cost of carry, ``F = S * exp(-q * t) / DF``, with DV01 the
  closed-form central difference ``qty * F * sinh(t * 1bp)``.
- The two AAPL cases use only the one-year expiry slice being priced. The
  discount factor comes from a three-quote hand bootstrap whose dates are
  written out as day counts in ``calibrated_market``; the forward is
  ``S * exp(-q) / DF`` with the time to expiry set to exactly 1.0.
- SABR case: lognormal Hagan implied vols from ``QuantLib.sabrVolatility``,
  beta from the fixture's step, fitted to the three one-year quotes by
  Gauss-Newton on vega-weighted relative residuals with rho held inside
  ``[-0.99, 0.99]``. The fit ends on the lower rho bound; the script raises
  unless alpha and nu are stationary and the bound's multiplier has the right
  sign.

The SVI case mirrors production's solver budget. The five pinned AAPL SVI
fields are matched only by ``fit_capped_svi``, a Levenberg-Marquardt fit of
the raw SVI total variance that is stopped at the 300-iteration cap (the cap
the fixture's ``plan.settings.solver.max_iterations`` declares, hard-coded
here) and that uses the same central finite-difference step,
``cbrt(machine epsilon) * max(1, |p|)``, the same column-scale floor,
``1e-6`` of the largest Jacobian column norm, and the same starting damping
1e-3 with a factor of 10 bounded by ``[1e-15, 1e15]`` as the engine's solver
(``finstack-quant/core/src/math/solver_multi.rs``), on the engine's SVI
parameter transform ``(a, log b, atanh rho, m, log sigma)``
(``finstack-quant/models/src/volatility/svi.rs``). The starting point (the
at-the-money variance, b = 0.1, rho = 0, m = 0, sigma = 0.1) is a constant of
this worksheet. That loop reaches the cap
with 151 accepted steps and has not converged: the script's own converged fit
of the same five quotes (``fit_converged_svi``, an exact fit by Gauss-Newton
with the three linear parameters solved by least squares) gives an NPV of
about 2068.39476 against the pinned 2068.353955, 4.1e-2 apart on a tolerance
of 1e-6. The pin therefore records the capped solver state, and this worksheet
reproduces it by imitating that budget, not by an independent route. The
converged value is still printed, labelled as such.

Other hard-coded values: the AAPL hand bootstrap's day counts (31, 92, 365,
369 and 96 days and the ``4/35`` spot weight), the SABR starting point and
rho bound, and the iteration caps of the two Gauss-Newton loops (40 and 100).
The rho bound 0.99 was not traced to a declared input.

Comparison. A field passes when ``|computed - expected| <= tolerance.abs`` or
``|computed - expected| / max(|expected|, 1e-12) <= tolerance.rel``, the rule of
``finstack-quant/valuations/tests/golden/tolerance.rs``.

Numbers produced with QuantLib 1.43 and NumPy 2.5.1 on Python 3.14. QuantLib
supplies ``sabrVolatility`` only.
"""

from collections.abc import Iterator
import datetime as dt
import json
import math
from pathlib import Path

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

ROOT = Path(__file__).resolve().parents[3]
GOLDENS = ROOT / "finstack-quant/valuations/tests/golden/data/pricing/regression_goldens"
LM_MAX_ITERATIONS = 300
LM_TOLERANCE = 1e-12
LM_INITIAL_DAMPING = 0.001
LM_DAMPING_FACTOR = 10
LM_DAMPING_MIN = 1e-15
LM_DAMPING_MAX = 1e15
LM_COLUMN_FLOOR = 1e-6
SABR_RHO_BOUND = 0.99
SABR_MAX_ITERATIONS = 40
SVI_MAX_ITERATIONS = 100
SVI_BACKTRACKS = 15
REL_DENOM_MIN = 1e-12
EXPECTED_CASES = 8
EXPECTED_FIELDS = 38


def cases() -> Iterator[tuple[dict, dict, dict]]:
    """Yield each equity fixture with its instrument spec and market envelope, in path order."""
    for path in sorted(GOLDENS.glob("equity*/*.json")):
        fixture = json.loads(path.read_text())
        yield fixture, fixture["instrument"]["instrument"]["spec"], fixture["market"]["envelope"]


def normal_cdf(x: float) -> float:
    """Standard normal distribution function."""
    return 0.5 * math.erfc(-x / math.sqrt(2))


def black_scholes(spec: dict, discount: float, time: float, vol: float, spot: float, dividend_yield: float) -> dict:
    """Black-Scholes-Merton value and Greeks of the option position.

    Args:
        spec: Option spec; supplies strike, option type and quantity.
        discount: Discount factor to expiry.
        time: Time to expiry in ACT/365 years.
        vol: Lognormal volatility as a decimal.
        spot: Spot price.
        dividend_yield: Continuous dividend yield as a decimal.

    Returns:
        npv, delta and gamma for the whole position, vega per vol point, theta
        per calendar day and rho per basis point.
    """
    strike = spec["strike"]
    sign = 1 if spec["option_type"] == "call" else -1
    quantity = spec["quantity"]
    rate = -math.log(discount) / time
    carry = math.exp(-dividend_yield * time)
    deviation = vol * math.sqrt(time)
    d1 = (math.log(spot * carry / (strike * discount)) + 0.5 * deviation * deviation) / deviation
    d2 = d1 - deviation
    density = math.exp(-(d1**2) / 2) / math.sqrt(2 * math.pi)
    delta = sign * quantity * carry * normal_cdf(sign * d1)
    fixed = sign * quantity * discount * strike * normal_cdf(sign * d2)
    return {
        "npv": delta * spot - fixed,
        "delta": delta,
        "gamma": quantity * carry * density / (spot * deviation),
        "vega": quantity * carry * spot * math.sqrt(time) * density * 0.01,
        "theta": (
            -quantity * carry * spot * density * vol / (2 * math.sqrt(time))
            + dividend_yield * delta * spot
            - rate * fixed
        )
        / 365,
        "rho": time * fixed * 0.0001,
    }


def spot_and_dividend_yield(spec: dict, envelope: dict) -> tuple[float, float]:
    """Spot price and continuous dividend yield the spec points at."""
    scalars = {item["id"]: item["scalar"] for item in envelope["market_data"] if item["kind"] == "price"}
    return float(scalars[spec["spot_id"]]["price"]["amount"]), scalars[spec["div_yield_id"]]["unitless"]


def declared_market_values(spec: dict, envelope: dict, valuation_date: str) -> dict:
    """Values of a future or option priced off the fixture's declared curve and surface.

    Args:
        spec: Instrument spec; a future carries ``terms``, an option does not.
        envelope: Market envelope whose ``prior_market`` holds the discount
            curve first and the vol surface second.
        valuation_date: ISO valuation date.

    Returns:
        The future's npv, delta, dv01, futures_price and basis, or the
        option's Black-Scholes values.
    """
    spot, dividend_yield = spot_and_dividend_yield(spec, envelope)
    expiry = spec["expiry"] if "expiry" in spec else spec["terms"]["settlement_date"]
    time = (dt.date.fromisoformat(expiry) - dt.date.fromisoformat(valuation_date)).days / 365
    curve = envelope["prior_market"][0]
    knot_times, knot_factors = np.asarray(curve["knot_points"]).T
    discount = math.exp(np.interp(time, knot_times, np.log(knot_factors)))
    if "terms" in spec:
        terms = spec["terms"]
        quantity = terms["contracts"] * terms["multiplier"]
        forward = spot * math.exp(-dividend_yield * time) / discount
        return {
            "npv": quantity * (forward - terms["entry_price"]),
            "delta": quantity * forward / spot,
            "dv01": quantity * forward * math.sinh(time * 0.0001),
            "futures_price": forward,
            "basis": forward - spot,
        }
    surface = envelope["prior_market"][1]
    expiries = surface["expiries"]
    strikes = surface["secondary_values"]
    matrix = np.array(surface["vols_row_major"]).reshape(len(expiries), -1)
    vol = np.interp(time, expiries, [np.interp(spec["strike"], strikes, row) for row in matrix])
    return black_scholes(spec, discount, time, vol, spot, dividend_yield)


def fit_sabr(forward: float, strikes: np.ndarray, vols: np.ndarray, beta: float) -> tuple:
    """Fit SABR alpha, nu and rho to one-year lognormal quotes.

    Gauss-Newton on vega-weighted relative residuals with a central-difference
    Jacobian; a step taking rho past the bound is clipped and the other two
    parameters re-solved.

    Args:
        forward: One-year forward price.
        strikes: Quote strikes.
        vols: Quoted lognormal vols as decimals.
        beta: SABR beta, held fixed.

    Returns:
        The parameters (alpha, nu, rho), the fitted vols at the quote strikes
        and the gradient of half the squared weighted residual.
    """
    d1 = np.log(forward / strikes) / vols + vols / 2
    weights = np.exp(-0.25 * d1 * d1) / vols

    def residuals(point: np.ndarray) -> np.ndarray:
        model = [ql.sabrVolatility(strike, forward, 1, point[0], beta, point[1], point[2]) for strike in strikes]
        return (np.array(model) - vols) * weights

    params = np.array([vols[1] * forward ** (1 - beta), 0.5, 0.0])
    for _ in range(SABR_MAX_ITERATIONS):
        steps = np.eye(3) * 0.000002
        current = residuals(params)
        jacobian = np.array([(residuals(params + step) - residuals(params - step)) / 0.000004 for step in steps]).T
        move = np.linalg.lstsq(jacobian, -current, rcond=None)[0]
        if abs(params[2] + move[2]) > SABR_RHO_BOUND:
            move[2] = np.clip(params[2] + move[2], -SABR_RHO_BOUND, SABR_RHO_BOUND) - params[2]
            move[:2] = np.linalg.lstsq(jacobian[:, :2], -current - move[2] * jacobian[:, 2], rcond=None)[0]
        if np.max(np.abs(move)) < 1e-11:
            break
        params += move
    return params, residuals(params) / weights + vols, jacobian.T @ current


def fit_converged_svi(forward: float, strikes: np.ndarray, vols: np.ndarray) -> tuple[np.ndarray, list]:
    """Converged raw-SVI fit of the one-year slice, for comparison with the capped fit.

    Gauss-Newton with step halving on the two nonlinear parameters (m, sigma);
    the linear parameters are solved by least squares at every trial point.

    Args:
        forward: One-year forward price.
        strikes: Quote strikes.
        vols: Quoted lognormal vols as decimals.

    Returns:
        The fitted vols at the quote strikes and the parameters
        ``[a, b, rho, m, sigma]``.
    """
    log_moneyness = np.log(strikes / forward)

    def fitted(point: np.ndarray) -> tuple[np.ndarray, list]:
        centred = log_moneyness - point[0]
        design = np.column_stack((centred**0, centred, np.hypot(centred, point[1])))
        level, slope, wing = np.linalg.lstsq(design, vols**2, rcond=None)[0]
        return np.sqrt(design @ np.array([level, slope, wing])), [level, wing, slope / wing, *point]

    def residuals(point: np.ndarray) -> np.ndarray:
        return fitted(point)[0] ** 2 - vols**2

    params = np.array([0.0, 0.2])
    for _ in range(SVI_MAX_ITERATIONS):
        jacobian = np.array([
            (residuals(params + step) - residuals(params - step)) / 0.000002 for step in np.eye(2) * 0.000001
        ]).T
        current = residuals(params)
        move = np.linalg.lstsq(jacobian, -current, rcond=None)[0]
        if np.max(abs(move)) < 1e-10:
            break
        for halving in range(SVI_BACKTRACKS):
            trial = params + move * 0.5**halving
            if np.linalg.norm(residuals(trial)) < np.linalg.norm(current):
                params = trial
                break
        else:
            break
    return fitted(params)


def fit_capped_svi(forward: float, strikes: np.ndarray, vols: np.ndarray) -> np.ndarray:
    """Raw-SVI fit by Levenberg-Marquardt stopped at the engine's 300-iteration cap.

    The finite-difference step, column-scale floor, damping schedule and
    parameter transform copy the engine's solver; see the module docstring. The result is the state at the cap, not a converged fit.

    Args:
        forward: One-year forward price.
        strikes: Quote strikes.
        vols: Quoted lognormal vols as decimals.

    Returns:
        The fitted vols at the quote strikes.
    """
    log_moneyness = np.log(strikes / forward)
    variance = vols**2
    params = np.array([variance[np.argmin(abs(log_moneyness))], math.log(0.1), 0.0, 0.0, math.log(0.1)])

    def model(level: float, log_slope: float, atanh_rho: float, shift: float, log_curvature: float) -> np.ndarray:
        centred = log_moneyness - shift
        return level + math.exp(log_slope) * (
            math.tanh(atanh_rho) * centred + np.hypot(centred, math.exp(log_curvature))
        )

    damping = LM_INITIAL_DAMPING
    accepted = 0
    last_iteration = 0
    for iteration in range(1, LM_MAX_ITERATIONS + 1):
        last_iteration = iteration
        residual = model(*params) - variance
        if np.linalg.norm(residual) < LM_TOLERANCE:
            break
        steps = np.diag(np.cbrt(np.finfo(float).eps) * np.maximum(1, np.abs(params)))
        jacobian = np.array([
            (model(*(params + step)) - model(*(params - step))) / (2 * step[index]) for index, step in enumerate(steps)
        ]).T
        column_scale = np.linalg.norm(jacobian, axis=0)
        regulariser = math.sqrt(damping) * np.maximum(column_scale, LM_COLUMN_FLOOR * max(column_scale))
        augmented = np.vstack((jacobian, np.diag(regulariser)))
        move = np.linalg.lstsq(augmented, -np.r_[residual, np.zeros(5)], rcond=None)[0]
        if np.linalg.norm(move) < LM_TOLERANCE:
            break
        if np.linalg.norm(model(*(params + move)) - variance) < np.linalg.norm(residual):
            params += move
            accepted += 1
            damping = max(damping / LM_DAMPING_FACTOR, LM_DAMPING_MIN)
        else:
            if damping >= LM_DAMPING_MAX:
                break
            damping *= LM_DAMPING_FACTOR
    print(f"  capped SVI fit: last iteration {last_iteration} of {LM_MAX_ITERATIONS}, accepted steps {accepted}")
    print(
        "  capped SVI fit: raw coefficients a, b, rho, m, sigma (total variance, t = 1) =",
        params[0],
        math.exp(params[1]),
        math.tanh(params[2]),
        params[3],
        math.exp(params[4]),
    )
    return np.sqrt(model(*params))


def calibrated_market_values(spec: dict, envelope: dict) -> dict:
    """Values of an AAPL option priced off its own one-year calibration.

    Args:
        spec: Option spec.
        envelope: Market envelope with rate quotes, vol quotes and the plan
            whose last step names the vol quote set and the surface kind.

    Returns:
        The option's Black-Scholes values at the fitted one-year vol.

    Raises:
        RuntimeError: If the SABR fit is not stationary at the rho bound.
    """
    # One-year SOFR OIS discount bootstrap by hand. 8 May 2026 (Friday) plus
    # two US business days gives 12 May. 12 June and 12 August close the
    # first two ACT/360 deposits. On the 1Y OIS both legs settle two business
    # days after 12 May 2027, so their discount factors cancel.
    rates = {quote["id"]: quote["rate"] for quote in envelope["market_data"] if quote["kind"] == "rate_quote"}
    spot_factor = (1 - 4 / 35) / (1 - 4 / 35 / (1 + rates["USD-SOFR-DEP-1M"] * 31 / 360))
    factor_96 = spot_factor / (1 + rates["USD-SOFR-DEP-3M"] * 92 / 360)
    factor_369 = spot_factor / (1 + rates["USD-OIS-SWAP-1Y"] * 365 / 360)
    factor_365 = factor_369 + (factor_96 - factor_369) * 4 / (369 - 96)
    spot, dividend_yield = spot_and_dividend_yield(spec, envelope)
    forward = spot * math.exp(-dividend_yield) / factor_365
    step = envelope["plan"]["steps"][-1]
    quote_ids = envelope["plan"]["quote_sets"][step["quote_set"]]
    quotes = [
        item["option_vol"]
        for item in envelope["market_data"]
        if item["kind"] == "vol_quote" and item["option_vol"]["id"] in quote_ids
    ]
    strikes, quoted_vols = np.array(
        sorted([(quote["strike"], quote["vol"]) for quote in quotes if quote["expiry"] == spec["expiry"]])
    ).T
    at_strike = strikes.tolist().index(spec["strike"])
    if step["kind"] == "vol_surface":
        # Stationarity in alpha and nu, and the KKT sign condition on rho at its bound.
        params, vols, gradient = fit_sabr(forward, strikes, quoted_vols, step["beta"])
        print("  SABR fit: alpha, nu, rho =", params)
        print("  SABR fit: gradient of the weighted least-squares objective (alpha, nu, rho) =", gradient)
        if not (max(abs(gradient[:2])) < 1e-8 and params[2] == -SABR_RHO_BOUND and gradient[2] >= 0):
            raise RuntimeError("SABR fit is not stationary at the lower rho bound")
        vol = vols[at_strike]
    else:
        vols = fit_capped_svi(forward, strikes, quoted_vols)
        vol = vols[at_strike]
        converged_vols, _ = fit_converged_svi(forward, strikes, quoted_vols)
        converged = black_scholes(spec, factor_365, 1.0, converged_vols[at_strike], spot, dividend_yield)
        print(
            "  converged SVI fit (NOT the pinned value; the pin is the capped fit): one-year ATM vol =",
            converged_vols[at_strike],
            "NPV [USD] =",
            converged["npv"],
        )
    print("  fitted one-year vol at the strike =", vol)
    print("  largest one-year quote error of the fit (vol, decimal) =", max(abs(vols - quoted_vols)))
    return black_scholes(spec, factor_365, 1.0, vol, spot, dividend_yield)


def compare(fixture: dict, computed: dict[str, float]) -> list[tuple]:
    """One row per expected field, judged by the golden runner's tolerance rule.

    Args:
        fixture: Parsed golden fixture; its ``expected`` and ``tolerances``
            are read here and nowhere else.
        computed: Reference values keyed by metric.

    Returns:
        Rows of fixture name, metric, expected, computed, absolute difference,
        pass flag and whether the pass rests on the relative tolerance alone.

    Raises:
        ValueError: If a tolerance entry has neither ``abs`` nor ``rel``.
    """
    name = fixture["metadata"]["name"]
    rows = []
    for metric, raw_expected in fixture["expected"].items():
        expected = float(raw_expected)
        value = float(computed[metric])
        tolerance = fixture["tolerances"][metric]
        if "abs" not in tolerance and "rel" not in tolerance:
            raise ValueError(f"{name}.{metric}: tolerance has neither abs nor rel")
        abs_diff = abs(value - expected)
        rel_diff = abs_diff / max(abs(expected), REL_DENOM_MIN)
        abs_pass = "abs" in tolerance and abs_diff <= float(tolerance["abs"])
        rel_pass = "rel" in tolerance and rel_diff <= float(tolerance["rel"])
        rows.append((name, metric, expected, value, abs_diff, abs_pass or rel_pass, rel_pass and not abs_pass))
    return rows


def report(rows: list[tuple], cases_compared: int) -> None:
    """Print the comparison table and exit non-zero unless every expected field passes.

    Args:
        rows: Rows from :func:`compare`.
        cases_compared: Number of fixtures compared.

    Raises:
        SystemExit: With status 1 if a field fails or the case or field count
            differs from the count this worksheet covers.
    """
    print()
    print("Comparison with fixture `expected` (pass: abs diff <= tolerance.abs or rel diff <= tolerance.rel)")
    print(f"{'fixture':<28} {'metric':<32} {'expected':>24} {'computed':>24} {'abs diff':>10} result")
    for name, metric, expected, value, abs_diff, passed, _ in rows:
        print(
            f"{name:<28} {metric:<32} {expected!r:>24} {value!r:>24} {abs_diff:>10.3e} {'PASS' if passed else 'FAIL'}"
        )
    rel_only = [f"{name}.{metric}" for name, metric, _, _, _, _, by_rel in rows if by_rel]
    print(f"passed on the relative tolerance only ({len(rel_only)}): {', '.join(rel_only) or 'none'}")
    passed_count = sum(1 for row in rows if row[5])
    print(f"{cases_compared} cases, {len(rows)} fields, {passed_count} PASS, {len(rows) - passed_count} FAIL")
    if passed_count != len(rows) or cases_compared != EXPECTED_CASES or len(rows) != EXPECTED_FIELDS:
        print(f"FAILED: expected {EXPECTED_CASES} cases and {EXPECTED_FIELDS} fields, all passing")
        raise SystemExit(1)


def main() -> None:
    """Print the reference values of every equity fixture, then the comparison table."""
    rows = []
    count = 0
    for fixture, spec, envelope in cases():
        print(f"{fixture['metadata']['name']} reference values")
        if envelope["plan"]["steps"]:
            values = calibrated_market_values(spec, envelope)
        else:
            values = declared_market_values(spec, envelope, fixture["metadata"]["valuation_date"])
        values = {metric: float(value) for metric, value in values.items()}
        for metric, value in values.items():
            print(f"  {metric} = {value!r}")
        rows.extend(compare(fixture, values))
        count += 1
    print("  (units: npv USD; delta and gamma position totals; vega per vol point; theta per day; rho, dv01 per bp)")
    report(rows, count)


if __name__ == "__main__":
    main()
