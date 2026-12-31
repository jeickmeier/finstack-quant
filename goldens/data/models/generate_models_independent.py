"""Regenerate ``models_independent.json`` from closed forms, QuantLib and NumPy.

Run from the repository root::

    uv run --no-sync python -m goldens.data.models.generate_models_independent

Each section repeats, in the same order, the calls of the case with its name in
``finstack-quant-wasm/tests/facade/models_cases.mjs``. The section's ``source`` states
the method. The script imports nothing from the engine.
"""

from __future__ import annotations

from collections.abc import Callable
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

import numpy as np
import QuantLib as ql

from goldens.generators.academic.sabr_smile_reference import sabr_float

OUT = Path(__file__).resolve().parent / "models_independent.json"
NORMAL = NormalDist()
CALL, PUT = ql.Option.Call, ql.Option.Put
Row = tuple[str, float, Any]

TENORS = np.array([1.0, 2.0, 5.0, 10.0])
YIELDS = np.array([
    [0.03, 0.032, 0.036, 0.04],
    [0.031, 0.033, 0.036, 0.041],
    [0.029, 0.031, 0.035, 0.039],
    [0.032, 0.034, 0.038, 0.041],
    [0.033, 0.034, 0.037, 0.042],
    [0.031, 0.032, 0.036, 0.04],
    [0.03, 0.033, 0.037, 0.041],
    [0.034, 0.035, 0.039, 0.043],
])
# The same yield changes as stated decimals, for the panel-of-changes calls.
CHANGES = np.array([
    [0.001, 0.001, 0, 0.001],
    [-0.002, -0.002, -0.001, -0.002],
    [0.003, 0.003, 0.003, 0.002],
    [0.001, 0, -0.001, 0.001],
    [-0.002, -0.002, -0.001, -0.002],
    [-0.001, 0.001, 0.001, 0.001],
    [0.004, 0.002, 0.002, 0.002],
])


def black(kind: int, strike: float, forward: float, deviation: float, discount: float = 1.0) -> float:
    """Black premium for a total standard deviation."""
    return ql.blackFormula(kind, strike, forward, deviation, discount)


def forward_greeks() -> Row:
    """Black and Bachelier derivatives in the forward and the volatility."""

    def black_row(kind: int, forward: float, strike: float, vol: float, expiry: float) -> dict[str, float]:
        calculator = ql.BlackCalculator(ql.PlainVanillaPayoff(kind, strike), forward, vol * math.sqrt(expiry))
        return {
            "delta": calculator.deltaForward(),
            "gamma": calculator.gammaForward(),
            "vega": calculator.vega(expiry),
        }

    def normal_row(sign: int, forward: float, strike: float, vol: float, expiry: float) -> dict[str, float]:
        deviation = vol * math.sqrt(expiry)
        d = (forward - strike) / deviation
        return {
            "delta": sign * NORMAL.cdf(sign * d),
            "gamma": NORMAL.pdf(d) / deviation,
            "vega": math.sqrt(expiry) * NORMAL.pdf(d),
        }

    return (
        "QuantLib BlackCalculator and Bachelier closed forms, undiscounted forward derivatives. Binary64 CDF allowance.",
        1e-12,
        [
            black_row(CALL, 0.03, 0.035, 0.25, 2.0),
            black_row(PUT, 0.03, 0.035, 0.25, 2.0),
            normal_row(1, 0.03, 0.035, 0.0075, 2.0),
            normal_row(-1, -0.002, 0.001, 0.0075, 2.0),
            black_row(CALL, -0.002 + 0.03, 0.001 + 0.03, 0.3, 2.0)["vega"],
        ],
    )


def flat_process(spot: float, rate: float, dividend: float, vol: float) -> ql.BlackScholesMertonProcess:
    """Flat Black-Scholes process on an ACT/365F clock."""
    today = ql.Settings.instance().evaluationDate
    day_count = ql.Actual365Fixed()

    def curve(level: float) -> ql.YieldTermStructureHandle:
        return ql.YieldTermStructureHandle(ql.FlatForward(today, level, day_count))

    volatility = ql.BlackVolTermStructureHandle(ql.BlackConstantVol(today, ql.NullCalendar(), vol, day_count))
    return ql.BlackScholesMertonProcess(ql.QuoteHandle(ql.SimpleQuote(spot)), curve(dividend), curve(rate), volatility)


