"""American- and Bermudan-exercise equity option golden builders.

Two kinds of fixture cover Finstack's two early-exercise engines.

The ``black76`` model routes American and Bermudan exercise to a Leisen-Reimer
tree with a 201-step target. Finstack places each exercise date exactly on a
node: it takes the least odd step count at or above the target for which every
date falls on the grid (``aligned_lr_nodes``). Its fixtures compare with
QuantLib's ``BinomialVanillaEngine`` on the same ``lr`` tree and step count, and the Greeks with QuantLib repricing at
Finstack's documented bumps (delta at 1% of spot, gamma at 2% of spot, vega
at one vol point, rho at one rate point; see ``tree_finite_difference_greeks``
in the equity option pricer). The algorithms are the same, so the tolerance
is floating-point. A step-doubling tolerance does not fit a tree: Leisen-Reimer
American prices oscillate with the step count, so a doubled lattice can move
away from the limit. The converged value from QuantLib's high-precision
``QdFpAmericanEngine`` is recorded in ``source_detail`` to show the lattice
error.

The 1D PDE fixture compares with that converged value. Its tolerance follows
the rule of ``pde.py``: twice the change in Finstack's own price when every
grid dimension is doubled, recorded in ``PDE_REFINEMENT`` from the two Finstack
prices alone. American solves march BDF2 with the exercise penalty inside each
implicit solve on square-root-graded time levels, which is second order: on
2026-12-05 the production-grid error was 0.028 against a predicted 4/3 of the
0.022 change. The former scheme, Crank-Nicolson with the payoff projected
after each step, was first order and 0.468 off.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import (
    SCHEMA,
    VALUATION_DATE,
    constant_vol_surface,
    flat_discount_curve,
    market_snapshot,
    metadata,
    ql_date,
    tolerance,
)

CAPTURED_ON = "2026-12-05"
EXPIRY = ql.Date(30, 4, 2027)
SPOT = 100.0
STRIKE = 100.0
VOLATILITY = 0.20
QUANTITY = 100.0
TREE_STEPS = 201

# (grid, price on the production grid, price with every grid dimension doubled).
PDE_REFINEMENT: tuple[str, float, float] = (
    "200 space points and 100 time steps",
    701.831864616771,
    701.810272168939,
)


# Quarterly Bermudan exercise dates ending at expiry.
BERMUDAN_DATES = ["2026-07-30", "2026-10-30", "2027-01-29", "2027-04-30"]


def _exercise(bermudan: bool) -> Any:
    if bermudan:
        return ql.BermudanExercise([ql_date(date) for date in BERMUDAN_DATES])
    return ql.AmericanExercise(ql_date(VALUATION_DATE), EXPIRY)


def _price(
    engine: Callable[[Any], Any],
    option_type: int,
    spot: float,
    rate: float,
    q: float,
    vol: float,
    bermudan: bool = False,
) -> float:
    """Return QuantLib's unit early-exercise price under one Black-Scholes-Merton market."""
    evaluation_date = ql_date(VALUATION_DATE)
    ql.Settings.instance().evaluationDate = evaluation_date
    day_count = ql.Actual365Fixed()
    process = ql.BlackScholesMertonProcess(
        ql.QuoteHandle(ql.SimpleQuote(spot)),
        ql.YieldTermStructureHandle(ql.FlatForward(evaluation_date, q, day_count, ql.Continuous)),
        ql.YieldTermStructureHandle(ql.FlatForward(evaluation_date, rate, day_count, ql.Continuous)),
        ql.BlackVolTermStructureHandle(ql.BlackConstantVol(evaluation_date, ql.NullCalendar(), vol, day_count)),
    )
    option = ql.VanillaOption(
        ql.PlainVanillaPayoff(option_type, STRIKE),
        _exercise(bermudan),
    )
    option.setPricingEngine(engine(process))
    return option.NPV()


