"""Bonds, swaps, swaptions and American futures options against QuantLib.

``generate_rate_risk.py`` and ``generate_future_option_american.py``, beside the data, write the fixtures.
"""

from __future__ import annotations

import json
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import Swaption, price_instrument

from .fixtures import load

RATE_RISK = load("valuations/rate_risk.json")
FUTURE_OPTION = load("valuations/future_option_american.json")


def _instrument_id(case: dict[str, Any]) -> str:
    return case["instrument"]["instrument"]["spec"]["id"]


def _market(suite: dict[str, Any]) -> MarketContext:
    return MarketContext.from_json(json.dumps(suite["meta"]["extra"]["market"]))


@pytest.mark.parametrize("case", RATE_RISK["cases"], ids=_instrument_id)
def test_bond_and_swap_rate_risk_match_quantlib(case: dict[str, Any]) -> None:
    """Value, parallel DV01 and the total of the key rates, in dollars."""
    extra = RATE_RISK["meta"]["extra"]
    metrics = ["dv01", "bucketed_dv01"]
    result = price_instrument(case["instrument"], _market(RATE_RISK), extra["as_of"], "discounting", metrics)
    assert result.value.amount == pytest.approx(case["pv"], rel=0, abs=extra["tolerance"])
    for metric in metrics:
        assert result.get_metric(metric) == pytest.approx(case[metric], rel=0, abs=extra["tolerance"])


@pytest.mark.parametrize("case", RATE_RISK["meta"]["extra"]["swaptions"], ids=_instrument_id)
def test_swaption_matches_quantlib(case: dict[str, Any]) -> None:
    """Forward swap rate and Black value. The annuity has no binding."""
    extra = RATE_RISK["meta"]["extra"]
    market = _market(RATE_RISK)
    forward = Swaption.from_json(json.dumps(case["instrument"])).forward_swap_rate(market, extra["as_of"])
    assert forward == pytest.approx(case["forward"], rel=0, abs=extra["swaption_rate_tolerance"])
    result = price_instrument(case["instrument"], market, extra["as_of"], "black76")
    assert result.value.amount == pytest.approx(case["pv"], rel=0, abs=extra["tolerance"])


@pytest.mark.parametrize("case", FUTURE_OPTION["cases"], ids=lambda case: f"steps{case['steps']}")
def test_american_future_option_matches_quantlib(case: dict[str, Any]) -> None:
    """Value on each tree size, and delta where the reference has one."""
    extra = FUTURE_OPTION["meta"]["extra"]
    result = price_instrument(
        extra["instrument"],
        _market(FUTURE_OPTION),
        extra["as_of"],
        "discounting",
        ["delta"] if "delta" in case else [],
        {"instrument_pricing_overrides": {"model_config": {"tree_steps": case["steps"]}}},
    )
    assert result.value.amount == pytest.approx(case["pv"], rel=0, abs=extra["tolerance"]["pv"])
    if "delta" in case:
        assert result.get_metric("delta") == pytest.approx(case["delta"], rel=0, abs=extra["tolerance"]["delta"])