def barrier() -> Row:
    """One-year call struck at 100 with a barrier above or below spot."""
    engine = ql.AnalyticBarrierEngine(flat_process(100.0, 0.05, 0.01, 0.2))
    expiry = ql.EuropeanExercise(ql.Settings.instance().evaluationDate + 365)
    prices = []
    for kind, level in (
        (ql.Barrier.UpIn, 120.0),
        (ql.Barrier.UpOut, 120.0),
        (ql.Barrier.DownIn, 85.0),
        (ql.Barrier.DownOut, 85.0),
    ):
        option = ql.BarrierOption(kind, level, 0.0, ql.PlainVanillaPayoff(CALL, 100.0), expiry)
        option.setPricingEngine(engine)
        prices.append(option.NPV())
    return (
        "QuantLib continuous monitoring, analytic single barrier with zero rebate, 365 days. CDF rounding.",
        1e-12,
        prices,
    )


def asian() -> Row:
    """Average-price options on spot 100 with 5% carry, 20% volatility and one-year payment."""
    strike, vol, discount = 100.0, 0.2, math.exp(-0.05)

    def average(kind: int, times: np.ndarray, *, geometric: bool) -> float:
        forwards = 100.0 * np.exp(0.05 * times)
        covariance = vol**2 * np.minimum.outer(times, times)
        n = len(times)
        if geometric:
            variance = covariance.sum() / n**2
            mean = math.exp(np.mean(np.log(forwards) - 0.5 * np.diag(covariance)) + 0.5 * variance)
        else:
            mean = forwards.mean()
            second = (np.outer(forwards, forwards) * np.exp(covariance)).sum() / n**2
            variance = math.log(second / mean**2)
        return black(kind, strike, float(mean), math.sqrt(variance), discount)

    monthly = np.arange(1, 13) / 12
    return (
        "Monthly exact geometric and two-moment lognormal arithmetic averages. NumPy covariance matrix and QuantLib pricing. CDF and reduction allowance.",
        1e-11,
        [
            average(CALL, monthly, geometric=False),
            average(PUT, monthly, geometric=True),
            average(CALL, np.array([1.0]), geometric=False),
        ],
    )


def quanto() -> Row:
    """Foreign asset at 100 struck at 105, settled at a fixed FX rate."""
    domestic, foreign, dividend, expiry = 0.04, 0.01, 0.02, 1.5
    vol, fx_vol, correlation = 0.25, 0.1, -0.3
    forward = 100.0 * math.exp((foreign - dividend - correlation * vol * fx_vol) * expiry)
    return (
        "QuantLib Black, foreign carry corrected for FX covariance then domestic discounting, 18 months. Binary64 CDF allowance.",
        1e-12,
        [black(kind, 105.0, forward, vol * math.sqrt(expiry), math.exp(-domestic * expiry)) for kind in (CALL, PUT)],
    )


def heston() -> Row:
    """One-year Heston call at 100 and put at 110."""
    process = flat_process(100.0, 0.05, 0.0, 0.2)
    model = ql.HestonModel(
        ql.HestonProcess(
            process.riskFreeRate(), process.dividendYield(), process.stateVariable(), 0.04, 2.0, 0.04, 0.3, -0.7
        )
    )
    engine = ql.AnalyticHestonEngine(model, 192)
    expiry = ql.EuropeanExercise(ql.Settings.instance().evaluationDate + 365)
    prices = []
    for kind, strike in ((CALL, 100.0), (PUT, 110.0)):
        option = ql.VanillaOption(ql.PlainVanillaPayoff(kind, strike), expiry)
        option.setPricingEngine(engine)
        prices.append(option.NPV())
    return (
        "QuantLib AnalyticHestonEngine with 192 Gauss-Laguerre nodes. Integration error below 1e-8 currency units.",
        1e-08,
        prices,
    )


