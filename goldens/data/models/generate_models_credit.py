"""Regenerate ``models_credit_independent.json`` from closed forms, QuantLib and NumPy.

Run from the repository root::

    uv run --no-sync python -m goldens.data.models.generate_models_credit

Each section repeats, in the same order, the calls of the case with its name in
``finstack-quant-wasm/tests/facade/models_cases.mjs``. The section's ``source`` states
the method. A section whose ``expected`` is keyed by position leaves out the results
that restate a registry of this repository; ``models_pins.json`` holds those. The
script imports nothing from the engine.
"""

from __future__ import annotations

from collections.abc import Callable
from fractions import Fraction
from itertools import accumulate, pairwise
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

import numpy as np
import QuantLib as ql

OUT = Path(__file__).resolve().parent / "models_credit_independent.json"
NORMAL = NormalDist()
TIGHT = 1e-12
Row = tuple[str, float, Any]

# Firm of the Merton cases: assets, volatility, debt and rate.
ASSETS, VOL, DEBT, RATE = 100.0, 0.25, 80.0, 0.05


def bisect(function: Callable[[float], float], low: float, high: float) -> float:
    """Root of an increasing function, to the last bit."""
    while low < (middle := 0.5 * (low + high)) < high:
        if function(middle) < 0:
            low = middle
        else:
            high = middle
    return middle


def distance(horizon: float, drift: float = RATE, vol: float = VOL, assets: float = ASSETS) -> float:
    """Distance to default in standard deviations under lognormal assets."""
    return (math.log(assets / DEBT) + (drift - 0.5 * vol**2) * horizon) / (vol * math.sqrt(horizon))


def default_probability(horizon: float, vol: float = VOL) -> float:
    """Terminal default probability."""
    return NORMAL.cdf(-distance(horizon, vol=vol))


def equity(assets: float, vol: float, horizon: float) -> tuple[float, float]:
    """Equity as a call on assets, and its volatility."""
    calculator = ql.BlackCalculator(
        ql.PlainVanillaPayoff(ql.Option.Call, DEBT),
        assets * math.exp(RATE * horizon),
        vol * math.sqrt(horizon),
        math.exp(-RATE * horizon),
    )
    return calculator.value(), calculator.elasticity(assets) * vol


def cds_spread(vol: float, maturity: float = 5.0, recovery: float = 0.4) -> float:
    """Par spread on quarterly ACT/360 premiums with defaults at mid-period."""
    ends = [quarter / 4 for quarter in range(int(4 * maturity) + 1)]
    survival = [1.0, *(1 - default_probability(end, vol) for end in ends[1:])]
    protection = annuity = 0.0
    for start, end, before, after in zip(ends, ends[1:], survival, survival[1:], strict=False):
        accrual = (end - start) * 365 / 360
        mid_discount = math.exp(-RATE * 0.5 * (start + end))
        protection += (1 - recovery) * mid_discount * (before - after)
        annuity += accrual * (math.exp(-RATE * end) * after + 0.5 * mid_discount * (before - after))
    return protection / annuity


LOGNORMAL = "Merton terminal default under lognormal assets with zero payout and 25% volatility, Python NormalDist."


def merton_spreads() -> Row:
    """Zero-recovery-at-maturity, endogenous debt and CDS spreads at five years."""
    debt_value = ASSETS - equity(ASSETS, VOL, 5.0)[0]
    return (
        "Five-year 40% recovery zero, QuantLib equity complement for risky debt, quarterly ACT/360 CDS with midpoint protection and half accrual on default.",
        TIGHT,
        [
            -math.log(1 - 0.6 * default_probability(5.0)) / 5,
            -math.log(debt_value / (DEBT * math.exp(-RATE * 5))) / 5,
            cds_spread(VOL),
        ],
    )