def aligned_tree_steps(dates: list[str]) -> int:
    """Return the least odd step count at or above ``TREE_STEPS`` putting every date on a node.

    Times are Actual/365F days from the valuation date over the days to expiry,
    so a date sits on a node when ``steps * days`` is a whole multiple of the
    days to expiry. With no exercise dates (American exercise) this is the target.
    """
    total = (EXPIRY - ql_date(VALUATION_DATE)) if dates else 1
    offsets = [ql_date(date) - ql_date(VALUATION_DATE) for date in dates]
    steps = TREE_STEPS if TREE_STEPS % 2 else TREE_STEPS + 1
    while any(steps * offset % total for offset in offsets):
        steps += 2
    return steps


def _tree(steps: int) -> Callable[[Any], Any]:
    return lambda process: ql.BinomialVanillaEngine(process, "lr", steps)


def _converged(process: Any) -> Any:
    return ql.QdFpAmericanEngine(process, ql.QdFpAmericanEngine.highPrecisionScheme())


def _tree_expected(option_type: int, rate: float, q: float, bermudan: bool, steps: int) -> dict[str, float]:
    """Return the tree price and Finstack's bump-and-reprice Greeks, scaled by quantity."""

    def price(spot: float = SPOT, r: float = rate, vol: float = VOLATILITY) -> float:
        return _price(_tree(steps), option_type, spot, r, q, vol, bermudan)

    base = price()
    h_delta = 0.01 * SPOT
    h_gamma = 0.02 * SPOT
    return {
        "delta": (price(spot=SPOT + h_delta) - price(spot=SPOT - h_delta)) / (2.0 * h_delta) * QUANTITY,
        "gamma": (price(spot=SPOT + h_gamma) - 2.0 * base + price(spot=SPOT - h_gamma)) / h_gamma**2 * QUANTITY,
        "npv": base * QUANTITY,
        "rho": (price(r=rate + 0.01) - price(r=rate - 0.01)) / 2.0 / 100.0 * QUANTITY,
        "vega": (price(vol=VOLATILITY + 0.01) - price(vol=VOLATILITY - 0.01)) / 2.0 * QUANTITY,
    }


