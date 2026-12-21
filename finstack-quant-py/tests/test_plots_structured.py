"""Structured-credit panels retain native scenario cells, coverage gaps and payment records."""

from __future__ import annotations

import json
from typing import Literal

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.container import BarContainer
from matplotlib.dates import date2num
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.reporting import plots
from finstack_quant.valuations.instruments import (
    AssetPool,
    PoolAsset,
    ScenarioTable,
    SimulationDiagnostics,
    SimulationRun,
    StructuredCredit,
    pool_report,
    tranche_scenario_table,
)


@pytest.fixture
def deal() -> StructuredCredit:
    return (
        StructuredCredit
        .example()
        .to_builder()
        .coverage_triggers([{"id": "OC_A", "tranche_id": "CLONOTES-A", "kind": "oc", "trigger_level": 1.2}])
        .build()
    )


@pytest.fixture
def market(deal: StructuredCredit) -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))


@pytest.fixture
def run(deal: StructuredCredit, market: MarketContext) -> SimulationRun:
    return deal.run_simulation(market, deal.closing_date)


def test_concentration_truncation_keeps_full_pool_percentage_points() -> None:
    assets = [
        PoolAsset(
            id=f"Loan-{i}",
            asset_type={"type": "first_lien_loan"},
            balance=Money(balance, "USD"),
            rate=0.05,
            maturity="2030-01-01",
            day_count="act_360",
            industry=industry,
        )
        for i, (balance, industry) in enumerate([(15, "Retail"), (45, "Retail"), (30, None), (10, "Tech")])
    ]
    report = pool_report(AssetPool("POOL", "abs", "USD").with_assets([*assets]), "2025-01-01")
    ax = plots.pool_concentration(report, top=2, ax=Figure().subplots())
    bars = ax.containers[0]
    assert isinstance(bars, BarContainer)
    assert [p.get_width() for p in bars.patches] == [60, 30]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["Retail", "Unassigned"]
    formatter = ax.xaxis.get_major_formatter()
    assert isinstance(formatter, PercentFormatter)
    assert formatter.xmax == 100
    with pytest.raises(ValueError, match="positive"):
        plots.pool_concentration(report, top=0, ax=ax)


def test_pool_factor_overlays_and_credit_support_are_native_decimals(run: SimulationRun) -> None:
    figure = Figure()
    left, right = figure.subplots(1, 2)
    periods = run.diagnostics.periods
    left.set_title("Collateral")
    assert plots.pool_factor(run.diagnostics, label="Base", ax=left) is left
    plots.pool_factor(run.diagnostics, label="Comparison", ax=left)
    assert left.get_title() == "Collateral"
    assert left.get_legend_handles_labels()[1] == ["Base", "Comparison"]
    np.testing.assert_array_equal(left.lines[0].get_ydata(), [row["pool_factor"] for row in periods])
    np.testing.assert_array_equal(
        left.lines[0].get_xdata(), np.asarray([p["payment_date"] for p in periods], dtype="datetime64[D]")
    )
    plots.credit_enhancement(run.diagnostics, tranche_id="CLONOTES-A", ax=right)
    expected = [period["credit_enhancement"][0]["credit_enhancement"] for period in periods]
    assert expected[0] < 0
    np.testing.assert_array_equal(right.lines[-1].get_ydata(), expected)
    assert isinstance(right.yaxis.get_major_formatter(), PercentFormatter)
    FigureCanvasAgg(figure).draw()


def test_coverage_distinguishes_retired_claims_and_missing_tests(run: SimulationRun) -> None:
    payload = json.loads(run.diagnostics.to_json())
    payload["periods"][1]["coverage_tests"][0].update(ratio=None, cushion=None, passing=True)
    payload["periods"][2]["coverage_tests"] = []
    diagnostics = SimulationDiagnostics.from_json(json.dumps(payload))
    ax = plots.coverage_cushion(diagnostics, test_id="OC_A", ax=Figure().subplots())
    values = np.asarray(ax.lines[-1].get_ydata())
    assert values[0] == run.diagnostics.periods[0]["coverage_tests"][0]["cushion"] < 0
    assert np.isnan(values[1:3]).all()
    assert ax.get_legend_handles_labels()[1] == ["OC_A"]
    empty = Figure().subplots()
    with pytest.raises(ValueError, match="test_id"):
        plots.coverage_cushion(diagnostics, test_id="wrong", ax=empty)
    with pytest.raises(ValueError, match="tranche_id"):
        plots.credit_enhancement(diagnostics, tranche_id="wrong", ax=empty)
    assert not empty.has_data()
    assert not empty.get_title()