def merton_from_equity() -> Row:
    """Assets and asset volatility behind equity of 30 with volatility 60%."""

    def assets_for(vol: float) -> float:
        return bisect(lambda assets: equity(assets, vol, 1.0)[0] - 30.0, 30.0, 300.0)

    vol = bisect(lambda vol: equity(assets_for(vol), vol, 1.0)[1] - 0.6, 0.01, 0.6)
    return (
        "QuantLib BlackCalculator fixed point for equity 30 with volatility 60%. Tolerance covers nonlinear solver termination.",
        1e-07,
        [assets_for(vol), vol],
    )


def merton_from_target_pd() -> Row:
    """Debt barrier with a one-year default probability of 5%."""
    log_mean = math.log(ASSETS) + (RATE - 0.03 - 0.5 * VOL**2)
    return (
        "NormalDist 5th percentile of lognormal assets, 3% payout. Quantile rounding allowance.",
        1e-10,
        math.exp(log_mean + VOL * NORMAL.inv_cdf(0.05)),
    )


def credit_grades() -> Row:
    """Equity 40 at 40% volatility over debt 60 with mean recovery 50%."""
    dispersion, barrier = 0.3, 0.5 * 60.0
    assets = 40.0 + barrier
    root = math.sqrt((0.4 * 40.0 / assets) ** 2 * 5.0 + dispersion**2)
    leverage = assets * math.exp(dispersion**2) / barrier
    survival = NORMAL.cdf(-0.5 * root + math.log(leverage) / root) - leverage * NORMAL.cdf(
        -0.5 * root - math.log(leverage) / root
    )
    return (
        "Finger et al. 2002 CreditGrades survival, 5 years, assets 70 and mean barrier 30 with log dispersion 0.30.",
        TIGHT,
        1 - survival,
    )


def first_passage() -> Row:
    """One-year probability of touching a barrier of 80 that grows at 2%."""
    cushion = math.log(ASSETS / DEBT)
    drift = RATE - 0.01 - 0.02 - 0.5 * VOL**2
    probability = NORMAL.cdf((-cushion - drift) / VOL) + math.exp(-2 * drift * cushion / VOL**2) * NORMAL.cdf(
        (-cushion + drift) / VOL
    )
    return (
        "Reflection principle for first passage of log assets against a 2% growing barrier and 1% payout.",
        TIGHT,
        probability,
    )


def jump_diffusion() -> Row:
    """One-year terminal default with compensated lognormal jumps."""
    intensity, mean, deviation = 0.5, -0.05, 0.1
    drift = RATE - intensity * math.expm1(mean + 0.5 * deviation**2) - 0.5 * VOL**2
    return (
        "Poisson mixture through 39 arrivals, intensity 0.5, compensated normal log jumps with mean -0.05 and volatility 0.1.",
        TIGHT,
        math.fsum(
            math.exp(-intensity)
            * intensity**count
            / math.factorial(count)
            * NORMAL.cdf(-(math.log(ASSETS / DEBT) + drift + count * mean) / math.sqrt(VOL**2 + count * deviation**2))
            for count in range(40)
        ),
    )


def toggle() -> Row:
    """PIK decisions of a threshold, a logistic and an equity-comparison rule at leverage 0.8."""
    leverage = 0.8
    logistic = 1 / (1 + math.exp(2.0 - 4.0 * leverage))
    discount = math.exp(-0.03)
    pay_cash = (125 - 2) - 100 * discount
    defer = 125 - (100 + 2) * discount
    return (
        "Leverage 0.8 exceeds 0.7. Logistic probability 0.768525 straddles draws 0.5 and 0.9. At positive carry and zero volatility deferring two dollars is preferable.",
        TIGHT,
        [leverage > 0.7, logistic > 0.5, logistic > 0.9, defer > pay_cash],
    )


def usd(amount: Fraction | int) -> dict[str, str]:
    """Dollar amount, rounded to cents and printed without trailing zeros."""
    cents = round(amount * 100)
    text = f"{abs(cents) // 100}.{abs(cents) % 100:02d}".rstrip("0").rstrip(".")
    return {"amount": f"-{text}" if cents < 0 else text, "currency": "USD"}


