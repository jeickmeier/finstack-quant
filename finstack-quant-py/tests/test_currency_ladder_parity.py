"""Cross-host fixture for ``InstrumentCashflowEnvelope.calendar_year_ladder_by_currency``.

The WASM twin is ``finstack-quant-wasm/tests/facade/currency_ladder_parity.test.mjs``:
both hosts read the same pinned envelope and compare to the same ladders.
The EUR legs carry native PVs of 9 and 80 in separate years. The single
USD coupon has a native PV of 18. The booked reporting PVs differ so that
accidentally using them in the native ladder would fail this comparison.
"""

from __future__ import annotations

import json
from pathlib import Path

from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope

FIXTURE = Path(__file__).parent / "fixtures" / "currency_ladder.json"


def test_ladders_match_the_records_pinned_for_both_hosts() -> None:
    fixture = json.loads(FIXTURE.read_text())
    envelope = InstrumentCashflowEnvelope.from_json(json.dumps(fixture["envelope"]))
    actual = envelope.calendar_year_ladder_by_currency()
    assert actual == fixture["ladders"]
    assert [ladder["currency"] for ladder in actual] == ["EUR", "USD"]


def test_period_pv_preserves_admitted_native_money() -> None:
    from finstack_quant.core.dates import build_periods

    fixture = json.loads(FIXTURE.read_text())
    envelope = InstrumentCashflowEnvelope.from_json(json.dumps(fixture["envelope"]))
    by_period = envelope.native_pv_by_period(build_periods("2026Q1..Q4").periods)
    assert by_period["2026Q1"]["EUR"].amount == 9.0
    assert by_period["2026Q2"]["USD"].amount == 18.0
