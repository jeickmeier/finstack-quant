"""A parsed markdown document imported through a source mapping.

Mirrors ``finstack-quant-wasm/tests/facade/statements_source_markdown.test.mjs``.
Both read the fixture the Rust tests use,
``finstack-quant/statements/tests/data/source/three_statements.md`` and its
mapping, and check the same hand-computed figures.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant import statements as s

FIXTURES = Path(__file__).resolve().parents[2] / "finstack-quant/statements/tests/data/source"
DOCUMENT = (FIXTURES / "three_statements.md").read_text(encoding="utf-8")
MAPPING = (FIXTURES / "three_statements.mapping.json").read_text(encoding="utf-8")


def builder() -> s.ModelBuilder:
    b = s.ModelBuilder("borrower")
    b.periods("2024Q1..2025Q4", "2025Q2")
    b.taxonomy(s.Taxonomy.load("corporate"))
    return b


def test_markdown_tables_are_read_as_text_under_their_headings() -> None:
    table = s.SourceTable.from_markdown(DOCUMENT)
    assert [section["id"] for section in table.sections] == [
        "Condensed Consolidated Statements of Operations",
        "Condensed Consolidated Balance Sheets",
        "Condensed Consolidated Statements of Cash Flows",
        "Key metrics",
    ]
    income = table.sections[0]
    assert income["headers"] == ["Q2 2025", "Q2 2024", "% change", "6M 2025", "LTM Jun-25"]
    assert income["rows"][0] == {"label": "Revenue¹", "cells": ["$ 1,300", "$ 1,150", "13.0%", "$ 2,500", "$ 4,900"]}
    assert income["rows"][3] == {"label": "Operating expenses:", "cells": [None] * 5}
    assert s.SourceTable.from_json(table.to_json()).to_json() == table.to_json()

    with pytest.raises(ValueError, match="Markdown line 3: the row has 3 cells and its table has 2 columns"):
        s.SourceTable.from_markdown("| a | b |\n| --- | --- |\n| x | 1 | 2 |\n")
    with pytest.raises(ValueError, match="no pipe table with a value column"):
        s.SourceTable.from_markdown("no table here")


def test_a_parsed_three_statement_document_imports() -> None:
    b = builder()
    b.import_mapped(s.SourceTable.from_markdown(DOCUMENT), s.SourceMapping.from_json(MAPPING))
    b.add_available_metrics(s.Registry.with_builtins())
    model = b.build()
    result = s.Evaluator().evaluate(model)

    assert result.get("revenue", "2025Q2") == 1_300_000.0
    assert result.get("cogs", "2025Q2") == 730_000.0
    assert result.get("opex", "2025Q2") == 314_000.0
    assert result.get("operating_income", "2025Q2") == 256_000.0
    assert result.get("ebitda", "2025Q2") == 306_000.0
    assert result.get("net_income", "2024Q2") == 120_000.0
    assert result.get("total_debt", "2025Q2") == 2_000_000.0
    assert result.get("total_debt", "2024Q4") == 2_050_000.0
    assert result.get("fin.gross_margin", "2025Q2") == pytest.approx(0.43846153846153846)
    assert str(result.get_money("revenue", "2025Q2").currency) == "USD"

    # A dash is the zero the mapping states; repeated labels stay apart; a
    # footnote mark is not part of a label; a percentage is an unscaled fraction.
    assert result.get("src.income.other", "2024Q2") == 0.0
    assert result.get("src.income.other_2", "2025Q2") == 2_000.0
    assert result.get("src.income.research_and_development", "2025Q2") == -50_000.0
    assert result.get("src.income.gross_margin", "2025Q2") == 0.438
    assert result.get_money("src.income.gross_margin", "2025Q2") is None
    revenue = model.get_node("src.income.revenue")
    assert revenue.name == "Revenue¹"
    assert revenue.meta["source"] == {"label": "Revenue¹", "section": "income", "row": 1, "tolerance": 1000.0}
    for absent in ("src.income.operating_expenses", "src.cash_flow.net_income", "src.metrics.net_leverage"):
        assert not model.has_node(absent)


def test_cumulative_columns_land_on_sibling_nodes() -> None:
    b = builder()
    b.import_mapped(s.SourceTable.from_markdown(DOCUMENT), s.SourceMapping.from_json(MAPPING))
    model = b.build()
    result = s.Evaluator().evaluate(model)

    assert result.get("src.income.revenue.ytd", "2025Q2") == 2_500_000.0
    assert result.get("src.income.revenue.ltm", "2025Q2") == 4_900_000.0
    assert result.get("src.metrics.adjusted_ebitda.ltm", "2025Q2") == 1_100_000.0
    assert result.get("revenue", "2025Q2") == 1_300_000.0
    ytd = model.get_node("src.income.revenue.ytd")
    assert ytd.name == "Revenue¹ (YTD)"
    assert ytd.meta["source"] == {
        "label": "Revenue¹",
        "section": "income",
        "row": 1,
        "basis": "ytd",
        "tolerance": 1000.0,
    }
    assert not model.has_node("src.income.headcount_period_end.ytd")

    # The cash flow statement is reported year to date only.
    assert result.get("src.cash_flow.capital_expenditures.ytd", "2025Q2") == -120_000.0
    assert result.get("src.cash_flow.capital_expenditures.ytd", "2024Q2") == -110_000.0
    assert result.get("src.cash_flow.capital_expenditures", "2025Q2") is None
    assert result.get("capex", "2025Q2") is None


def test_a_text_cell_is_never_coerced() -> None:
    markdown = "| | Q1 25 | Q2 25 |\n|---|---|---|\n| Sales | 1,00 | - |\n| Margin | 12% | 4.5x |\n"
    document = {
        "taxonomy": "corporate",
        "columns": [{"header": "Q1 25", "period": "2025Q1"}, {"header": "Q2 25", "period": "2025Q2"}],
        "rows": [
            {"source": "Sales", "section": "table_1", "to": "revenue"},
            {"source": "Margin", "section": "table_1", "kind": "stock"},
        ],
    }
    b = builder()
    b.value_scalar("cash", [("2025Q1", 5.0)])
    with pytest.raises(ValueError, match="Cannot import") as raised:
        b.import_mapped(s.SourceTable.from_markdown(markdown), s.SourceMapping.from_json(json.dumps(document)))
    message = str(raised.value)
    assert "cell ('Sales', column 1 'Q1 25') in section 'table_1' holds '1,00'" in message
    assert "cell ('Margin', column 2 'Q2 25') in section 'table_1' holds '4.5x'" in message
    assert "cell ('Margin', column 1 'Q1 25') in section 'table_1' is a percentage ('12%')" in message
    assert "1 cell(s) hold a dash, the first ('Sales', column 2 'Q2 25') in section 'table_1'" in message
    assert b.build().node_ids() == ["cash"]

    # With the dash stated, the unreadable row ignored and the percentage row
    # a scalar, the same text imports.
    document["dash"] = "missing"
    document["columns"][1] = {"header": "Q2 25", "ignore": "not read"}
    document["rows"][0] = {"source": "Sales", "section": "table_1", "ignore": "misprinted"}
    document["rows"][1]["unit"] = "scalar"
    b = builder()
    b.import_mapped(s.SourceTable.from_markdown(markdown), s.SourceMapping.from_json(json.dumps(document)))
    result = s.Evaluator().evaluate(b.build())
    assert result.get("src.table_1.margin", "2025Q1") == 0.12