def exchange_offer() -> Row:
    """Tender of a 50 position held at 60 for claims, cash and equity."""
    tender = 75 + 2 + 3
    gain = tender - 60
    return (
        "Tender components USD 75, 2 and 3. The USD 20 gain equals the hurdle and does not exceed it.",
        TIGHT,
        {
            "tender_pv": usd(tender),
            "pv_gain": usd(gain),
            "breakeven_holdout_pv": usd(tender),
            "tender_pv_per_old_par": tender / 50,
            "clears_hurdle": gain > 20,
        },
    )


def beta_recovery() -> Row:
    """Beta recovery with mean 40% and deviation 20%."""

    def cdf(x: float) -> float:
        return x**2 * (6 - 8 * x + 3 * x**2)

    return (
        "Beta(2,3) moments and 5th, 95th percentiles from bisection on the quartic CDF.",
        TIGHT,
        [2, 3, 0.04, 0.6, *(bisect(lambda x, level=level: cdf(x) - level, 0.0, 1.0) for level in (0.05, 0.95))],
    )


def workout() -> Row:
    """USD 1 million exposure against collateral realized in two years."""
    exposure, fees = 1_000_000.0, 80_000.0

    def outcome(collateral: float) -> dict[str, float]:
        net = (collateral - fees) / 1.05**2
        return {"lgd": 1 - net / exposure, "net_recovery": net, "recovery_rate": net / exposure}

    property_value = 800_000.0 * 0.7
    with_cash = outcome(property_value + 50_000.0)
    return (
        "Two-year 5% annual PV of collateral net of USD 80,000 fees with and without USD 50,000 cash. Binary64 allowance on dollar amounts.",
        1e-09,
        {"0": with_cash, "1": with_cash["net_recovery"], "2": outcome(property_value)},
    )


def downturn() -> Row:
    """35% LGD under a 99.9% systematic shock and under an 8 point add-on."""
    shock = 0.3 * math.sqrt(0.15) * NORMAL.inv_cdf(0.999) * math.sqrt(0.35 * 0.65)
    stressed, floored = 0.35 + shock, max(0.35 + 0.08, 0.1)
    return (
        "NormalDist 99.9% systematic shock to 35% LGD, sensitivity 0.30 and asset correlation 0.15. Add-on 8 points with a 10% floor.",
        TIGHT,
        {"0": stressed, "1": floored, "2": stressed, "3": floored},
    )


def exposure_at_default() -> Row:
    """Drawn balances plus converted undrawn commitments."""
    return (
        "USD 600 drawn and 400 undrawn, 75% and 40% conversions. Observed exposure USD 800 and fully drawn USD 500 loans.",
        TIGHT,
        [600 + 0.75 * 400, 600 / 1000, 1000, (800 - 600) / 400, 600 + 0.4 * 400, 500, 500, 600 + 0.75 * 400],
    )


def pd_cycle() -> Row:
    """Point-in-time and through-the-cycle conversions of a 2% default probability."""
    cycle, load, residual = -1.0, math.sqrt(0.15), math.sqrt(0.85)
    probit = NORMAL.inv_cdf(0.02)
    return (
        "Vasicek systematic shift at cycle index -1, asset correlation 0.15, NormalDist probits. Three equally weighted PDs average 1.5%.",
        TIGHT,
        [
            NORMAL.cdf(residual * probit + load * cycle),
            NORMAL.cdf((probit - load * cycle) / residual),
            math.fsum([0.01, 0.02, 0.015]) / 3,
        ],
    )


def zmijewski() -> float:
    """Zmijewski (1984) index at 5% return, 60% leverage and current ratio 1.5."""
    return -4.336 - 4.513 * 0.05 + 5.679 * 0.6 + 0.004 * 1.5


