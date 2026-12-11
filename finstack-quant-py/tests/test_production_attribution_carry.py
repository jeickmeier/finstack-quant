"""The native host preserves gross carry and explicit financing detail."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.attribution import AttributionInputs, attribute_pnl


def test_funded_bond_carry_matches_gross_endpoint_pnl() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/attribution/tests/fixtures/production_gross_carry.json"
        ).read_text()
    )
    result = attribute_pnl(
        fixture["instrument"],
        AttributionInputs.from_json(
            json.dumps({
                "market_t0": fixture["market"],
                "market_t1": fixture["market"],
                "as_of_t0": fixture["as_of_t0"],
                "as_of_t1": fixture["as_of_t1"],
                "method": "metrics_based",
                "metrics": ["theta", "carry_total", "coupon_income", "pull_to_par", "roll_down", "funding_cost"],
            })
        ),
    )
    payload = json.loads(result.to_json())
    detail = payload["carry_detail"]
    assert float(detail["funding_cost"]["amount"]) > 0
    assert abs(float(payload["carry"]["amount"]) - float(payload["total_pnl"]["amount"])) < 0.01
    assert abs(float(payload["residual"]["amount"])) < 0.01


@pytest.mark.parametrize("method", ["metrics_based", {"taylor": {}}])
def test_convertible_credit_move_is_not_counted_as_rates(method: str | dict) -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/attribution/tests/fixtures/production_convertible_credit.json"
        ).read_text()
    )
    result = attribute_pnl(
        fixture["instrument"],
        AttributionInputs.from_json(
            json.dumps({
                "market_t0": fixture["market_t0"],
                "market_t1": fixture["market_t1"],
                "as_of_t0": fixture["as_of_t0"],
                "as_of_t1": fixture["as_of_t1"],
                "method": method,
            })
        ),
    )
    payload = json.loads(result.to_json())
    # Rolled-forward rate moves leave only float noise on unchanged rates.
    assert abs(float(payload["rates_curves_pnl"]["amount"])) < 1e-6
    credit = float(payload["credit_curves_pnl"]["amount"])
    assert credit < 0.0
    assert abs(credit) > 5.0 * abs(float(payload["residual"]["amount"]))


def test_attribute_pnl_envelope_preserves_canonical_json() -> None:
    import pickle

    from finstack_quant.attribution import (
        AttributionEnvelope,
        AttributionResultEnvelope,
        attribute_pnl_envelope,
    )

    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/attribution/tests/fixtures/production_convertible_credit.json"
        ).read_text()
    )
    spec = json.dumps({
        "schema": "finstack_quant.attribution/1",
        "attribution": {
            "instrument": fixture["instrument"]["instrument"],
            "market_t0": fixture["market_t0"],
            "market_t1": fixture["market_t1"],
            "as_of_t0": fixture["as_of_t0"],
            "as_of_t1": fixture["as_of_t1"],
            "method": "metrics_based",
        },
    })
    typed = attribute_pnl_envelope(AttributionEnvelope.from_json(spec))
    assert isinstance(typed, AttributionResultEnvelope)
    assert AttributionResultEnvelope.from_json(typed.to_json()).to_json() == typed.to_json()
    assert json.loads(typed.attribution.to_json()) == json.loads(typed.to_json())["result"]["attribution"]
    assert isinstance(typed.results_meta, dict)
    restored = pickle.loads(pickle.dumps(typed))  # noqa: S301 - trusted in-process round trip
    assert restored.to_json() == typed.to_json()
