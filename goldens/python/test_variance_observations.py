"""Goldens for variance swaps on published and pending closes."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import instrument_cashflows, price_instrument

from .fixtures import load

REFERENCE = load("valuations/variance_observations.json")
EXPECTED = REFERENCE["expected"]
LIVE = REFERENCE["live"]
STRIPS = load("valuations/variance_strips.json")
CONTRACTS = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/instruments/json_examples"


@pytest.fixture(params=["variance_swap", "fx_variance_swap"])
def contract(request: pytest.FixtureRequest) -> dict[str, Any]:
    contract = json.loads((CONTRACTS / f"{request.param}.json").read_text(encoding="utf-8"))
    contract["instrument"]["spec"].update(REFERENCE["terms"])
    return contract


def test_released_variance_and_its_unpaid_cash(contract: dict[str, Any]) -> None:
    market = MarketContext.from_json(json.dumps(REFERENCE["market"]))
    result = price_instrument(
        contract,
        market,
        "2025-01-08",
        "discounting",
        ["variance_expected", "variance_realized", "dv01", "bucketed_dv01"],
    )
    assert result.value.amount == pytest.approx(EXPECTED["pv"], abs=1e-8)
    assert result.metrics["variance_expected"] == pytest.approx(EXPECTED["variance"], abs=1e-15)
    assert result.metrics["variance_realized"] == pytest.approx(EXPECTED["variance"], abs=1e-15)
    for key in ("dv01", "bucketed_dv01", "bucketed_dv01::USD-OIS::1y"):
        assert result.metrics[key] == pytest.approx(EXPECTED["dv01"], abs=1e-9)
    (row,) = instrument_cashflows(contract, market, "2025-01-08", "discounting").flows
    assert row["amount"] == pytest.approx(EXPECTED["cash"], abs=1e-8)
    assert row["settlement_source"] == EXPECTED["source"]
    assert float(row["native_pv"]["amount"]) == pytest.approx(EXPECTED["pv"], abs=1e-8)
    due = price_instrument(contract, market, "2026-01-08", "discounting", [])
    assert due.value.amount == pytest.approx(EXPECTED["cash"], abs=1e-8)


def test_one_projected_day_then_the_official_close(contract: dict[str, Any]) -> None:
    contract["instrument"]["spec"].update(LIVE["terms"])
    market = MarketContext.from_json(json.dumps({**REFERENCE["market"], **LIVE["market"]}))
    result = price_instrument(
        contract,
        market,
        "2025-01-07",
        "discounting",
        ["variance_expected", "variance_realized", "variance_vega", "theta"],
    )
    assert result.value.amount == pytest.approx(LIVE["pv"], abs=1e-6)
    assert result.metrics["theta"] == pytest.approx(LIVE["theta"], abs=1e-6)
    assert result.metrics["variance_realized"] == pytest.approx(LIVE["realized"], abs=1e-15)
    assert result.metrics["variance_expected"] == pytest.approx(LIVE["variance"], abs=1e-12)
    assert result.metrics["variance_vega"] == pytest.approx(LIVE["variance_vega"], abs=1e-8)
    contract["instrument"]["spec"]["publication"] = REFERENCE["terms"]["publication"]
    settled = price_instrument(contract, market, "2025-01-08", "discounting", [])
    assert settled.value.amount == pytest.approx(EXPECTED["cash"], abs=1e-8)


@pytest.mark.parametrize("phase", ["before_close", "released"])
def test_opening_phase_controls_the_live_return(contract: dict[str, Any], phase: str) -> None:
    spec = contract["instrument"]["spec"]
    spec.update(LIVE["terms"], start_date="2025-01-07")
    spec["publication"] = {**spec["publication"], "phase": phase}
    market = MarketContext.from_json(json.dumps({**REFERENCE["market"], **LIVE["market"]}))
    result = price_instrument(contract, market, "2025-01-07", "discounting", ["variance_expected"])
    assert result.metrics["variance_expected"] == pytest.approx(LIVE["opening_variance"][phase], abs=1e-12)


@pytest.mark.parametrize("case", STRIPS["cases"], ids=lambda case: case["id"])
def test_projected_days_match_quantlib_option_strips(case: dict[str, Any]) -> None:
    strikes = case["strikes"]
    if isinstance(strikes, dict):
        strikes = [i * strikes["unit"] for i in range(strikes["first"], strikes["last"] + 1)]
    (surface,) = case["market"]["surfaces"]
    quotes = {"secondary_values": strikes, "vols_row_major": [case["volatility"]] * (2 * len(strikes))}
    market = MarketContext.from_json(json.dumps({**case["market"], "surfaces": [{**surface, **quotes}]}))
    result = price_instrument(case["instrument"], market, case["as_of"], "discounting", [])
    assert result.value.currency == Currency("USD")
    assert result.value.amount == pytest.approx(case["pv"], rel=0, abs=STRIPS["meta"]["extra"]["tolerance"]["pv"])