def master_scale() -> Row:
    """Grades of a three-band scale."""
    bands = (("A", 0.01, 0.005), ("B", 0.1, 0.04), ("C", 1.0, 0.3))

    def grade(pd: float) -> int:
        return next(index for index, (_, upper, _) in enumerate(bands) if pd <= upper)

    index = grade(0.02)
    return (
        "Contract bands at 1%, 10% and 100%.",
        TIGHT,
        {
            "0": {"input_pd": 0.02, "grade": bands[index][0], "grade_index": index, "central_pd": bands[index][2]},
            "1": [bands[grade(pd)][0] for pd in (0.5, 0.001, 0.05)],
        },
    )


def scoring() -> Row:
    """Altman, Ohlson and Zmijewski scores of one set of ratios."""
    emerging = 6.56 * 0.1 + 3.26 * 0.2 + 6.72 * 0.15 + 1.05 * 0.9
    ohlson = -1.32 - 0.407 * 5.0 + 6.03 * 0.6 - 1.43 * 0.1 + 0.0757 * 0.8 - 2.37 * 0.05 - 1.83 * 0.2 - 0.521 * 0.1
    return (
        "Offline Altman discriminants (1968 sales coefficient 0.999, EM adds 3.25), Ohlson 1980 logistic and Zmijewski 1984 probit for the stated ratios.",
        TIGHT,
        [
            {"score": 1.2 * 0.1 + 1.4 * 0.2 + 3.3 * 0.15 + 0.6 * 1.5 + 0.999 * 1.1},
            {"score": 0.717 * 0.1 + 0.847 * 0.2 + 3.107 * 0.15 + 0.420 * 0.9 + 0.998 * 1.1},
            {"score": emerging},
            {"score": emerging + 3.25},
            {"score": ohlson, "model_probability": 1 / (1 + math.exp(-ohlson))},
            {"score": zmijewski(), "model_probability": NORMAL.cdf(zmijewski())},
        ],
    )


def entity_recovery() -> tuple[Row, Fraction, Fraction]:
    """Loan of 100 and notes of 50, before any liability management."""
    plant = Fraction(50) * Fraction(8, 10)
    opco = Fraction(60 - 5)
    deficiency = 100 - plant
    to_loan = opco * deficiency / (deficiency + 40)
    to_intercompany = opco - to_loan
    holdco = 10 + to_intercompany
    guarantee = holdco * 50 / (50 + 50)
    loan = plant + to_loan + guarantee
    notes = holdco - guarantee

    def claim(recovered: Fraction, amount: int) -> dict[str, Any]:
        return {
            "recovered": usd(recovered),
            "shortfall": usd(amount - recovered),
            "recovery_rate": float(recovered / amount),
        }

    row = (
        "By hand. The plant nets 40. OpCo has 55 after costs for a 60 deficiency and the 40 loan: 33 and 22. HoldCo then has 32, shared equally by the guarantee capped at 50 and the notes of 50: 16 each.",
        TIGHT,
        {
            "distributable_value": usd(10 + 60 + plant),
            "total_recovered": usd(loan + notes),
            "outside_equity": usd(0),
            "claims": [claim(loan, 100), claim(notes, 50)],
            "intercompany": [{"recovered": usd(to_intercompany)}],
        },
    )
    return row, loan, notes


