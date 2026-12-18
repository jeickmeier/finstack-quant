"""Native end-to-end gates for the analyst curriculum's shared fixtures."""

from __future__ import annotations

from datetime import date
from decimal import Decimal
import importlib
import json
import math
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pandas as pd
import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.math import linalg, stats
from finstack_quant.portfolio import (
    Portfolio,
    Position,
    aggregate_full_cashflows,
    aggregate_metrics,
    mwr_xirr,
    twrr_linked,
    twrr_modified_dietz,
    value_portfolio,
)
from finstack_quant.statements import Evaluator

# The worksheet sources, conventions and accuracy budget are in the fixture.
REFERENCE = json.loads((Path(__file__).parent / "data" / "analyst_references.json").read_text())


@pytest.fixture(scope="module")
def fixtures() -> SimpleNamespace:
    with pytest.MonkeyPatch.context() as patch:
        patch.syspath_prepend(str(Path(__file__).parents[1] / "examples" / "notebooks"))
        return SimpleNamespace(
            book=importlib.import_module("_shared.analyst_book"),
            history=importlib.import_module("_shared.analyst_history"),
            borrower=importlib.import_module("_shared.borrower_model"),
        )


def test_cumulative_stages_preserve_previous_snapshots(fixtures: SimpleNamespace) -> None:
    previous: dict[str, str] = {}
    for stage, count in zip(fixtures.book.STAGES, (4, 5, 6, 7, 8), strict=True):
        definitions = {iid: contract.to_json() for iid, contract in fixtures.book.instruments(stage).items()}
        assert len(fixtures.book.build_book(stage)) == len(definitions) == count
        assert all(definitions[key] == value for key, value in previous.items())
        previous = definitions
    assert "BORROWER-TL" not in fixtures.book.instruments("base")


@pytest.mark.parametrize("stage", ["base", "common"])
def test_strict_mixed_book_risk_and_currency_reconciliation(fixtures: SimpleNamespace, stage: str) -> None:
    market = fixtures.book.build_market(stage)
    book = fixtures.book.build_book(stage)
    result = value_portfolio(book, market, strict_risk=True, metrics=list(fixtures.book.RISK_METRICS))
    wire = json.loads(result.to_json())
    assert not wire.get("degraded_positions", [])
    for iid, expected in fixtures.book.expected_metrics(stage).items():
        position = wire["position_values"][iid]
        assert position["risk_metrics_complete"]
        assert not position.get("risk_error")
        measures = position["valuation_result"]["measures"]
        assert all(math.isfinite(value) for value in measures.values())
        for family in expected:
            assert any(key == family or key.startswith(f"{family}::") for key in measures), (iid, family)
    assert not any(
        key.startswith("cs01") for key in wire["position_values"]["USD-CASH"]["valuation_result"]["measures"]
    )
    for iid in ("USD-CORP", "EUR-GOVT"):
        bond_measures = wire["position_values"][iid]["valuation_result"]["measures"]
        assert not any(key.split("::", 1)[0] == "bucketed_cs01" for key in bond_measures)
    expected = REFERENCE["positions"]["2025-01-15"].copy()
    total = REFERENCE["totals"]["2025-01-15"]
    if stage == "common":
        expected["BORROWER-TL"] = REFERENCE["base_native"]["BORROWER-TL"]
        total = REFERENCE["common_total"]
    _assert_valuation(wire, expected, total)
    for iid, position in wire["position_values"].items():
        assert Decimal(position["value_native"]["amount"]) == pytest.approx(
            Decimal(str(REFERENCE["base_native"][iid])), abs=Decimal("0.01")
        )
    metrics = aggregate_metrics(result)
    assert not metrics.skipped_metrics
    assert not metrics.degraded_positions
    assert "cs01::ACME-HZD" in metrics.aggregated
    assert any(key.startswith("bucketed_dv01::EUR-OIS::") for key in metrics.aggregated)
    assert any(key.startswith("pv01::USD-SOFR-3M") for key in metrics.aggregated)


