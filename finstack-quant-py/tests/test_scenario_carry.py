"""One failed slot and two equal contracts with distinct inventory occurrences."""

import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.scenarios import ApplicationReport, ScenarioSpec, apply_scenario


def test_carry_keeps_occurrences_and_reports_only_admitted_native_amounts() -> None:
    case = json.loads(
        (Path(__file__).resolve().parents[2] / "finstack-quant/scenarios/tests/data/roll_inventory.json").read_text()
    )
    result = apply_scenario(
        ScenarioSpec.from_json(json.dumps(case["scenario"])),
        MarketContext.from_json(json.dumps(case["market"])),
        case["as_of"],
        instruments=[case["deposit"], case["unpriced"], case["deposit"]],
    )
    roll = result.report.time_roll
    assert roll is not None
    coverage = roll["coverage"]
    assert coverage["status"] == "incomplete"
    assert (coverage["requested"], coverage["successful"], coverage["failed"]) == (3, 2, 1)
    first, failed, last = coverage["rows"]
    assert (first["slot"], failed["slot"], last["slot"]) == (0, 1, 2)
    assert first["instrument_id"] == last["instrument_id"] == "DEP-A"
    assert failed["instrument_id"] == "DEP-B"
    assert failed["failure"] == "opening_price"
    assert failed["carry"] == {}
    assert first["cash"] == {"USD": {"currency": "USD", "amount": "-100000"}}
    # Decimal D(n)=0.96^(n/365). USD 101137.50 at 93 days vs 86 days after the roll.
    # Draw is still in opening PV. 1e-8 USD covers discounting and six-figure cancellation.
    assert abs(float(first["opening"]["amount"]) - 113.36415558389296) < 1e-8
    assert abs(float(last["closing"]["amount"]) - 100169.38912060982) < 1e-8
    assert list(roll["total_carry"]) == ["USD"]
    assert abs(float(roll["total_carry"]["USD"]["amount"]) - 112.04993005183884) < 1e-8
    assert result.report.warning_count == 1
    wire = json.loads(result.report.to_json())
    wire["warnings"][0]["reason"] = "another failure"
    with pytest.raises(ValueError, match="action evidence"):
        ApplicationReport.from_json(json.dumps(wire))
