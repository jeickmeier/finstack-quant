"""Cross-host fixture for term-loan outputs bound through both hosts.

The WASM twin is ``finstack-quant-wasm/tests/facade/term_loan_cross_host.test.mjs``:
both hosts price the shared example term loan on the shared market and compare
to the same pinned values.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import instrument_cashflows, price_instrument

ROOT = Path(__file__).parents[2]
INSTRUMENT = json.loads((ROOT / "finstack-quant/valuations/tests/instruments/json_examples/term_loan.json").read_text())
PINNED = json.loads((Path(__file__).parent / "fixtures" / "term_loan_cross_host.json").read_text())
MARKET = MarketContext.from_json(json.dumps(PINNED["market"]))


def test_oid_eir_rate_matches_the_value_pinned_for_both_hosts() -> None:
    result = price_instrument(
        INSTRUMENT,
        MARKET,
        PINNED["as_of"],
        PINNED["model"],
        ["oid_eir_rate"],
    )
    assert result.get_metric("oid_eir_rate") == pytest.approx(PINNED["oid_eir_rate"], rel=1e-12)


def test_cashflow_balances_match_the_values_pinned_for_both_hosts() -> None:
    envelope = instrument_cashflows(
        INSTRUMENT,
        MARKET,
        PINNED["as_of"],
        PINNED["model"],
    )
    # Quarterly repayments of 2.5% of the remaining face, then final redemption.
    assert envelope.opening == {
        "opening_date": "2024-01-01",
        "balance": {"amount": "0", "currency": "USD"},
        "through_date": "2029-01-01",
    }
    rows = [
        row
        for row in envelope.flows
        if row.get("principal_delta") is not None and float(row["principal_delta"]["amount"]) < 0
    ]
    assert len(rows) == len(PINNED["closing_principal"])
    # The residual after the last installment is the redemption cash.
    # Both movements share one economic close under CASHFLOWS-012.
    installment, redemption = rows[-2:]
    assert installment["kind"] == "amortization"
    assert redemption["kind"] == "notional"
    assert installment["principal_date"] == redemption["principal_date"] == "2029-01-01"
    assert float(redemption["native_amount"]["amount"]) == pytest.approx(
        PINNED["terminal_redemption"], rel=1e-12, abs=1e-6
    )
    for row, closing in zip(rows, PINNED["closing_principal"], strict=True):
        assert row["closing_outstanding"]["currency"] == "USD"
        assert float(row["closing_outstanding"]["amount"]) == pytest.approx(closing, rel=1e-12, abs=1e-6)
        assert row.get("beginning_balance") is None
        assert row.get("ending_balance") is None