def cos() -> Row:
    """Variance-gamma and Merton jump prices as mixtures of Black prices, one year at 5%."""
    spot, rate, vol = 100.0, 0.05, 0.2
    discount = math.exp(-rate)

    def variance_gamma(kind: int, strike: float) -> float:
        # Given the clock g, the log return is normal with mean theta g and variance sigma^2 g.
        theta, nu = -0.14, 0.2
        shape = 1 / nu
        compensator = math.log(1 - theta * nu - 0.5 * vol**2 * nu) / nu
        nodes, weights = np.polynomial.legendre.leggauss(400)
        top = 12.0
        total = []
        for node, weight in zip(0.5 * top * (nodes + 1), 0.5 * top * weights, strict=True):
            density = math.exp((shape - 1) * math.log(node) - node / nu - shape * math.log(nu) - math.lgamma(shape))
            forward = spot * math.exp(rate + compensator + (theta + 0.5 * vol**2) * node)
            total.append(weight * density * black(kind, strike, forward, vol * math.sqrt(node), discount))
        return math.fsum(total)

    def merton_jump(kind: int, strike: float) -> float:
        mean, deviation, intensity = -0.1, 0.15, 0.5
        jump = math.exp(mean + 0.5 * deviation**2)
        return math.fsum(
            math.exp(-intensity)
            * intensity**count
            / math.factorial(count)
            * black(
                kind,
                strike,
                spot * math.exp(rate - intensity * (jump - 1)) * jump**count,
                math.sqrt(vol**2 + count * deviation**2),
                discount,
            )
            for count in range(30)
        )

    return (
        "Independent QuantLib Black mixtures. 400-point Legendre integration of the variance-gamma clock and 30 Poisson jump counts. COS absolute convergence budget.",
        1e-08,
        [variance_gamma(CALL, 100.0), variance_gamma(PUT, 95.0), merton_jump(CALL, 100.0), merton_jump(PUT, 95.0)],
    )


KAPPA, SIGMA = 0.05, 0.01


def loading(time: float, speed: float = KAPPA) -> float:
    """Hull-White loading ``(1 - exp(-speed time)) / speed``."""
    return -math.expm1(-speed * time) / speed


def bond_vol(expiry: float, maturity: float) -> float:
    """Total volatility at ``expiry`` of the zero-coupon bond paying at ``maturity``."""
    return SIGMA * loading(maturity - expiry) * math.sqrt(loading(expiry, 2 * KAPPA))


def hull_white_params() -> Row:
    """Volatility 1% to year 2.5 and 1.2% after it, mean reversion 5%."""
    variance = SIGMA**2 * loading(2.0, 2 * KAPPA)
    return (
        "Constant 1% Gaussian OU segment through year two, analytic variance, covariance and zero bond volatility. Binary64 allowance.",
        1e-12,
        [0.012, variance, math.exp(-KAPPA) * SIGMA**2 * loading(1.0, 2 * KAPPA), bond_vol(1.0, 5.0), variance],
    )


def hull_white_functions() -> Row:
    """Convexity adjustment, bond option, normal volatility and two caps under constant volatility."""
    tau = 0.25
    # Full Kirikos-Novak futures bias at price 94.00 (6% simple quote).
    z = 0.5 * SIGMA**2 * (loading(2.0) * loading(tau) + loading(1.0) ** 2)

    def option(kind: int, projection: float) -> float:
        # A forward-rate caplet is an option on 1 + accrual x forward, whose log volatility
        # is that of the bond over the period.
        total = 0.0
        for fixing in (0.25, 0.5, 0.75):
            growth = math.exp(projection * tau)
            total += black(
                kind, 1 + 0.03 * tau, growth, bond_vol(fixing, fixing + tau), math.exp(-0.03 * (fixing + tau))
            )
        return total

    return (
        "Kirikos-Novak 6% futures bias and QuantLib Black ATM premium on 1.01 gross converted to Normal. Three 3M periods discounted at 3%, projected at 3 or 3.5%. Binary64 allowance.",
        1e-12,
        [
            -math.expm1(-z * loading(tau)) * (0.06 + 1 / tau),
            bond_vol(1.0, 5.0),
            black(CALL, 0.84, 0.8 / 0.95, 0.02, 0.95),
            black(CALL, 1.01, 1.01, bond_vol(1.0, 1.25), 1.0) * math.sqrt(2 * math.pi) / tau,
            option(CALL, 0.03),
            option(PUT, 0.035),
        ],
    )