def test_calibration_replay_survives_market_serialization(fixtures: SimpleNamespace) -> None:
    market = fixtures.book.build_market("base")
    before = market.to_json()
    restored = MarketContext.from_json(before)
    contract = fixtures.book.instruments("base")["ACME-CDS"]
    cds = (
        Portfolio
        .builder("ANALYST-BASE", "USD", fixtures.book.AS_OF)
        .entity("FUND")
        .position(Position("ACME-CDS", contract, 1.0, entity_id="FUND"))
        .build()
    )
    first = value_portfolio(cds, market, strict_risk=True, metrics=["cs01", "bucketed_cs01"])
    second = value_portfolio(cds, restored, strict_risk=True, metrics=["cs01", "bucketed_cs01"])
    measures = json.loads(first.to_json())["position_values"]["ACME-CDS"]["valuation_result"]["measures"]
    replayed = json.loads(second.to_json())["position_values"]["ACME-CDS"]["valuation_result"]["measures"]
    assert measures == replayed
    # Independent central one-basis-point rebootstrap of all five par spreads.
    assert measures["cs01::ACME-HZD"] == pytest.approx(418.8803468421456, abs=1e-6)
    assert market.to_json() == before


def test_cashflow_ladder_is_complete_and_reconciles_native_currency(fixtures: SimpleNamespace) -> None:
    cashflows = aggregate_full_cashflows(fixtures.book.build_book("common"), fixtures.book.build_market("common"))
    wire = json.loads(cashflows.to_json())
    assert not wire["issues"]
    assert set(wire["position_summaries"]) == set(fixtures.book.instruments("common"))
    _assert_payments(wire["events"], REFERENCE["contracts"])
    for currency, expected in REFERENCE["net"].items():
        ladder = cashflows.net_in_currency_by_date(currency)
        for (day, amount), (expected_day, net) in zip(ladder, expected.items(), strict=True):
            assert day == expected_day
            assert amount == pytest.approx(net, abs=0.01)


def _assert_payments(events: list[dict[str, Any]], expected: list[list[Any]]) -> None:
    rows = sorted(events, key=lambda row: (row["date"], row["position_id"], row["kind"]))
    for row, (day, iid, kind, amount) in zip(rows, expected, strict=True):
        assert (row["date"], row["position_id"], row["kind"]) == (day, iid, kind)
        assert row["amount"]["currency"] == ("EUR" if iid in {"EUR-CASH", "EUR-GOVT"} else "USD")
        assert Decimal(row["amount"]["amount"]) == pytest.approx(Decimal(str(amount)), abs=Decimal("0.01"))


def _assert_valuation(wire: dict[str, Any], expected: dict[str, float], total: float) -> None:
    assert wire["total_base_currency"]["currency"] == "USD"
    assert Decimal(wire["total_base_currency"]["amount"]) == pytest.approx(Decimal(str(total)), abs=Decimal("0.01"))
    assert wire["position_values"].keys() == expected.keys()
    for iid, value in expected.items():
        position = wire["position_values"][iid]["value_base"]
        assert position["currency"] == "USD"
        assert Decimal(position["amount"]) == pytest.approx(Decimal(str(value)), abs=Decimal("0.01"))


def test_dated_holdings_and_contractual_payments(fixtures: SimpleNamespace) -> None:
    history = fixtures.history
    assert history.history_events() == REFERENCE["events"]
    for day, positions in REFERENCE["positions"].items():
        when = date.fromisoformat(day)
        market = history.history_market(when)
        book = history.history_spec(when)
        before = book.to_json()
        result = value_portfolio(book, market, metrics=[])
        _assert_valuation(json.loads(result.to_json()), positions, REFERENCE["totals"][day])
        assert book.to_json() == before
        assert history.history_spec(when).to_json() == before
    for day, payments in REFERENCE["payments"].items():
        when = date.fromisoformat(day)
        held = history.history_spec(date.fromisoformat(payments["previous"]), as_of=when)
        ledger = aggregate_full_cashflows(held, history.history_market(when))
        wire = json.loads(ledger.to_json())
        assert not wire["issues"]
        _assert_payments([row for row in wire["events"] if row["date"] == day], payments["events"])


