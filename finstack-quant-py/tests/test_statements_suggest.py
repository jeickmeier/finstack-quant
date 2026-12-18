"""Suggestions, alias packs and the diff of a saved mapping.

Mirrors ``finstack-quant-wasm/tests/facade/statements_suggest.test.mjs``.
Both read the fixtures the Rust tests use, under
``finstack-quant/statements/tests/data/source``, and check the same outcomes.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant import statements as s

FIXTURES = Path(__file__).resolve().parents[2] / "finstack-quant/statements/tests/data/source"
DOCUMENT = (FIXTURES / "three_statements.md").read_text(encoding="utf-8")
MAPPING = (FIXTURES / "three_statements.mapping.json").read_text(encoding="utf-8")
LABELS = json.loads((FIXTURES / "label_variants.json").read_text(encoding="utf-8"))


def next_quarter() -> str:
    """Return the next quarter's report: a new column, a renamed row, a new row and a gone row."""
    document = (
        DOCUMENT
        .replace("| Q2 2025 | Q2 2024 | % change |", "| Q3 2025 | Q2 2024 | % change |")
        .replace("| Cost of sales |", "| Cost of revenue |")
        .replace(
            "| **Operating income** |",
            "| Restructuring charges | (9) | – | n/m | (9) | (9) |\n| **Operating income** |",
        )
        .replace("| Inventories | 300 | 310 |\n", "")
    )
    assert document != DOCUMENT
    return document


def test_real_world_labels_get_the_recorded_suggestions() -> None:
    taxonomy = s.Taxonomy.load("corporate")
    assert len(LABELS) > 100
    for expected in LABELS:
        source = s.SourceTable.from_rows("statement", ["FY2024"], [(expected["label"], [1.0])])
        (row,) = taxonomy.suggest(source)
        assert row["status"] == expected["status"], expected
        assert row.get("to") == expected.get("to"), expected
        if "candidates" in expected:
            # Exact token-set overlaps, with tolerance only for binary rounding.
            for candidate, (item, score) in zip(row["candidates"], expected["candidates"], strict=True):
                assert candidate["item"] == item, expected
                assert candidate["score"] == pytest.approx(score, abs=1e-15), expected


def test_a_parsed_document_is_suggested_row_by_row() -> None:
    rows = s.Taxonomy.load("corporate").suggest(s.SourceTable.from_markdown(DOCUMENT))
    by_label = {(row["section"], row["source"], row["occurrence"]): row for row in rows}
    income = "Condensed Consolidated Statements of Operations"
    cash_flow = "Condensed Consolidated Statements of Cash Flows"

    revenue = by_label[income, "Revenue¹", 1]
    assert revenue["to"] == "revenue"
    assert revenue["row"] == 1
    assert revenue["candidates"][0]["score"] == 1.0
    assert by_label[income, "Other", 2]["status"] == "none"
    assert "candidates" not in by_label[income, "Other", 2]
    assert by_label[income, "Net income", 1]["to"] == "net_income"
    repeated = by_label[cash_flow, "Net income", 1]
    assert repeated["status"] == "repeated"
    assert "to" not in repeated
    assert repeated["candidates"][0]["item"] == "net_income"
    assert not any(row["source"] == "Operating expenses:" for row in rows)

    proposed = [row["to"] for row in rows if "to" in row]
    assert len(set(proposed)) == len(proposed)


def test_a_firm_alias_teaches_the_next_suggestion() -> None:
    taxonomy = s.Taxonomy.load("corporate")
    source = s.SourceTable.from_rows("income", ["FY2024"], [("Fee income", [1.0])])
    assert taxonomy.suggest(source)[0]["status"] == "none"

    taught = taxonomy.with_aliases({"revenue": ["Fee income", "Net Sales"]})
    assert taught.suggest(source)[0]["to"] == "revenue"
    assert taught.id == taxonomy.id
    assert len(taught.items) == len(taxonomy.items)
    aliases = next(item["aliases"] for item in taught.items if item["id"] == "revenue")
    before = next(item["aliases"] for item in taxonomy.items if item["id"] == "revenue")
    assert aliases == [*before, "Fee income"]
    assert taught.with_aliases({"revenue": ["fee income"]}).to_json() == taught.to_json()
    # The original is not modified.
    assert taxonomy.suggest(source)[0]["status"] == "none"

    b = s.ModelBuilder("borrower")
    b.periods("2024Q1..2025Q4", "2025Q2")
    b.taxonomy(taught)
    b.import_mapped(s.SourceTable.from_markdown(DOCUMENT), s.SourceMapping.from_json(MAPPING))


@pytest.mark.parametrize(
    ("aliases", "message"),
    [
        ({"revenues": ["Fees"]}, "no item 'revenues'"),
        ({"cogs": ["Net sales"]}, "already an alias of 'revenue'"),
        ({"cogs": [" - "]}, "is blank"),
    ],
)
def test_an_alias_pack_is_validated(aliases: dict[str, list[str]], message: str) -> None:
    with pytest.raises(ValueError, match=message):
        s.Taxonomy.load("corporate").with_aliases(aliases)


def test_a_second_period_reports_only_the_changed_rows() -> None:
    mapping = s.SourceMapping.from_json(MAPPING)
    same = mapping.diff(s.SourceTable.from_markdown(DOCUMENT))
    assert same.to_json() == "{}"
    assert (same.new_rows, same.gone_rows, same.new_columns, same.gone_columns, same.gone_sections) == (
        [],
        [],
        [],
        [],
        [],
    )

    source = s.SourceTable.from_markdown(next_quarter())
    changed = mapping.diff(source)
    assert changed.new_rows == [
        {"source": "Cost of revenue", "section": "income", "occurrence": 1, "row": 2},
        {"source": "Restructuring charges", "section": "income", "occurrence": 1, "row": 8},
    ]
    assert changed.gone_rows == [
        {"source": "Cost of sales", "section": "income", "to": "cogs", "sign": -1},
        {"source": "Inventories", "section": "balance", "to": "inventory"},
    ]
    assert changed.new_columns == [{"header": "Q3 2025", "section": "income", "column": 1}]
    assert changed.gone_columns == []
    assert changed.gone_sections == []
    assert s.MappingDiff.from_json(changed.to_json()) == changed
    assert changed != same

    # The suggestion for the renamed row is the item the gone row had.
    renamed = next(row for row in s.Taxonomy.load("corporate").suggest(source) if row["source"] == "Cost of revenue")
    assert renamed["to"] == changed.gone_rows[0]["to"]

    # Import rejects the same document for the same rows.
    b = s.ModelBuilder("borrower")
    b.periods("2024Q1..2025Q4", "2025Q3")
    b.taxonomy(s.Taxonomy.load("corporate"))
    with pytest.raises(ValueError, match="source row 'Cost of revenue'") as error:
        b.import_mapped(source, mapping)
    assert "mapping row 'Inventories'" in str(error.value)


def test_a_diff_rejects_sections_that_share_a_name() -> None:
    source = s.SourceTable.from_markdown(
        "## Income\n| | FY2024 |\n|---|---|\n| Revenue | 1 |\n## Operations\n| | FY2024 |\n|---|---|\n| Revenue | 1 |\n"
    )
    mapping = s.SourceMapping.from_json(
        '{"taxonomy": "corporate", "sections": {"Operations": "income"},'
        ' "columns": [{"header": "FY2024", "period": "2024"}],'
        ' "rows": [{"source": "Revenue", "section": "income", "to": "revenue"}]}'
    )
    with pytest.raises(ValueError, match="would both be 'income'"):
        mapping.diff(source)
