"""Tie-outs of a model imported through a source mapping.

Mirrors ``finstack-quant-wasm/tests/facade/statements_tie_out.test.mjs``.
Both read the fixture the Rust tests use,
``finstack-quant/statements/tests/data/source/three_statements.md`` and its
mapping, and check the same outcomes.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant import statements as s
from finstack_quant.statements_analytics import run_checks

FIXTURES = Path(__file__).resolve().parents[2] / "finstack-quant/statements/tests/data/source"
DOCUMENT = (FIXTURES / "three_statements.md").read_text(encoding="utf-8")
MAPPING = (FIXTURES / "three_statements.mapping.json").read_text(encoding="utf-8")


def model(document: str = DOCUMENT, mapping: str = MAPPING) -> s.FinancialModelSpec:
    b = s.ModelBuilder("borrower")
    b.periods("2024Q1..2025Q4", "2025Q2")
    b.taxonomy(s.Taxonomy.load("corporate"))
    b.import_mapped(s.SourceTable.from_markdown(document), s.SourceMapping.from_json(mapping))
    return b.build()


def outcomes(spec: s.FinancialModelSpec) -> tuple[str, dict[str, str]]:
    report = json.loads(run_checks(spec, "full_snapshot", s.taxonomy_checks(spec)).to_json())
    return report["outcome"], {result["check_id"]: result["outcome"] for result in report["results"]}


def test_the_fixture_ties_out_where_it_can_be_checked() -> None:
    spec = model()
    suite = s.taxonomy_checks(spec)
    assert suite.name == "taxonomy_tie_outs"
    assert suite.builtin_check_count == 0
    assert suite.description is not None
    assert "adjusted for one-off costs" in suite.description

    overall, by_check = outcomes(spec)
    assert "fail" not in by_check.values()
    # One quarter and six months are reported: no year-to-date sum exists.
    assert overall == "incomplete"
    assert by_check["tie_out.derived.gross_profit"] == "pass"
    assert by_check["tie_out.total.src.balance.total_current_assets"] == "pass"
    assert by_check["tie_out.balance_sheet"] == "pass"
    assert by_check["tie_out.ytd.src.income.revenue"] == "incomplete"
    assert "tie_out.derived.ebitda" not in by_check


def test_a_wrong_sign_is_listed_by_the_named_derivation_tie_out() -> None:
    """A derivation difference is a warning: listed, and not a failure."""
    wrong = MAPPING.replace('"to": "cogs", "sign": -1 }', '"to": "cogs" }')
    assert wrong != MAPPING
    spec = model(mapping=wrong)
    overall, by_check = outcomes(spec)
    assert overall != "fail"
    assert by_check["tie_out.derived.gross_profit"] == "pass"
    report = run_checks(spec, "full_snapshot", s.taxonomy_checks(spec))
    listed = [f for f in report.findings if f.check_id == "tie_out.derived.gross_profit"]
    assert [f.period for f in listed] == ["2024Q2", "2025Q2"]
    assert {f.severity for f in listed} == {"warning"}
    assert by_check["tie_out.total.src.income.gross_profit"] == "pass"


def test_a_misread_digit_fails_the_total_tie_out_naming_the_cell() -> None:
    misread = DOCUMENT.replace("| Total current assets | 1,330 |", "| Total current assets | 1,380 |")
    assert misread != DOCUMENT
    spec = model(document=misread)
    report = run_checks(spec, "full_snapshot", s.taxonomy_checks(spec))
    findings = [f for f in report.findings if f.check_id == "tie_out.total.src.balance.total_current_assets"]
    assert len(findings) == 1
    assert findings[0].period == "2025Q2"
    assert findings[0].message == (
        "2025Q2: total row 'Total current assets' (section 'balance', row 5) differs from the "
        "sum of its 3 rows; a cell of the total or of a child may be misread"
    )


QUARTERS = """\
## Income

| | Q1 2025 | Q2 2025 | 6M 2025 |
|---|---|---|---|
| Revenue | 100 | 120 | 220 |
"""

QUARTERS_MAPPING = """{
  "taxonomy": "corporate", "currency": "USD", "tie_out_tolerance": 2,
  "columns": [
    {"header": "Q1 2025", "period": "2025Q1"},
    {"header": "Q2 2025", "period": "2025Q2"},
    {"header": "6M 2025", "period": "2025Q2", "basis": "ytd"}],
  "rows": [{"source": "Revenue", "section": "Income", "to": "revenue"}]
}"""


def test_a_wrong_year_to_date_figure_fails_its_cumulative_comparison() -> None:
    def outcome(document: str) -> str:
        b = s.ModelBuilder("borrower")
        b.periods("2025Q1..2025Q4", "2025Q2")
        b.taxonomy(s.Taxonomy.load("corporate"))
        b.import_mapped(s.SourceTable.from_markdown(document), s.SourceMapping.from_json(QUARTERS_MAPPING))
        return outcomes(b.build())[1]["tie_out.ytd.src.income.revenue"]

    assert s.SourceMapping.from_json(QUARTERS_MAPPING).tie_out_tolerance == 2.0
    assert s.SourceMapping.from_json(MAPPING).tie_out_tolerance is None
    assert outcome(QUARTERS) == "pass"
    # Within the stated two units, then outside it.
    assert outcome(QUARTERS.replace("| 220 |", "| 222 |")) == "pass"
    assert outcome(QUARTERS.replace("| 220 |", "| 250 |")) == "fail"


def test_a_total_names_rows_the_mapping_imports() -> None:
    wrong = MAPPING.replace('"total_of": ["Revenue", "Cost of sales"]', '"total_of": ["Revenue", "Gross margin"]')
    assert wrong != MAPPING
    with pytest.raises(ValueError, match="differ in unit or in kind"):
        model(mapping=wrong)
    with pytest.raises(ValueError, match="is listed as its own total_of child"):
        s.SourceMapping.from_json(
            MAPPING.replace('"total_of": ["Revenue", "Cost of sales"]', '"total_of": ["Gross profit"]')
        )