def test_dated_flow_history_drives_native_performance(fixtures: SimpleNamespace) -> None:
    """Check native performance APIs with independently settled historical cash and trades."""
    history = fixtures.history.performance_history()
    periods = REFERENCE["periods"]
    for window, period in zip(history, periods, strict=True):
        assert window["start"] == period["start"]
        assert window["end"] == period["end"]
        assert twrr_modified_dietz(period["inputs"]) == pytest.approx(period["dietz"], abs=1e-12)
    result = twrr_linked([period["linked"] for period in periods], REFERENCE["years"])
    assert result.num_periods == 3
    assert result.cumulative == pytest.approx(REFERENCE["cumulative"], abs=1e-12)
    assert result.annualised == pytest.approx(REFERENCE["cumulative"], abs=1e-12)
    # The May withdrawal followed by the August contribution adds two sign changes.
    with pytest.raises(ValueError, match="exactly one sign change"):
        mwr_xirr(REFERENCE["investor"])


def test_risk_panel_alignment_and_reproducibility(fixtures: SimpleNamespace) -> None:
    panel = fixtures.history.risk_panel()
    pd.testing.assert_frame_equal(panel, fixtures.history.risk_panel())
    assert panel.index.is_unique
    assert panel.index.is_monotonic_increasing
    assert len(panel) == 504
    assert not panel.isna().any().any()
    expected = REFERENCE["panel"]
    assert panel["portfolio"].to_numpy() == pytest.approx(expected["portfolio"], abs=1e-15)
    assets = fixtures.history.ASSET_COLUMNS
    covariance = [[stats.covariance(panel[a].to_numpy(), panel[b].to_numpy()) for b in assets] for a in assets]
    for row, reference in zip(covariance, expected["covariance"], strict=True):
        assert row == pytest.approx(reference, abs=1e-18)
    values, _ = linalg.symmetric_eigen(covariance)
    assert sorted(values) == pytest.approx(expected["eigenvalues"], abs=1e-17)
    correlation = stats.correlation(panel["portfolio"].to_numpy(), panel["benchmark"].to_numpy())
    assert correlation == pytest.approx(expected["correlation"], abs=1e-14)


def test_borrower_forecasts_and_three_statement_reconciliation(fixtures: SimpleNamespace) -> None:
    model = fixtures.borrower.borrower_model()
    before = model.to_json()
    result = Evaluator().evaluate(model)
    for period in fixtures.borrower.PERIODS:
        assert abs(result.get("balance_check", period)) < 1e-6
        assert result.get("cash_end", period) > 0
        assert result.get("net_leverage", period) > 0
        assert math.isfinite(result.get("dscr", period))
    assert result.get("revenue", "2025Q1") == pytest.approx(24_480_000)
    assert result.get("debt_end", "2024Q4") == 100_000_000
    assert result.get("debt_end", "2025Q4") == 90_000_000
    assert result.get("debt_begin", "2025Q1") == 100_000_000
    assert result.get("cash_interest", "2025Q1") == 1_875_000
    assert model.to_json() == before
    assert fixtures.borrower.borrower_model().to_json() == before


def test_borrower_vintages_exclude_future_actuals_and_preserve_loan_units(fixtures: SimpleNamespace) -> None:
    prior = fixtures.borrower.borrower_vintage("2024Q3")
    current = fixtures.borrower.borrower_vintage("2024Q4")
    prior_wire = json.loads(prior.to_json())
    assert "2024Q4" not in prior_wire["nodes"]["revenue"]["values"]
    assert not prior_wire["periods"]["periods"][3]["is_actual"]
    evaluator = Evaluator()
    prior_result, current_result = evaluator.evaluate(prior), evaluator.evaluate(current)
    assert prior_result.get("revenue", "2024Q4") == pytest.approx(23_230_000)
    assert current_result.get("revenue", "2024Q4") == 24_000_000
    assert prior_result.get("revenue", "2024Q3") == current_result.get("revenue", "2024Q3") == 23_000_000
    data = fixtures.borrower.borrower_data()
    loan = fixtures.book.instruments("common")["BORROWER-TL"]
    assert data["loan"]["holding_notional"] == loan.notional_limit.amount == 1_000_000
    assert data["loan"]["spread_bp"] == float(loan.rate["floating"]["spread_bp"]) == 250
    assert data["loan"]["facility_notional"] == 100_000_000
    assert data["loan"]["holding_fraction"] == 0.01
    assert data["credit"]["measure"] == "physical"
    assert data["credit"]["base"]["pd"] < data["credit"]["downside"]["pd"] < data["credit"]["severe"]["pd"]
    data["loan"]["holding_notional"] = 0.0
    assert fixtures.borrower.borrower_data()["loan"]["holding_notional"] > 0