def lme_recovery() -> Row:
    """The same claims after a drop-down, a 60% uptier at 90 and a double dip of 20."""
    _, loan, notes = entity_recovery()
    plant = Fraction(40)
    first_out = Fraction(60) * Fraction(9, 10)
    opco = (60 - 10) + 20 - 5 + (10 + plant)
    shared = opco - first_out - 20
    stayed = shared * 40 / (40 + 40)
    holdco = 10 + shared - stayed
    guarantee = holdco * 20 / (20 + 50)
    # Recoveries are paid in cents, so changes are differences of rounded amounts.
    rows = (
        ("term loan", loan * Fraction(4, 10), stayed + guarantee),
        ("notes", notes, holdco - guarantee),
        ("first-out", loan * Fraction(6, 10), first_out),
        ("new notes", Fraction(0), Fraction(20)),
    )
    return (
        "By hand. Before: 89 of the loan of 100 and 16 of the notes, as in entity_recovery; the 40 and 60 parts of the loan held 35.6 and 53.4. After: UnSub returns 10 and the plant's 40 to OpCo, which has 50 + 20 - 5 + 50 = 115. The first-out 54 and the 20 lent on by Finance are paid in full, and Finance pays the new notes. The last 41 is split equally by the stayed loan of 40 and the intercompany loan of 40. HoldCo's 30.5 is split 20 to 50 between the capped guarantee and the notes: 8.71 and 21.79.",
        TIGHT,
        {
            "after": {
                "distributable_value": usd(10 + 60 + plant + 20),
                "total_recovered": usd(sum(after for _, _, after in rows)),
                "outside_equity": usd(0),
            },
            "claims": [
                {
                    "id": name,
                    "recovered_before": usd(before),
                    "recovered_after": usd(after),
                    "change": usd(round(after, 2) - round(before, 2)),
                }
                for name, before, after in rows
            ],
        },
    )


TRANSITIONS = np.array([[0.9, 0.08, 0.02], [0.1, 0.8, 0.1], [0.0, 0.0, 1.0]])
GENERATOR = np.array([[-0.1, 0.08, 0.02], [0.1, -0.2, 0.1], [0.0, 0.0, 0.0]])


def transition_matrix() -> Row:
    """Probabilities of an A/B/D matrix and its two-year power."""
    return (
        "A/B/D transition rows and two-year NumPy matrix product.",
        TIGHT,
        [0.02, 0.1, [0.1, 0.8, 0.1], (TRANSITIONS @ TRANSITIONS).tolist(), [0.02, 0.1, 1]],
    )


def spectral(matrix: np.ndarray, function: Callable[[np.ndarray], np.ndarray]) -> list[list[float]]:
    """Function of a diagonalizable matrix."""
    values, vectors = np.linalg.eig(matrix)
    return ((vectors * function(values)) @ np.linalg.inv(vectors)).real.tolist()


def generator() -> Row:
    """Exit rate, intensity, two-year projection, and the generator of the one-year matrix."""
    return (
        "NumPy eigendecomposition for exp(2Q) and principal matrix logarithm of the one-year transition matrix.",
        TIGHT,
        [0.1, 0.08, spectral(GENERATOR, lambda values: np.exp(2 * values)), spectral(TRANSITIONS, np.log)],
    )


def recovery() -> Row:
    """Logistic-normal recovery with center 40%, logit scale 25/24 and loading 40%."""
    location, load = math.log(0.4 / 0.6), 0.4
    scale = 25 / 24
    residual = math.sqrt(1 - load**2)
    # Probabilists' Gauss-Hermite nodes integrate against the normal density.
    nodes, weights = np.polynomial.hermite_e.hermegauss(96)
    weights = weights / weights.sum()

    def given(shift: float, deviation: float) -> float:
        return float(weights @ (1 / (1 + np.exp(-(location + shift + deviation * nodes)))))

    def sample(z: float, shock: float) -> float:
        return 1 / (1 + math.exp(-(location + scale * (load * z + residual * shock))))

    return (
        "96-node Gauss-Hermite integration of logit-normal recovery at 40% center, 25/24 logit scale, 40% market loading and fixed sample shocks.",
        TIGHT,
        [
            given(0.0, scale),
            *(given(scale * load * z, scale * residual) for z in (-2, 0, 2)),
            sample(-2, 1),
            sample(0, 0),
            sample(2, -0.5),
            True,
            False,
        ],
    )