def yield_panel() -> Row:
    """Size of the panel and its successive changes."""
    return (
        "Eight observations in decimal yield units. First differences in tenor order, binary64 rounding.",
        1e-16,
        [*YIELDS.shape, np.diff(YIELDS, axis=0).tolist()],
    )


def diebold_li() -> Row:
    """Nelson-Siegel factors by date, their VAR(1) and two forecasts."""
    scaled = 0.7308 * TENORS
    slope = -np.expm1(-scaled) / scaled
    design = np.column_stack([np.ones(4), slope, slope - np.exp(-scaled)])
    factors = np.linalg.lstsq(design, YIELDS.T, rcond=None)[0].T
    residuals = YIELDS - factors @ design.T
    centered = YIELDS - YIELDS.mean(axis=0)
    # Unweighted mean over tenors of the R-squared through time.
    fit = float(np.mean(1 - (residuals**2).sum(axis=0) / (centered**2).sum(axis=0)))
    lagged = np.column_stack([np.ones(len(factors) - 1), factors[:-1]])
    coefficients = np.linalg.lstsq(lagged, factors[1:], rcond=None)[0].T
    intercept, phi = coefficients[:, 0], coefficients[:, 1:]
    one = intercept + phi @ factors[-1]
    two = intercept + phi @ one
    return (
        "NumPy least squares, Nelson-Siegel loadings at lambda 0.7308 and unrestricted VAR with intercept. Allow solver rounding.",
        1e-10,
        [
            (design @ one).tolist(),
            design.tolist(),
            phi.tolist(),
            np.linalg.solve(np.eye(3) - phi, intercept).tolist(),
            fit,
            fit,
            (design @ two).tolist(),
        ],
    )