def _fixture(
    *,
    product: str,
    name: str,
    description: str,
    model: str,
    option_type: str,
    rate: float,
    dividend_yield: float,
    source_detail: str,
    expected: dict[str, float],
    tolerances: dict[str, Any],
    bermudan: bool = False,
) -> dict[str, Any]:
    meta = metadata(
        name=name,
        domain="equity.equity_option",
        description=description,
        product=product,
        source_detail=source_detail,
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": model,
        "market": market_snapshot(
            [flat_discount_curve("USD-OIS", rate)],
            prices={
                "SPX-DIVYIELD": {"unitless": dividend_yield},
                "SPX-SPOT": {"price": {"amount": str(SPOT), "currency": "USD"}},
            },
            surfaces=[constant_vol_surface("SPX-VOL-QL", VOLATILITY, reference_date=VALUATION_DATE)],
        ),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "equity_option",
                "spec": {
                    "id": name.upper().replace("_", "-"),
                    "underlying_ticker": "SPX",
                    "strike": STRIKE,
                    "option_type": option_type,
                    "exercise_style": "bermudan" if bermudan else "american",
                    **({"exercise_dates": BERMUDAN_DATES} if bermudan else {}),
                    "expiry": "2027-04-30",
                    "quantity": QUANTITY,
                    "currency": "USD",
                    "discount_curve_id": "USD-OIS",
                    "spot_id": "SPX-SPOT",
                    "vol_surface_id": "SPX-VOL-QL",
                    "div_yield_id": "SPX-DIVYIELD",
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": tolerances,
    }


def _tree_fixture(
    *, product: str, name: str, description: str, option_type: str, rate: float, q: float, bermudan: bool = False
) -> dict[str, Any]:
    ql_type = ql.Option.Call if option_type == "call" else ql.Option.Put
    steps = aligned_tree_steps(BERMUDAN_DATES if bermudan else [])
    expected = _tree_expected(ql_type, rate, q, bermudan, steps)
    # The converged American value bounds a Bermudan's from above.
    converged = _price(_converged, ql_type, SPOT, rate, q, VOLATILITY) * QUANTITY
    comparison = "Converged QdFpAmericanEngine American value" if bermudan else "Converged QdFpAmericanEngine value"
    reason = (
        f"QuantLib runs the same {steps}-step Leisen-Reimer tree and the same bump-and-reprice stencils; "
        "tolerance permits only floating-point residual."
    )
    return _fixture(
        product=product,
        name=name,
        description=description,
        model="black76",
        option_type=option_type,
        rate=rate,
        dividend_yield=q,
        source_detail=(
            f"QuantLib {ql.__version__} BinomialVanillaEngine('lr', {steps}); Greeks by repricing at "
            f"Finstack's tree bumps. {comparison} {converged!r} for comparison."
        ),
        expected=expected,
        tolerances={metric: tolerance(1e-7, reason) for metric in expected},
        bermudan=bermudan,
    )


def build_american_equity_put() -> dict[str, Any]:
    """Build the one-year ATM American equity put priced on the Leisen-Reimer tree."""
    return _tree_fixture(
        product="american_equity_put",
        name="spx_american_atm_put_1y_quantlib",
        description="One-year ATM American equity put on a 201-step Leisen-Reimer tree.",
        option_type="put",
        rate=0.04,
        q=0.02,
    )


def build_american_equity_call_dividend() -> dict[str, Any]:
    """Build the one-year ATM American call on a high-yield underlying, where early exercise has value."""
    return _tree_fixture(
        product="american_equity_call_dividend",
        name="spx_american_atm_call_high_dividend_1y_quantlib",
        description=(
            "One-year ATM American equity call with a 6% dividend yield above a 2% rate, "
            "on a 201-step Leisen-Reimer tree."
        ),
        option_type="call",
        rate=0.02,
        q=0.06,
    )


def build_bermudan_equity_put() -> dict[str, Any]:
    """Build the one-year ATM Bermudan equity put, quarterly exercise, on the Leisen-Reimer tree."""
    return _tree_fixture(
        product="bermudan_equity_put",
        name="spx_bermudan_atm_put_1y_quarterly_quantlib",
        description=(
            "One-year ATM Bermudan equity put exercisable quarterly, on a Leisen-Reimer tree whose "
            "365 steps put every exercise date on a node."
        ),
        option_type="put",
        rate=0.04,
        q=0.02,
        bermudan=True,
    )


def build_american_equity_put_pde() -> dict[str, Any]:
    """Build the one-year ATM American equity put priced by the 1D PDE."""
    rate, q = 0.04, 0.02
    grid, production, doubled = PDE_REFINEMENT
    converged = _price(_converged, ql.Option.Put, SPOT, rate, q, VOLATILITY) * QUANTITY
    return _fixture(
        product="american_equity_put_pde",
        name="spx_american_atm_put_1y_pde_quantlib",
        description="One-year ATM American equity put on the 1D PDE (BDF2 with an implicit penalty) against a converged reference.",
        model="pde_crank_nicolson_1d",
        option_type="put",
        rate=rate,
        dividend_yield=q,
        source_detail=(
            f"QuantLib {ql.__version__} QdFpAmericanEngine, high-precision scheme. Finstack grid refinement "
            f"({grid}): {production!r} on the production grid, {doubled!r} with every dimension doubled."
        ),
        expected={"npv": converged},
        tolerances={
            "npv": {
                "abs": 2.0 * abs(production - doubled),
                "tolerance_reason": (
                    "Twice the change in Finstack's own price when every grid dimension is doubled; a "
                    "second-order scheme's production-grid error is about 4/3 of that change."
                ),
            }
        },
    )


EARLY_EXERCISE_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "american_equity_put": ("equity_option/spx_american_atm_put_1y_quantlib.json", build_american_equity_put),
    "american_equity_call_dividend": (
        "equity_option/spx_american_atm_call_high_dividend_1y_quantlib.json",
        build_american_equity_call_dividend,
    ),
    "bermudan_equity_put": (
        "equity_option/spx_bermudan_atm_put_1y_quarterly_quantlib.json",
        build_bermudan_equity_put,
    ),
    "american_equity_put_pde": (
        "equity_option/spx_american_atm_put_1y_pde_quantlib.json",
        build_american_equity_put_pde,
    ),
}