def test_waterfall_displays_diversion_once_and_separate_engine_total(run: SimulationRun) -> None:
    flow = run.diagnostics.periods[0]["waterfall"]
    assert flow["had_diversions"]
    ax = plots.payment_waterfall(run.diagnostics, ax=Figure().subplots())
    assert ax.get_ylabel() == "Cash (USD m)"
    assert [t.get_text() for t in ax.get_xticklabels()] == [
        "Available",
        *(name for name, _ in flow["tier_allocations"]),
        "Remaining",
    ]
    bars = ax.containers[0]
    assert isinstance(bars, BarContainer)
    assert bars.patches[0].get_height() == float(flow["total_available"]["amount"])
    assert [p.get_height() for p in bars.patches[1:-1]] == [-float(v["amount"]) for _, v in flow["tier_allocations"]]
    assert bars.patches[-1].get_height() == float(flow["remaining_cash"]["amount"])
    assert bars.patches[-1].get_y() == 0
    with pytest.raises(ValueError, match="period"):
        plots.payment_waterfall(run.diagnostics, period=-1, ax=ax)
    payload = json.loads(run.diagnostics.to_json())
    payload["periods"][0]["waterfall"]["tier_allocations"][0][1]["currency"] = "CAD"
    with pytest.raises(ValueError, match="currency"):
        plots.payment_waterfall(SimulationDiagnostics.from_json(json.dumps(payload)), ax=ax)


def test_waterfall_reconciles_reinvested_cash_to_retained_principal(
    deal: StructuredCredit, market: MarketContext
) -> None:
    trigger = {"id": "OC_A", "tranche_id": "CLONOTES-A", "kind": "oc", "trigger_level": 1.2, "action": "reinvest"}
    reinvest = deal.to_builder().coverage_triggers([trigger]).build()
    diagnostics = reinvest.run_simulation(market, deal.closing_date).diagnostics
    flow = diagnostics.periods[0]["waterfall"]
    (transfer,) = flow["diverted_amounts"]
    assert transfer["target_tranche"] == "principal_account"
    retained = float(transfer["amount"]["amount"])
    assert retained > 0

    ax = plots.payment_waterfall(diagnostics, ax=Figure().subplots())
    assert ax.get_xticklabels()[-2].get_text() == "Retained principal"
    bars = ax.containers[0]
    assert isinstance(bars, BarContainer)
    transfer_bar, total_bar = bars.patches[-2:]
    assert transfer_bar.get_height() == pytest.approx(retained)
    assert transfer_bar.get_y() + transfer_bar.get_height() == pytest.approx(total_bar.get_height())
    assert total_bar.get_height() == float(flow["remaining_cash"]["amount"])


def test_tranche_cashflows_keep_actual_dates_and_paid_components(run: SimulationRun) -> None:
    flows = run.tranches["CLONOTES-A"]
    table = flows.to_arrow().to_dict()
    ax = plots.tranche_cashflows(flows, ax=Figure().subplots())
    assert "USD" in ax.get_ylabel()
    assert not isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    interest, principal = ax.containers
    assert isinstance(interest, BarContainer)
    assert isinstance(principal, BarContainer)
    np.testing.assert_array_equal(interest.datavalues, table["interest"])
    np.testing.assert_allclose([p.get_height() for p in principal.patches], table["principal"], rtol=1e-13)
    np.testing.assert_allclose(
        [p.get_x() + p.get_width() / 2 for p in principal.patches],
        date2num(np.asarray(table["date"], dtype="datetime64[D]")),
    )
    np.testing.assert_allclose([p.get_y() for p in principal.patches], table["interest"])


@pytest.mark.parametrize("metric", ["price", "wal", "writedown"])
def test_tranche_scenario_grid_uses_selected_severity_and_coordinates(
    deal: StructuredCredit, market: MarketContext, metric: Literal["price", "wal", "writedown"]
) -> None:
    cprs, cdrs = [0.04, 0.12, 0.2], [0.01, 0.03]
    table = tranche_scenario_table(
        deal,
        "CLONOTES-A",
        market,
        deal.closing_date,
        {"cprs": cprs, "cdrs": cdrs, "severities": [0.3, 0.6]},
    )
    expected = {(c["cdr"], c["cpr"]): c[metric] for c in table.cells if c["severity"] == 0.6}
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="severity"):
        plots.tranche_scenarios(table, ax=ax)
    payload = json.loads(table.to_json())
    payload["cells"].append(payload["cells"][0])
    with pytest.raises(ValueError, match="exactly one"):
        plots.tranche_scenarios(ScenarioTable.from_json(json.dumps(payload)), severity=0.3, ax=ax)
    assert not ax.has_data()
    plots.tranche_scenarios(table, severity=0.6, metric=metric, ax=ax)
    np.testing.assert_array_equal(ax.images[0].get_array(), [[expected[d, p] for p in cprs] for d in cdrs])
    assert [t.get_text() for t in ax.get_xticklabels()] == ["4%", "12%", "20%"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["1%", "3%"]
    if metric == "writedown":
        # Whole currency units with thousands separators, never scientific notation.
        assert [t.get_text() for t in ax.texts] == [f"{expected[d, p]:,.0f}" for d in cdrs for p in cprs]