def bernoulli() -> Row:
    """Joint defaults at 10% and 20% with correlation 30%."""
    first, second, correlation = 0.1, 0.2, 0.3
    both = first * second + correlation * math.sqrt(first * 0.9 * second * 0.8)
    joint = [both, first - both, second - both, 1 - first - second + both]
    cells = ([1, 1], [1, 0], [0, 1], [0, 0])
    drawn = next(cell for cell, upper in zip(cells, accumulate(joint), strict=True) if upper > 0.5)
    return (
        "Contingency table for 10% and 20% marginals and 30% correlation. Uniform draw 0.5 is in the no-default cell.",
        TIGHT,
        [joint, both / first, both / second, drawn, correlation],
    )


def latent() -> Row:
    """Factor models with volatilities 20% and 25% at -30%, and 20% and 30% at 50%."""
    lower = np.linalg.cholesky(np.array([[1.0, -0.3], [-0.3, 1.0]]))
    # CREDIT-09 pairs take a credit shock then a prepayment residual.
    # Publish both components in the contractual prepayment, credit order.
    paired = np.array([0.2, 0.25]) * (np.array([[0.0, 0.5], [1.0, -1.0]]) @ lower.T)[:, ::-1]
    draws = np.array([0.2, 0.3]) * (np.linalg.cholesky(np.array([[1.0, 0.5], [0.5, 1.0]])) @ np.array([1.0, -1.0]))
    return (
        "NumPy Cholesky at -30% with credit-first innovations and prepayment-first outputs. Label-order Cholesky at 50%.",
        TIGHT,
        {
            "0": [1, -0.3, -0.3, 1],
            "1": [0.2, 0.25],
            "2": paired[0].tolist(),
            "6": float(lower[1, 0]),
            "7": 0.25,
            "8": draws.tolist(),
            "9": [1, 0, 0, 1],
            "10": paired[1].tolist(),
        },
    )


def stress_attribution() -> Row:
    """Mean of the two worst of ten scenarios, by position."""
    pnls = {
        "A": [1.0, -2.0, 0.5, -4.0, 2.0, -1.0, 0.2, -3.0, 1.5, -0.5],
        "B": [-0.5, -1.0, 1.0, -2.5, 0.3, 0.8, -0.7, -1.5, 0.4, 0.1],
    }
    totals = [a + b for a, b in zip(*pnls.values(), strict=True)]
    worst = sorted(range(10), key=totals.__getitem__)[:2]
    tail = sum(totals[i] for i in worst)
    return (
        "Worst two of ten equally weighted portfolio observations are -6.5 and -4.5. Position averages -3.5 and -2.",
        TIGHT,
        {
            "n_tail_scenarios": 2,
            "tail_mass": 2,
            "position_contributions": [
                {
                    "position_id": name,
                    "avg_tail_pnl": sum(row[i] for i in worst) / 2,
                    "tail_loss_share": sum(row[i] for i in worst) / tail,
                    "worst_scenario_pnl": row[worst[0]],
                }
                for name, row in pnls.items()
            ],
        },
    )


def component_var() -> Row:
    """Euler share of position A in a 95% parametric P&L quantile."""
    weights, covariance = np.array([1.0, 2.0]), np.array([[0.04, 0.01], [0.01, 0.09]])
    marginal = covariance @ weights
    return (
        "NormalDist lower 5% quantile for signed P&L with Euler component A, weighted covariance 0.06 and variance 0.44.",
        TIGHT,
        [float(NORMAL.inv_cdf(0.05) * marginal[0] / math.sqrt(weights @ marginal))],
    )


