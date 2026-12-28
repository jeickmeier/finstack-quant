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
    # Independent USD PV of ten remaining $25k coupons plus par
    # (USNY, ACT/365F). One day of growth at 5% OIS and 3% repo.
    # Check each in cents, including gross P&L before financing.
    assert float(detail["funding_cost"]["amount"]) == pytest.approx(83.6952775172, abs=0.01)
    assert float(payload["carry"]["amount"]) == pytest.approx(139.4959510197, abs=0.01)
    assert float(payload["total_pnl"]["amount"]) == pytest.approx(139.4959510197, abs=0.01)
    assert abs(float(payload["residual"]["amount"])) < 0.01


# Independent exact-dated daily CRR valuation with voluntary conversion and
# zero recovery. Risk-free time ACT/365F, CDS hazard time ACT/360.
# The 150 bp widening is applied to the opening and rolled tangents,
# respectively. Allow one cent for the quote bootstrap versus interpolation
# between the two given sets of calibrated hazard pillars.
@pytest.mark.parametrize(
    ("method", "credit", "residual"),
    [("metrics_based", -63.47630955138, 2.98184857942), ({"taylor": {}}, -63.44847324050, 2.95401226853)],
)
def test_convertible_credit_move_is_not_counted_as_rates(method: str | dict, credit: float, residual: float) -> None:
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
    assert float(payload["total_pnl"]["amount"]) == pytest.approx(-60.39317670223, abs=1e-7)
    assert float(payload["credit_curves_pnl"]["amount"]) == pytest.approx(credit, abs=0.01)
    assert float(payload["residual"]["amount"]) == pytest.approx(residual, abs=0.01)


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