def yield_pca() -> Row:
    """Principal components of the yield changes, and one-deviation scenarios."""

    def components(changes: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        values, vectors = np.linalg.eigh(np.cov(changes, rowvar=False))
        values, vectors = values[::-1], vectors[:, ::-1]
        signs = np.sign(vectors[np.abs(vectors).argmax(axis=0), range(vectors.shape[1])])
        return values, vectors * signs

    values, vectors = components(np.diff(YIELDS, axis=0))
    stated, stated_vectors = components(CHANGES)
    shares = values / values.sum()
    moves = vectors * np.sqrt(np.maximum(values, 0))
    return (
        "NumPy symmetric eigendecomposition of the sample covariance. Largest magnitude loading positive. Allow solver rounding.",
        1e-12,
        [
            shares.tolist(),
            values.tolist(),
            int(np.searchsorted(np.cumsum(shares), 0.9) + 1),
            moves[:, 0].tolist(),
            (np.array([0.03, 0.032, 0.036, 0.04]) + moves[:, 0] - 0.5 * moves[:, 1]).tolist(),
            stated[:2].tolist(),
            (stated_vectors[:, 0] * math.sqrt(stated[0])).tolist(),
            (np.cumsum(stated) / stated.sum()).tolist(),
        ],
    )


def svi() -> Row:
    """Total variance, Durrleman density factor and volatility of one raw SVI slice."""
    a, b, rho, m, sigma, k = 0.04, 0.4, -0.4, 0.0, 0.2, 0.1
    root = math.hypot(k - m, sigma)
    w = a + b * (rho * (k - m) + root)
    first = b * (rho + (k - m) / root)
    second = b * sigma**2 / root**3
    density = (1 - k * first / (2 * w)) ** 2 - first**2 / 4 * (1 / w + 0.25) + second / 2
    return (
        "Exact raw SVI derivatives at log moneyness 0.1, Durrleman density and one-year vol. Binary64 allowance.",
        1e-12,
        [w, density, math.sqrt(w)],
    )


def convert_atm() -> Row:
    """At-the-money quotes that give the same premium at two years on a 3% forward."""
    root = math.sqrt(2.0)
    peak = NORMAL.pdf(0.0)

    def to_normal(vol: float, level: float) -> float:
        return black(CALL, level, level, vol * root) / (root * peak)

    premium = ql.bachelierBlackFormula(CALL, 0.03, 0.03, 0.006 * root)
    return (
        "QuantLib ATM normal and Black prices inverted by the unit-normal density and inverse CDF. Allow numerical inversion error.",
        1e-12,
        [to_normal(0.2, 0.03), 2 * NORMAL.inv_cdf(0.5 * (1 + premium / 0.03)) / root, to_normal(0.2, 0.05)],
    )


STRIKES = (0.02, 0.03, 0.04)
# Expiry, forward and (alpha, beta, nu, rho) of each knot of the cube.
KNOTS = ((1.0, 0.03, (0.02, 0.5, 0.4, -0.2)), (2.0, 0.035, (0.03, 0.5, 0.3, -0.1)))


def cube_row(knot: int, *, normal: bool) -> list[float]:
    """SABR volatilities of one knot at the three strikes."""
    expiry, forward, parameters = KNOTS[knot]
    return [sabr_float(parameters, forward, strike, expiry, normal=normal) for strike in STRIKES]


def cube_slices() -> Row:
    """Strike grids of the cube by tenor and by expiry."""
    first, second = cube_row(0, normal=False), cube_row(1, normal=False)
    normal = cube_row(0, normal=True)
    return (
        "sabr_smile_reference.sabr_vol evaluated with 80-digit Decimal at each knot in its requested native Black or Normal quote. Bilinear interpolation and boundary clamping of the materialized volatilities. Binary64 rounding.",
        1e-12,
        [
            [*first, *second],
            [*normal, *cube_row(1, normal=True)],
            first,
            normal,
            math.fsum([*first[:2], *second[:2]]) / 4,
            second[-1],
        ],
    )


def cube_expiry_slice() -> Row:
    """Queries of an expiry slice, inside and outside its grid."""
    row = cube_row(0, normal=False)
    grid = ((0.3, 0.25, 0.27), (0.28, 0.24, 0.26))
    halfway = [(low + middle) / 2 for low, middle, _ in grid]
    return (
        "sabr_smile_reference.sabr_vol evaluated with 80-digit Decimal for the unshifted Black knots. Direct volatility interpolation and boundary clamping of these knots and of the authored GRID quotes. Binary64 rounding.",
        1e-12,
        [
            {"vols_row_major": row},
            (row[0] + row[1]) / 2,
            row[-1],
            halfway[0] + (halfway[1] - halfway[0]) / 3,
            grid[0][0],
            (grid[1][1] + grid[1][2]) / 2,
        ],
    )


def fx_delta_surface() -> Row:
    """EUR/USD 25-delta smiles at six and twelve months on the union of their strikes."""
    smiles = []
    for expiry, atm, reversal, butterfly in ((0.5, 0.1, 0.01, 0.002), (1.0, 0.11, 0.012, 0.003)):
        forward = 1.10 * math.exp(0.01 * expiry)
        put, call = atm + butterfly - reversal / 2, atm + butterfly + reversal / 2
        quantile = NORMAL.inv_cdf(0.25)

        def strike(vol: float, d1: float, forward: float = forward, expiry: float = expiry) -> float:
            return forward * math.exp(0.5 * vol**2 * expiry - d1 * vol * math.sqrt(expiry))

        smiles.append(([strike(put, -quantile), strike(atm, 0.0), strike(call, quantile)], [put, atm, call]))
    union = sorted(smiles[0][0] + smiles[1][0])
    return (
        "Forward delta wings and delta-neutral ATM strikes with NormalDist inverse CDF and linear strike interpolation. Binary64 allowance.",
        1e-12,
        [value for strikes, vols in smiles for value in np.interp(union, strikes, vols).tolist()],
    )


def local_vol() -> Row:
    """Dupire local volatility of a skew that is flat in expiry by cash strike."""
    strikes = np.array([80.0, 90.0, 100.0, 110.0, 120.0])
    expiries = np.array([0.25, 0.5, 1.0, 2.0])
    forwards = np.array([100.5, 101.0, 102.0, 104.0])
    quotes = np.array([0.24, 0.22, 0.2, 0.19, 0.185])

    def extract(smile: np.ndarray) -> np.ndarray:
        grid = np.empty((len(expiries), len(strikes)))
        for i, (expiry, forward) in enumerate(zip(expiries, forwards, strict=True)):
            moneyness = np.log(strikes / forward)
            variance = smile**2 * expiry
            for j, k in enumerate(moneyness):
                # Three nearest strikes; np.interp extends the wings flat.
                first = min(max(j - 1, 0), len(strikes) - 3)
                window = slice(first, first + 3)
                curvature, slope, _ = np.polyfit(moneyness[window] - k, variance[window], 2)
                w = variance[j]
                density = 1 - k / w * slope + 0.25 * (-0.25 - 1 / w + (k / w) ** 2) * slope**2 + curvature
                matched = np.interp(strikes[j] * forwards / forward, strikes, smile) ** 2 * expiries
                grid[i, j] = math.sqrt(np.gradient(matched, expiries)[i] / density)
        return grid

    raw = extract(quotes)
    kernel = np.exp(-0.5 * (np.subtract.outer(strikes, strikes) / 10.0) ** 2)
    smoothed = extract(kernel @ quotes / kernel.sum(axis=1))
    return (
        "NumPy log-strike quadratic fit and time gradient at fixed moneyness. Flat wings and optional Gaussian smoothing, width 10. Allow differentiation noise.",
        1e-11,
        [
            {"local_vols": raw.ravel().tolist()},
            # Expiry 0.75 and strike 95 lie halfway between nodes.
            float(raw[1:3, 1:3].mean()),
            float(raw[-1, 0]),
            {"local_vols": smoothed.ravel().tolist()},
        ],
    )


def arbitrage() -> Row:
    """Counts of the arbitrage tests that two expiries and five strikes allow."""
    expiries, strikes = 2, 5
    counts = [expiries * (strikes - 2), (expiries - 1) * strikes, expiries * strikes, expiries * strikes]
    return (
        "Two slices of five strikes give six interior strike tests, five calendar pairs and ten Dupire nodes per check. Both quoted Black smiles have increasing total variance in expiry and convex call prices.",
        0,
        {"coverage": [{"breaches": 0, "evaluated": count, "required": count} for count in counts]},
    )


SECTIONS: dict[str, Callable[[], Row]] = {
    "closed_form.forward_greeks": forward_greeks,
    "closed_form.barrier_option_price": barrier,
    "closed_form.asian": asian,
    "closed_form.quanto": quanto,
    "fourier.heston": heston,
    "fourier.cos": cos,
    "hull_white.params": hull_white_params,
    "hull_white.functions": hull_white_functions,
    "dtsm.yield_panel": yield_panel,
    "dtsm.diebold_li": diebold_li,
    "dtsm.yield_pca": yield_pca,
    "volatility.svi": svi,
    "volatility.calibrate_svi": lambda: (
        "Authored raw SVI parameters underlying the five external quotes. Nonlinear solver convergence tolerance.",
        1e-09,
        {"a": 0.04, "b": 0.4, "rho": -0.4, "m": 0.0, "sigma": 0.2},
    ),
    "volatility.convert_atm": convert_atm,
    "volatility.cube_slices": cube_slices,
    "volatility.cube_expiry_slice": cube_expiry_slice,
    "volatility.fx_delta_surface": fx_delta_surface,
    "volatility.local_vol": local_vol,
    "heston_params.satisfies_feller": lambda: (
        "Feller test with 2*kappa*theta equal to 0.16 and 0.04, respectively, against vol-of-vol squares 0.09 and 0.25.",
        0,
        [2 * 2.0 * 0.04 >= 0.3**2, 2 * 0.5 * 0.04 >= 0.5**2],
    ),
    "models.bs_greeks_is_valid": lambda: (
        "Finite Black-Scholes derivatives for the specified positive forward, strike and volatility.",
        0,
        True,
    ),
    "volatility.sabr_smile": lambda: ("Input forward 100 and time to expiry 1.5 years.", 0, [100, 1.5]),
    "volatility.arbitrage": arbitrage,
}


def main() -> None:
    """Write the fixture."""
    ql.Settings.instance().evaluationDate = ql.Date(15, 1, 2025)
    rows = {}
    for name, section in SECTIONS.items():
        source, tolerance, expected = section()
        rows[name] = {"source": source, "abs_tol": tolerance, "expected": expected}
    OUT.write_text(json.dumps(rows, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