def liquidity() -> Row:
    """Spread, liquidation horizon, liquidity-adjusted VaR and impact proxies."""
    amihud = (0.01 / 100 + 0.02 / 200) / 2
    return (
        "Bid and offer at 99.95 and 100.05, 50 daily capacity, Bangia half-spread, two-observation Roll, price-space Kyle and Amihud.",
        TIGHT,
        {
            "2": 0.1,
            "3": 0.1 / 100,
            "4": 0.05,
            "5": {"kind": "no_capacity"},
            "6": {"kind": "finite", "days": 1 / (100 * 0.5)},
            "7": "tier2",
            "8": {"lvar": -2000, "lvar_ratio": 2, "spread_cost": 0.5 * 0.02 * 100_000, "var": -1000},
            "9": {"lvar": -1, "spread_cost": 0.5 * 0.02 * 100, "var": 0},
            "10": {"total_cost": 0},
            "11": 2 * math.sqrt(0.01 * 0.01),
            "12": amihud * 50,
            "13": amihud,
        },
    )


# Order of the impact cases: shares, days, daily volatility and price.
SHARES, DAYS, DAILY_VOL, PRICE = 50_000.0, 5.0, 0.02, 100.0
# Standard deviation of the cost of selling at a constant rate.
UNIFORM_RISK = DAILY_VOL * PRICE * SHARES * math.sqrt(DAYS / 3)


def cost(permanent: float, temporary: float) -> dict[str, float]:
    """Impact cost of the order in dollars and in basis points of its value."""
    total = permanent + temporary
    return {
        "permanent_impact": permanent,
        "temporary_impact": temporary,
        "total_cost": total,
        "cost_bp": total / (SHARES * PRICE) * 1e4,
        "execution_risk": UNIFORM_RISK,
    }


def almgren_chriss() -> Row:
    """Linear permanent and temporary impact, and the optimal schedule."""
    gamma, eta, aversion = 1e-7, 1e-6, 1e-6
    permanent = 0.5 * gamma * SHARES**2
    urgency = math.sqrt(aversion * (DAILY_VOL * PRICE) ** 2 / eta)
    remaining = [SHARES * math.sinh(urgency * (DAYS - day)) / math.sinh(urgency * DAYS) for day in range(6)]
    sold = [before - after for before, after in pairwise(remaining)]
    return (
        "Almgren-Chriss uniform impact and continuous sinh inventory with urgency 2 per day evaluated on daily buckets. Allow accumulated dollar rounding.",
        1e-09,
        [
            cost(permanent, eta * SHARES**2 / DAYS),
            {
                "time_points": [float(day) for day in range(6)],
                "remaining": remaining,
                "quantities": sold,
                "expected_cost": permanent + eta * math.fsum(quantity**2 for quantity in sold),
            },
            [100, 0.0002],
        ],
    )


def kyle() -> Row:
    """Permanent impact of a uniform schedule."""
    impact = 1e-7
    permanent = 0.5 * impact * SHARES**2
    return (
        "Kyle permanent impact integrated over 50,000 shares, four equal execution buckets and uniform trading variance. Allow accumulated dollar rounding.",
        1e-09,
        [
            impact,
            cost(permanent, 0.0),
            {
                "time_points": [DAYS * step / 4 for step in range(5)],
                "remaining": [SHARES * (4 - step) / 4 for step in range(5)],
                "quantities": [SHARES / 4] * 4,
                "expected_cost": permanent,
            },
        ],
    )


