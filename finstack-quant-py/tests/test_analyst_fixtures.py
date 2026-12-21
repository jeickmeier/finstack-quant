"""Native end-to-end gates for the analyst curriculum's shared fixtures."""

from __future__ import annotations

from datetime import date, timedelta
from decimal import Decimal
import importlib
import json
import math
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import pandas as pd
import pytest

from finstack_quant.core.market_data import MarketContext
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
    summed = sum(Decimal(position["value_base"]["amount"]) for position in wire["position_values"].values())
    assert abs(summed - Decimal(wire["total_base_currency"]["amount"])) <= Decimal("0.01")
    eur = wire["position_values"]["EUR-GOVT"]
    assert Decimal(eur["value_base"]["amount"]) == pytest.approx(
        Decimal(eur["value_native"]["amount"]) * Decimal("1.08"), abs=Decimal("0.01")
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
    assert measures["cs01::ACME-HZD"] > 0
    assert market.to_json() == before


def test_cashflow_ladder_is_complete_and_reconciles_native_currency(fixtures: SimpleNamespace) -> None:
    cashflows = aggregate_full_cashflows(fixtures.book.build_book("common"), fixtures.book.build_market("common"))
    wire = json.loads(cashflows.to_json())
    assert not wire["issues"]
    assert set(wire["position_summaries"]) == set(fixtures.book.instruments("common"))
    for currency in ("USD", "EUR"):
        raw_sum = sum(
            Decimal(event["amount"]["amount"]) for event in wire["events"] if event["amount"]["currency"] == currency
        )
        ladder_sum = sum(amount for _, amount in cashflows.net_in_currency_by_date(currency))
        assert float(raw_sum) == pytest.approx(ladder_sum, abs=0.01)


def test_dated_flow_history_drives_native_performance(fixtures: SimpleNamespace) -> None:
    """Check native dated holdings, settlement events and trade quantities."""
    events = fixtures.history.history_events()
    start_date, end_date = fixtures.history.HISTORY_DATES[0], fixtures.history.HISTORY_DATES[-1]
    initial_market = fixtures.history.history_market(start_date)
    initial_book = fixtures.history.history_spec(start_date)
    initial_json = initial_book.to_json()
    assert value_portfolio(initial_book, initial_market, metrics=[]).total_value > 0
    initial_cashflows = json.loads(aggregate_full_cashflows(initial_book, initial_market).to_json())["events"]
    payment_dates = {
        date.fromisoformat(event["date"])
        for event in initial_cashflows
        if start_date < date.fromisoformat(event["date"]) <= end_date
    }
    timeline = sorted(
        payment_dates
        | set(fixtures.history.HISTORY_DATES[1:])
        | {date.fromisoformat(event["date"]) for event in events}
    )
    trade_units = {"2025-04-30": 1.5, "2025-09-15": 1.25}
    settled_positions = set()
    for when in timeline:
        market = fixtures.history.history_market(when)
        if when in payment_dates:
            # A book cannot be re-dated: the previous day's holdings are built dated today.
            held = fixtures.history.history_spec(when - timedelta(days=1), as_of=when)
            payments = json.loads(aggregate_full_cashflows(held, market).to_json())
            for payment in payments["events"]:
                if payment["date"] == when.isoformat():
                    assert payment["amount"]["currency"] in {"USD", "EUR"}
                    assert math.isfinite(float(payment["amount"]["amount"]))
                    settled_positions.add(payment["position_id"])
        book = fixtures.history.history_spec(when)
        valuation = value_portfolio(book, market, metrics=[])
        assert valuation.total_value > 0
        if when.isoformat() in trade_units:
            option = next(position for position in book.positions if position.instrument_id == "SPX-CALL")
            assert option.quantity == trade_units[when.isoformat()]
            assert "SPX-CALL" in json.loads(valuation.to_json())["position_values"]
    assert {"USD-CORP", "EUR-GOVT", "USD-CASH", "EUR-CASH", "ACME-CDS", "USD-PAYER-IRS"} <= settled_positions
    assert fixtures.history.history_spec(start_date).to_json() == initial_json


def test_history_flows_feed_dietz_linking_and_money_weighted_validation(fixtures: SimpleNamespace) -> None:
    """Independent USD marks on the curriculum dates keep the flow ledger out of the test."""
    grid = fixtures.history.HISTORY_DATES
    events = [event for event in fixtures.history.history_events() if event["type"] == "external_flow"]
    assert [(event["date"], event["amount"]) for event in events] == [
        ("2025-02-28", 250_000.0),
        ("2025-05-30", -100_000.0),
        ("2025-08-29", 150_000.0),
    ]
    # A separate 90-digit decimal worksheet uses weights 46/90, 47/92 and
    # 47/91. These explicit marks are controlled inputs, not market valuations.
    periods = [
        (1_000_000.0, 1_275_000.0, 0.5111111111111111, 0.022167487684729065),
        (1_275_000.0, 1_180_000.0, 0.5108695652173914, 0.004085257548845471),
        (1_180_000.0, 1_350_000.0, 0.5164835164835165, 0.015904920038451457),
    ]
    returns = []
    for index, (event, (start, end, _weight, expected)) in enumerate(zip(events, periods, strict=True)):
        result = twrr_modified_dietz({
            "start": grid[index],
            "end": grid[index + 1],
            "beginning_market_value": start,
            "ending_market_value": end,
            "cashflows": [{"date": event["date"], "amount": event["amount"]}],
        })
        assert result == pytest.approx(expected, abs=2e-17, rel=0)
        returns.append(result)
    linked = twrr_linked(returns, grid)
    assert linked.cumulative == pytest.approx(0.042667213330069786, abs=4e-17, rel=0)
    assert linked.annualised is None
    assert linked.terminal_loss is False
    benchmark = [period["benchmark_return"] for period in fixtures.history.performance_history()]
    assert twrr_linked(benchmark, grid).cumulative == pytest.approx(0.01803152, abs=2e-17, rel=0)
    # Investor cash signs and multiple changes are explicit in this ledger. Its
    # ACT/365F NPV has one root, 0.056841831604014801 (60-digit Python Decimal
    # scan of log1p(r) over [-20, 20], bisecting every sign change).
    rate = mwr_xirr([
        ("2025-01-15", -1_000_000.0),
        ("2025-02-28", -250_000.0),
        ("2025-05-30", 100_000.0),
        ("2025-08-29", -150_000.0),
        ("2025-10-15", 1_350_000.0),
    ])
    assert rate == pytest.approx(0.056841831604014801, abs=1e-10, rel=0)


def test_risk_panel_alignment_and_reproducibility(fixtures: SimpleNamespace) -> None:
    panel = fixtures.history.risk_panel()
    pd.testing.assert_frame_equal(panel, fixtures.history.risk_panel())
    assert panel.index.is_unique
    assert panel.index.is_monotonic_increasing
    assert len(panel) == 504
    assert not panel.isna().any().any()
    assets = panel[list(fixtures.history.ASSET_COLUMNS)].to_numpy()
    assert np.allclose(panel["portfolio"], assets @ np.array([0.2, 0.35, 0.35, 0.1]))
    assert np.linalg.eigvalsh(np.cov(assets, rowvar=False)).min() > 0
    assert panel["portfolio"].corr(panel["benchmark"]) > 0.9


def test_borrower_forecasts_and_three_statement_reconciliation(fixtures: SimpleNamespace) -> None:
    model = fixtures.borrower.borrower_model()
    before = model.to_json()
    result = Evaluator().evaluate(model)
    for period in fixtures.borrower.PERIODS:
        assert abs(result.get("balance_check", period)) < 1e-6
        assert result.get("cash_end", period) > 0
        assert result.get("net_leverage", period) > 0
        assert math.isfinite(result.get("dscr", period))
    assert result.get("revenue", "2025Q1") == pytest.approx(24_000_000 * 1.02)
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
    assert prior_result.get("revenue", "2024Q4") == pytest.approx(23_000_000 * 1.01)
    assert current_result.get("revenue", "2024Q4") == 24_000_000
    assert prior_result.get("revenue", "2024Q3") == current_result.get("revenue", "2024Q3")
    data = fixtures.borrower.borrower_data()
    loan = fixtures.book.instruments("common")["BORROWER-TL"]
    assert data["loan"]["holding_notional"] == loan.notional_limit.amount
    assert data["loan"]["spread_bp"] == float(loan.rate["floating"]["spread_bp"])
    assert data["loan"]["holding_notional"] / data["loan"]["facility_notional"] == data["loan"]["holding_fraction"]
    assert data["credit"]["measure"] == "physical"
    assert data["credit"]["base"]["pd"] < data["credit"]["downside"]["pd"] < data["credit"]["severe"]["pd"]
    data["loan"]["holding_notional"] = 0.0
    assert fixtures.borrower.borrower_data()["loan"]["holding_notional"] > 0
