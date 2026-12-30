"""Smoke-test the installed ``finstack_quant`` wheel."""

from __future__ import annotations

import importlib
import json
import math
from pathlib import Path
from types import ModuleType

import finstack_quant
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money

_CREDIT_REVIEW = Path(__file__).resolve().parents[2] / "finstack-quant" / "tests" / "fixtures" / "credit_review.json"


def _require(condition: bool, message: str) -> None:
    """Raise a useful failure when a packaged-wheel contract is not met."""
    if not condition:
        raise AssertionError(message)


def _import_public_packages() -> dict[str, ModuleType]:
    """Import every public top-level package advertised by the wheel.

    ``finstack_quant.__all__`` also lists ``__version__``, which is a plain
    attribute rather than an importable submodule — skip it here.
    """
    package_names = tuple(name for name in finstack_quant.__all__ if name != "__version__")
    _require(bool(package_names), "finstack_quant.__all__ must advertise packages")
    _require(
        len(package_names) == len(set(package_names)),
        f"finstack_quant.__all__ contains duplicate packages: {package_names}",
    )
    _require(
        "__version__" in finstack_quant.__all__,
        "finstack_quant.__all__ must include __version__",
    )

    return {name: importlib.import_module(f"finstack_quant.{name}") for name in package_names}


def _borrower_to_ticket(packages: dict[str, ModuleType]) -> None:
    """Take one borrower from its filings to a loan ticket with the installed wheel."""
    case = json.loads(_CREDIT_REVIEW.read_bytes())
    analytics = packages["statements_analytics"]

    review = analytics.financial_review(case["financial_review"])
    trailing = review["quarters"][-1]["ttm"]["contractual_ebitda"]
    _require(math.isclose(trailing, 100_000_000.0), f"Trailing EBITDA changed: {trailing}")

    downside = analytics.credit_downside(case["proposed_downside"])
    loss = downside["base"]["expected_loss"]
    _require(math.isclose(loss, 92_500.0), f"Expected loss on the two loans changed: {loss}")

    # USD 150,000 of stress room over a 10% stress loss on loan B.
    ticket = packages["portfolio"].credit_allocation(case["credit_allocation"])
    _require(
        ticket.position_id == "B" and math.isclose(ticket.amount, 1_500_000.0),
        f"Credit ticket changed: {ticket.position_id} {ticket.amount}",
    )


def main() -> None:
    """Exercise the installed wheel's package surface and pricing primitives."""
    packages = _import_public_packages()

    econ = packages["econ"]
    stored = json.loads(econ.schema.get("linear_fit.schema.json"))["examples"][0]
    prediction = econ.predict(econ.LinearFit.from_json(json.dumps(stored)), [[2.0]], ["x"])
    _require(math.isclose(prediction["mean"][0], 4.6, rel_tol=1e-12), "Econ saved-fit prediction changed")
    _require(prediction["level"] == stored["level"], "Econ prediction lost the fit's confidence level")

    _borrower_to_ticket(packages)

    version = finstack_quant.__version__
    _require(isinstance(version, str) and bool(version), "finstack_quant.__version__ must be a non-empty str")

    usd = Currency("USD")
    cash = Money(100.0, usd)
    _require(cash.currency == usd, "Money did not preserve its Currency")
    _require(math.isclose(cash.amount, 100.0), f"Money amount changed during construction: {cash.amount}")

    spot = 100.0
    strike = 100.0
    rate = 0.05
    dividend_yield = 0.02
    volatility = 0.20
    expiry = 1.0

    closed_form_price = packages["models"].bs_price({
        "spot": spot,
        "strike": strike,
        "rate": rate,
        "dividend_yield": dividend_yield,
        "volatility": volatility,
        "time_to_expiry": expiry,
        "option_type": "call",
    })
    estimate = (
        packages["models"]
        .monte_carlo.EuropeanPricer(
            num_paths=10_000,
            seed=42,
            use_parallel=False,
        )
        .price_gbm(
            {
                "spot": spot,
                "strike": strike,
                "rate": rate,
                "dividend_yield": dividend_yield,
                "volatility": volatility,
                "time_to_expiry": expiry,
                "option_type": "call",
            },
            time_grid={"type": "times", "times": [0.0, expiry]},
        )
        .estimate
    )
    monte_carlo_price = estimate.mean.amount

    for label, price in (
        ("models.bs_price", closed_form_price),
        ("models.monte_carlo.EuropeanPricer.price_gbm", monte_carlo_price),
    ):
        _require(math.isfinite(price), f"{label} returned a non-finite price: {price}")
        _require(price > 0.0, f"{label} returned a non-positive price: {price}")

    _require(
        math.isfinite(estimate.stderr) and estimate.stderr > 0.0, "Monte Carlo stderr must be a positive finite number"
    )
    _require(
        abs(closed_form_price - monte_carlo_price) < 4.0 * estimate.stderr,
        "Black-Scholes Monte Carlo drifted from closed form: "
        f"closed_form={closed_form_price}, monte_carlo={monte_carlo_price}, stderr={estimate.stderr}",
    )

    print(
        f"Packaged wheel smoke passed: imported {len(packages)} public packages; "
        f"Black-Scholes call={closed_form_price:.12g}"
    )


if __name__ == "__main__":
    main()
