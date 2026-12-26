"""Independent controls and request-order invariants on the original vendor tickets."""

from collections.abc import Callable
import json
import math
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import price_instrument
from tests.golden.runners.pricing_common import _resolve_market

ROOT = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests"
BOND = "bloomberg/bond/bhccn_10_2032_callable_bloomberg"
CAP = "bloomberg/cap_floor/usd_cap_5y_atm_black"
PAYER = "bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216"
SPX = "quantlib/variance_swap/spx_variance_swap_1y_skew_quantlib"


def _ticket(name: str) -> dict[str, Any]:
    return json.loads((ROOT / "golden/data/pricing" / f"{name}.json").read_text())


def _price(case: dict[str, Any]) -> Callable[..., ValuationResult]:
    if "metadata" in case:
        market = _resolve_market(case["market"])
        as_of = case["metadata"]["valuation_date"]
    else:
        market = MarketContext.from_json(json.dumps(case["market"]))
        as_of = case["valuation_date"]

    def request(metrics: list[str] | None = None) -> ValuationResult:
        return price_instrument(case["instrument"], market, as_of, model=case["model"], metrics=metrics)

    return request


def _bundle(case: dict[str, Any], metrics: list[str], singles: list[str]) -> ValuationResult:
    """Check routing invariants. Financial targets are asserted separately below."""
    price = _price(case)
    result = price(metrics)
    assert result.currency == "USD"
    assert math.isfinite(result.price)
    assert price().price == result.price
    reverse = price(list(reversed(metrics)))
    assert reverse.price == result.price
    for name in metrics:
        assert math.isfinite(result.metrics[name])
        assert reverse.metrics[name] == result.metrics[name]
    for name in singles:
        assert price([name]).metrics[name] == result.metrics[name]
    return result


def test_bond_option_and_street_yield() -> None:
    """Exercise both BHCCN metric paths against the independently priced one-call tree."""
    case = json.loads((ROOT / "fixtures/vendor_bond.json").read_text())
    options = ["embedded_option_value", "option_free_ytm"]
    result = _bundle(case, options, options)
    assert result.price == pytest.approx(case["expected"]["npv"], abs=case["tolerances"]["npv"]["abs"], rel=0)
    for key in options:
        assert result.metrics[key] == pytest.approx(case["expected"][key], abs=case["tolerances"][key]["abs"], rel=0)


def test_bhccn_quote_and_option_request_order() -> None:
    """The screen resolves the callable quote. OAS, B1 and B2 are order checks only.

    The golden runner compares those three with the screen and bounds each gap.
    """
    case = _ticket(BOND)
    options = ["embedded_option_value", "option_free_ytm"]
    quotes = ["clean_price", "dirty_price", "ytm"]
    result = _bundle(case, [*quotes, "oas", *options], options)
    for key in quotes:
        assert result.metrics[key] == pytest.approx(case["expected"][key], abs=case["tolerances"][key]["abs"], rel=0)


def test_sofr_cap_scalar_model() -> None:
    """Analytical scalar HW1F control in cap_floor/RECONCILIATION.md, USD and USD per 0.01 sigma.

    DV01 is an order check only. The golden runner compares it with SWPM and bounds the gap.
    """
    case = _ticket(CAP)
    result = _bundle(case, ["hw_sigma_vega", "dv01"], ["hw_sigma_vega"])
    assert result.price == pytest.approx(257_834.9977767918, abs=1e-6, rel=0)
    assert result.metrics["hw_sigma_vega"] == pytest.approx(
        case["expected"]["hw_sigma_vega"], abs=case["tolerances"]["hw_sigma_vega"]["abs"], rel=0
    )


def test_payer_analytic_greeks() -> None:
    """QuantLib Bachelier controls. SWPM's separate scenario sensitivity is unresolved."""
    case = _ticket(PAYER)
    reference = json.loads((ROOT / "fixtures/vendor_swaption.json").read_text())
    expected = reference["payer"]
    tolerance = reference["tolerances"]
    greeks = ["vega", "delta", "gamma"]
    result = _bundle(case, [*greeks, "dv01"], ["vega"])
    assert result.price == pytest.approx(expected["npv"], abs=tolerance["npv"], rel=0)
    for key in greeks:
        assert result.metrics[key] == pytest.approx(expected[key], abs=tolerance[key], rel=0)
    assert result.metrics["dv01"] == pytest.approx(
        case["expected"]["dv01"], abs=case["tolerances"]["dv01"]["abs"], rel=0
    )


def test_spx_discrete_variance() -> None:
    """Independent 251-interval control in docs/vendor-reconciliation/variance.md."""
    case = _ticket(SPX)
    result = _bundle(case, ["variance_notional", "variance_expected", "variance_strike_vol"], ["variance_expected"])
    assert result.metrics["variance_notional"] == 1_000_000
    assert result.metrics["variance_strike_vol"] == 0.2
    assert result.metrics["variance_expected"] == pytest.approx(
        case["expected"]["variance_expected"], abs=case["tolerances"]["variance_expected"]["abs"], rel=0
    )


@pytest.mark.parametrize("key", ["embedded_option_value", "option_free_ytm"])
def test_bhccn_requires_selected_curve(key: str) -> None:
    case = _ticket(BOND)
    overrides = case["instrument"]["instrument"]["spec"]["instrument_pricing_overrides"]
    overrides["model_config"]["tree_discount_curve_id"] = "S23-MISSING"
    with pytest.raises(KeyError, match="Curve not found: S23-MISSING"):
        _price(case)([key])


def test_partial_cap_parameters() -> None:
    case = _ticket(CAP)
    del case["instrument"]["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]["hw1f_sigma"]
    with pytest.raises(ValueError, match="requires hw1f_mean_reversion with either hw1f_sigma or hw1f_sigma_schedule"):
        _price(case)()


def test_cap_schedule_must_replace_scalar() -> None:
    case = _ticket(CAP)
    config = case["instrument"]["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]
    config["hw1f_sigma_schedule"] = {"times": [0.0], "values": [0.0102198114667328]}
    price = _price(case)
    with pytest.raises(ValueError, match="supplies both hw1f_sigma and hw1f_sigma_schedule"):
        price()
    del config["hw1f_sigma"]
    # Same constant short-rate volatility as the archived analytical cap.
    assert price().price == pytest.approx(257_834.9977767918, abs=1e-6, rel=0)


@pytest.mark.parametrize(
    ("ticket", "metric", "message"),
    [
        (CAP, "vega", "use hw_sigma_vega"),
        (PAYER, "hw_sigma_vega", "hw_sigma_vega requires HullWhite1F"),
    ],
)
def test_model_and_quote_shocks_are_distinct(ticket: str, metric: str, message: str) -> None:
    price = _price(_ticket(ticket))
    with pytest.raises(ValueError, match=message):
        price([metric])


@pytest.mark.parametrize(
    ("ticket", "fields", "message"),
    [
        (PAYER, {"expiry": "2030-12-20"}, "swaption expiry"),
        (PAYER, {"notional": {"amount": "10000000", "currency": "USDX"}}, "USDX"),
        (SPX, {"settlement_date": "2027-04-29"}, "settlement date precedes final observation"),
        (SPX, {"trading_days_per_year": math.nan}, "non-finite float"),
        (SPX, {"notional": {"amount": "1.000000000000000000000000000001", "currency": "USD"}}, "exactly representable"),
    ],
)
def test_invalid_vendor_terms(ticket: str, fields: dict[str, Any], message: str) -> None:
    case = _ticket(ticket)
    case["instrument"]["instrument"]["spec"].update(fields)
    with pytest.raises(ValueError, match=message):
        _price(case)()
