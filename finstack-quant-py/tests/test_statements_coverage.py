"""The coverage report of a model built from mapped source rows.

Mirrors ``finstack-quant-wasm/tests/facade/statements_coverage.test.mjs``.
Both read the fixture the Rust tests use,
``finstack-quant/statements/tests/data/source/three_statements.md`` and its
mapping, and check the same statuses.
"""

from __future__ import annotations

from pathlib import Path
import pickle

import pytest

from finstack_quant import statements as s

FIXTURES = Path(__file__).resolve().parents[2] / "finstack-quant/statements/tests/data/source"
DOCUMENT = (FIXTURES / "three_statements.md").read_text(encoding="utf-8")
MAPPING = (FIXTURES / "three_statements.mapping.json").read_text(encoding="utf-8")


def imported() -> s.ModelBuilder:
    b = s.ModelBuilder("borrower")
    b.periods("2024Q1..2025Q4", "2025Q2")
    b.taxonomy(s.Taxonomy.load("corporate"))
    b.import_mapped(s.SourceTable.from_markdown(DOCUMENT), s.SourceMapping.from_json(MAPPING))
    return b


def by_id(entries: list[dict[str, object]]) -> dict[object, dict[str, object]]:
    return {entry["id"]: entry for entry in entries}


def test_items_say_where_their_figures_come_from() -> None:
    report = imported().coverage(s.Registry.with_builtins())
    assert report.taxonomy == "corporate"
    items = by_id(report.items)
    assert len(items) == 47

    gross_profit = items["gross_profit"]
    assert gross_profit["status"] == "reported"
    assert gross_profit["rows"] == [
        {"node": "src.income.gross_profit", "section": "income", "label": "Gross profit", "row": 3}
    ]
    assert gross_profit["reported_periods"] == ["2024Q2", "2025Q2"]
    assert gross_profit["derivation"] == "revenue - cogs"
    assert gross_profit["derived_periods"] == ["2024Q1", "2024Q3", "2024Q4", "2025Q1", "2025Q3", "2025Q4"]

    assert items["ebit"]["status"] == "derived"
    # Reported year to date only: the item resolves and holds nothing.
    assert items["cfo"]["status"] == "no_data"
    assert items["cfo"]["cumulative"] == ["src.cash_flow.net_cash_provided_by_operating_activities.ytd"]
    assert items["free_cash_flow"]["status"] == "no_data"
    assert items["working_capital"] == {
        "id": "working_capital",
        "name": "Working capital",
        "status": "missing",
        "needs": ["current_liabilities"],
    }
    assert items["cash_interest"]["blocks"] == ["fin.ebitda_less_capex_coverage", "fin.cash_interest_coverage"]
    assert report.unmapped[0] == {"node": "src.income.other_2", "section": "income", "label": "Other", "row": 10}
    assert report.findings == []


def test_metrics_are_available_blocked_or_without_data() -> None:
    registry = s.Registry.with_builtins()
    builder = imported()
    report = builder.coverage(registry)
    metrics = by_id(report.metrics)
    statuses = [metric["status"] for metric in report.metrics]
    assert (statuses.count("available"), statuses.count("no_data"), statuses.count("blocked")) == (19, 3, 6)

    assert metrics["fin.fixed_charge_coverage"]["missing"] == [
        {"id": "cash_taxes"},
        {"id": "scheduled_cash_interest_due"},
        {"id": "scheduled_principal_due"},
    ]
    assert metrics["fin.fcf_to_debt"] == {
        "id": "fin.fcf_to_debt",
        "name": "FCF to Debt",
        "status": "no_data",
        "no_data": ["cfo", "capex"],
    }

    # The report agrees with the model that is built and evaluated.
    model = builder.add_available_metrics(registry).build()
    result = s.Evaluator().evaluate(model)
    node_ids = set(model.node_ids())
    for metric in report.metrics:
        assert (metric["id"] in node_ids) == (metric["status"] != "blocked"), metric["id"]
        if metric["status"] == "no_data":
            assert all(result.get(str(metric["id"]), period) is None for period in ("2024Q2", "2025Q2"))
    assert result.get("fin.gross_margin", "2025Q2") == pytest.approx(0.43846153846153846)


def test_the_report_answers_when_the_build_would_fail() -> None:
    registry = s.Registry.with_builtins()
    builder = s.ModelBuilder("borrower").periods("2025Q1..Q2")
    builder.taxonomy(s.Taxonomy.load("corporate"))
    builder.value("revenue", [("2025Q1", 100.0)])
    builder.add_metric_from_registry("fin.gross_margin", registry)
    report = builder.coverage(registry)
    assert by_id(report.metrics)["fin.gross_margin"]["missing"] == [{"id": "gross_profit", "needs": ["cogs"]}]
    assert "fin.gross_margin" in by_id(report.items)["cogs"]["blocks"]
    with pytest.raises(ValueError, match=r"metric 'fin\.gross_margin' is missing 'gross_profit'"):
        builder.build()


def test_the_report_gives_tables_and_round_trips() -> None:
    report = imported().coverage(s.Registry.with_builtins())
    items = report.to_items_table().to_polars()
    assert items.columns == [
        "item",
        "name",
        "status",
        "rows",
        "reported_periods",
        "derivation",
        "derived_periods",
        "cumulative",
        "needs",
        "blocks",
    ]
    assert items.height == 47
    row = items.filter(items["item"] == "gross_profit").row(0, named=True)
    assert row["reported_periods"] == "2024Q2, 2025Q2"
    assert row["needs"] is None

    metrics = report.to_metrics_table().to_pandas()
    assert list(metrics.columns) == ["metric", "name", "status", "missing", "needs", "no_data"]
    assert metrics.loc[metrics["metric"] == "fin.fcf_to_debt", "no_data"].item() == "cfo, capex"
    unmapped = report.to_unmapped_table().to_polars()
    assert unmapped.columns == ["node", "section", "label", "row"]
    assert unmapped.height == len(report.unmapped)
    assert report.to_findings_table().to_polars().columns == ["code", "item", "rows", "message"]

    assert s.MappingReport.from_json(report.to_json()) == report
    assert pickle.loads(pickle.dumps(report)) == report  # noqa: S301
    assert repr(report).startswith("MappingReport(items=47, missing=")
