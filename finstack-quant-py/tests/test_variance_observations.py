"""Exercise publication and payment through the public equity and FX entry points."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import instrument_cashflows, price_instrument

ROOT = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests"


@pytest.fixture(params=["variance_swap", "fx_variance_swap"])
def case(request: pytest.FixtureRequest) -> dict[str, Any]:
    inputs = json.loads((ROOT / "fixtures/variance_observations_host.json").read_text())
    contract = json.loads((ROOT / "instruments/json_examples" / f"{request.param}.json").read_text())
    contract["instrument"]["spec"].update(inputs["terms"])
    return {**inputs, "contract": contract}


def test_official_close_and_outstanding_cash(case: dict[str, Any]) -> None:
    market = MarketContext.from_json(json.dumps(case["market"]))
    contract = case["contract"]
    expected = case["expected"]
    result = price_instrument(
        contract,
        market,
        "2025-01-08",
        "discounting",
        ["variance_expected", "variance_realized", "variance_vega", "vega", "dv01", "bucketed_dv01"],
    )
    assert result.value.amount == pytest.approx(expected["pv"], abs=1e-8)
    assert result.metrics["variance_expected"] == pytest.approx(expected["variance"], abs=1e-15)
    assert result.metrics["variance_realized"] == pytest.approx(expected["variance"], abs=1e-15)
    assert result.metrics["variance_vega"] == 0.0
    assert result.metrics["vega"] == 0.0
    for key in ("dv01", "bucketed_dv01", "bucketed_dv01::USD-OIS::1y"):
        assert result.metrics[key] == pytest.approx(expected["dv01"], abs=1e-9)
    (row,) = instrument_cashflows(contract, market, "2025-01-08", "discounting").flows
    assert row["date"] == "2026-01-08"
    assert row["amount"] == pytest.approx(expected["cash"], abs=1e-8)
    assert row["kind"] == "derivative_settlement"
    assert row["currency"] == "USD"
    assert row["settlement_source"] == expected["source"]
    assert float(row["native_pv"]["amount"]) == pytest.approx(expected["pv"], abs=1e-8)

    due = price_instrument(contract, market, "2026-01-08", "discounting", [])
    assert due.value.amount == pytest.approx(expected["cash"], abs=1e-8)
    with pytest.raises(ValueError, match="overdue"):
        price_instrument(contract, market, "2026-01-09", "discounting", [])
    spec = contract["instrument"]["spec"]
    spec["payment"] = {"status": "residual", "amount": {"amount": "25", "currency": "USD"}, "due": "2026-01-09"}
    assert price_instrument(contract, market, "2026-01-09", "discounting", []).value.amount == 25.0
    spec["payment"] = {"status": "discharged", "date": "2026-01-09"}
    with pytest.raises(ValueError, match="discharge"):
        price_instrument(contract, market, "2026-01-08", "discounting", [])
    assert price_instrument(contract, market, "2026-01-09", "discounting", []).value.amount == 0.0
    assert not instrument_cashflows(contract, market, "2026-01-09", "discounting").flows


def test_roll_uses_live_mark_and_preserves_official_history(case: dict[str, Any]) -> None:
    contract = case["contract"]
    live = case["live"]
    spec = contract["instrument"]["spec"]
    spec.update(live["terms"])
    market = MarketContext.from_json(json.dumps({**case["market"], **live["market"]}))
    restored = MarketContext.from_json(market.to_json())
    result = price_instrument(
        contract,
        restored,
        "2025-01-07",
        "discounting",
        ["variance_expected", "variance_realized", "variance_vega", "theta"],
    )
    assert result.value.amount == pytest.approx(live["pv"], abs=1e-6)
    assert result.metrics["theta"] == pytest.approx(live["theta"], abs=1e-6)
    assert result.metrics["variance_realized"] == pytest.approx(live["realized"], abs=1e-15)
    assert result.metrics["variance_expected"] == pytest.approx(live["variance"], abs=1e-12)
    assert result.metrics["variance_vega"] == pytest.approx(live["variance_vega"], abs=1e-8)
    assert restored.get_series("CLOSE").authority == case["expected"]["source"]["authority"]
    assert restored.get_series("CLOSE").get_value_exact("2025-01-08") == 1.12
    with pytest.raises(ValueError, match="contingent"):
        instrument_cashflows(contract, restored, "2025-01-07", "discounting")
    with pytest.raises(ValueError, match="publication"):
        price_instrument(contract, restored, "2025-01-08", "discounting", [])
    spec["publication"] = case["terms"]["publication"]
    actual = price_instrument(contract, restored, "2025-01-08", "discounting", [])
    assert actual.value.amount == pytest.approx(case["expected"]["cash"], abs=1e-8)


def test_opening_phase_controls_live_return(case: dict[str, Any]) -> None:
    contract = case["contract"]
    live = case["live"]
    spec = contract["instrument"]["spec"]
    spec.update(live["terms"], start_date="2025-01-07")
    snapshot = {**case["market"], **live["market"]}
    market = MarketContext.from_json(json.dumps(snapshot))
    for phase, expected in live["opening_variance"].items():
        spec["publication"]["phase"] = phase
        result = price_instrument(contract, market, "2025-01-07", "discounting", ["variance_expected"])
        assert result.metrics["variance_expected"] == pytest.approx(expected, abs=1e-12)
    spec["publication"]["phase"] = "unpublished"
    with pytest.raises(ValueError, match="unresolved opening"):
        price_instrument(contract, market, "2025-01-07", "discounting", [])
    spec["publication"]["phase"] = "released"
    del snapshot["series"][0]["observations"][1]
    missing = MarketContext.from_json(json.dumps(snapshot))
    with pytest.raises(ValueError, match="missing exact variance fixing"):
        price_instrument(contract, missing, "2025-01-07", "discounting", [])


def test_unreleased_stored_close_is_not_settled(case: dict[str, Any]) -> None:
    market = MarketContext.from_json(json.dumps(case["market"]))
    contract = case["contract"]
    contract["instrument"]["spec"]["publication"]["phase"] = "unpublished"
    with pytest.raises(ValueError, match="no positive remaining horizon"):
        instrument_cashflows(contract, market, "2025-01-08", "discounting")


@pytest.mark.parametrize("field", ["source", "version", "basis"])
def test_exact_fixing_identity(case: dict[str, Any], field: str) -> None:
    case["market"]["series"][0]["authority"][field] = "other"
    market = MarketContext.from_json(json.dumps(case["market"]))
    with pytest.raises(ValueError, match="authority"):
        price_instrument(case["contract"], market, "2025-01-08", "discounting", [])


@pytest.mark.parametrize("index", [0, 1, 2])
def test_missing_required_close(case: dict[str, Any], index: int) -> None:
    del case["market"]["series"][0]["observations"][index]
    market = MarketContext.from_json(json.dumps(case["market"]))
    with pytest.raises(ValueError, match="missing exact variance fixing"):
        price_instrument(case["contract"], market, "2025-01-08", "discounting", [])


@pytest.mark.parametrize("field", ["settlement_date", "payment", "publication"])
def test_no_implicit_variance_terms(case: dict[str, Any], field: str) -> None:
    del case["contract"]["instrument"]["spec"][field]
    market = MarketContext.from_json(json.dumps(case["market"]))
    with pytest.raises(ValueError, match=field):
        price_instrument(case["contract"], market, "2025-01-08", "discounting", [])


def test_no_authority_for_eligible_history(case: dict[str, Any]) -> None:
    del case["market"]["series"][0]["authority"]
    market = MarketContext.from_json(json.dumps(case["market"]))
    assert market.get_series("CLOSE").authority is None
    with pytest.raises(ValueError, match="authority"):
        price_instrument(case["contract"], market, "2025-01-08", "discounting", [])