SECTIONS: dict[str, Callable[[], Row]] = {
    "merton.default_probability": lambda: (LOGNORMAL, TIGHT, default_probability(1.0)),
    "merton.default_probabilities": lambda: (
        LOGNORMAL,
        TIGHT,
        [default_probability(horizon) for horizon in (1.0, 3.0, 5.0)],
    ),
    "merton.distance_to_default": lambda: (
        f"{LOGNORMAL} Physical drift 8%.",
        TIGHT,
        [distance(1.0), distance(1.0, 0.08), NORMAL.cdf(-distance(1.0, 0.08))],
    ),
    "merton.hazard_curve_sp": lambda: (f"{LOGNORMAL} Five-year survival.", TIGHT, 1 - default_probability(5.0)),
    "merton.spreads": merton_spreads,
    "merton.implied_equity": lambda: (
        "QuantLib BlackCalculator, one-year call value and delta elasticity.",
        TIGHT,
        list(equity(ASSETS, VOL, 1.0)),
    ),
    "merton.kmv_default_point": lambda: ("KMV short debt 40 and half of long debt 60.", TIGHT, 40 + 60 // 2),
    "merton.from_equity": merton_from_equity,
    "merton.from_cds_proxy_spread": lambda: (
        "Bisection on quarterly 40% recovery midpoint CDS at 250 bp, ACT/360 with half default accrual. Allow numerical root termination.",
        1e-09,
        bisect(lambda vol: cds_spread(vol) - 0.025, 0.01, 1.0),
    ),
    "merton.from_target_pd": merton_from_target_pd,
    "merton.credit_grades": credit_grades,
    "merton.new_with_dynamics": first_passage,
    "merton.jump_diffusion": jump_diffusion,
    "dynamic_recovery.recovery_at_notional": lambda: (
        "Contractual recoveries at 2.5 times initial notional, flat, inverse, inverse square root, 25% floor and 10% linear decline.",
        TIGHT,
        [0.4, 0.4 / 2.5, 0.4 / math.sqrt(2.5), max(0.4 / 2.5, 0.25), max(0.4 * (1 - 0.1 * 1.5), 0.05)],
    ),
    "endogenous_hazard.hazard": lambda: (
        "10% base intensity at 1.5 leverage. Power 2.5, exponential slope 2 and linear interpolation at 1.8, then post-PIK leverage 1.5.",
        TIGHT,
        [0.1 * (1.8 / 1.5) ** 2.5, 0.1 * math.exp(2 * (1.8 - 1.5)), 0.05 + 0.8 * (0.15 - 0.05), 0.1],
    ),
    "toggle.should_pik": toggle,
    "liability_management.exchange_offer": exchange_offer,
    "lgd.beta_recovery": beta_recovery,
    "lgd.workout": workout,
    "lgd.downturn": downturn,
    "lgd.ead": exposure_at_default,
    "pd.cycle": pd_cycle,
    "pd.master_scale": master_scale,
    "scoring": scoring,
    "entity_recovery": lambda: entity_recovery()[0],
    "lme_recovery": lme_recovery,
    "migration.transition_matrix": transition_matrix,
    "migration.generator": generator,
    "correlation.recovery": recovery,
    "correlation.bernoulli": bernoulli,
    "correlation.latent": latent,
    "correlation.cholesky_psd": lambda: (
        "NumPy lower Cholesky factor of correlation matrix at 50%, as rows.",
        TIGHT,
        np.linalg.cholesky(np.array([[1.0, 0.5], [0.5, 1.0]])).tolist(),
    ),
    "correlation.spec_json": lambda: (
        "Explicit Student t degrees of freedom and logistic-normal recovery inputs.",
        TIGHT,
        [
            {"degrees_of_freedom": 5, "type": "student_t"},
            {
                "type": "logistic_normal",
                "center": 0.4,
                "logit_scale": 1.0416666666666667,
                "systematic_loading": 0.4,
            },
        ],
    ),
    "factor.covariance_matrix": lambda: (
        "Two-factor input covariance, annual standard deviations 20% and 30%.",
        TIGHT,
        [0.04, 0.01, 0.01 / (0.2 * 0.3), [[0.04, 0.01], [0.01, 0.09]]],
    ),
    "factor.stress_attribution": stress_attribution,
    "factor.position_component_var": component_var,
    "liquidity.inputs_and_risk": liquidity,
    "liquidity.almgren_chriss": almgren_chriss,
    "liquidity.kyle": kyle,
}


def main() -> None:
    """Write the fixture."""
    rows = {}
    for name, section in SECTIONS.items():
        source, tolerance, expected = section()
        rows[name] = {"source": source, "abs_tol": tolerance, "expected": expected}
    OUT.write_text(json.dumps(rows, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
