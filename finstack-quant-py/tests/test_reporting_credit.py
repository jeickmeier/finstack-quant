from __future__ import annotations

import datetime as dt
import json
from typing import Any

import pytest

from finstack_quant import statements
from finstack_quant.reporting import credit_tearsheet
from finstack_quant.reporting.document import TearSheet
from finstack_quant.statements_analytics import CreditContextReport, credit_assessment


def _results() -> Any:
    b = statements.ModelBuilder("borrower")
    b.periods("2025Q1..Q4", None)
    b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 108.0), ("2025Q3", 112.0), ("2025Q4", 118.0)])
    b.value("cogs", [("2025Q1", 55.0), ("2025Q2", 58.0), ("2025Q3", 60.0), ("2025Q4", 63.0)])
    b.compute("gross_profit", "revenue - cogs")
    b.value("opex", [("2025Q1", 18.0), ("2025Q2", 19.0), ("2025Q3", 20.0), ("2025Q4", 21.0)])
    b.compute("ebitda", "gross_profit - opex")
    b.value("interest_expense", [("2025Q1", 4.0), ("2025Q2", 4.0), ("2025Q3", 4.0), ("2025Q4", 4.0)])
    b.value("total_debt", [("2025Q1", 300.0), ("2025Q2", 300.0), ("2025Q3", 300.0), ("2025Q4", 300.0)])
    b.value("free_cash_flow", [("2025Q1", 5.0), ("2025Q2", 6.0), ("2025Q3", 7.0), ("2025Q4", 8.0)])
    return statements.Evaluator().evaluate(b.build())


def _assessment(results: Any) -> Any:
    return credit_assessment(results, "2025Q4")


def _coverage(results: Any) -> dict[str, CreditContextReport]:
    report = CreditContextReport.from_json(
        json.dumps({
            "borrowing_id": "TLB",
            "run": results.provenance,
            "currency": "USD",
            "rows": [
                {
                    "period": "2025Q4",
                    "date": "2025-12-31",
                    "measure": "loan_to_value",
                    "reference_source_id": "dated-collateral",
                    "value": {
                        "status": "measured",
                        "numerator": {"amount": "55", "currency": "USD"},
                        "denominator": {"amount": "100", "currency": "USD"},
                        "ratio": 0.55,
                    },
                },
                {
                    "period": "2025Q4",
                    "date": "2025-12-31",
                    "measure": "cash_dscr",
                    "reference_source_id": None,
                    "value": {"status": "unavailable", "reason": "Contractual principal due unavailable"},
                },
            ],
            "coverage": [],
        })
    )
    return {"TLB": report}


_COVENANTS = [
    {"covenant": "Max Leverage", "threshold": 4.0, "current": 3.0, "headroom": 1.0, "status": "Pass"},
    {"covenant": "Min Coverage", "threshold": 2.0, "current": 1.5, "headroom": -0.5, "status": "Breach"},
]


def test_credit_tearsheet_renders_all_sections() -> None:
    res = _results()
    ts = credit_tearsheet(
        _assessment(res), results=res, coverage=_coverage(res), covenants=_COVENANTS, generated=dt.date(2026, 6, 22)
    )
    assert isinstance(ts, TearSheet)
    html = ts.to_html()
    assert "Leverage" in html
    assert "Interest Coverage" in html
    assert "Leverage &amp; Coverage" in html
    assert "Per-Instrument Coverage" in html
    assert "TLB" in html
    assert "55.0%" in html
    assert "Contractual principal due unavailable" in html
    assert "Covenant Compliance" in html
    assert "Max Leverage" in html
    assert "EBITDA Build" in html


def test_credit_tearsheet_refuses_json_text_and_accepts_its_loaded_dict() -> None:
    res = _results()
    text = _assessment(res).to_json()
    with pytest.raises(TypeError, match="assessment must be a typed contract or a dict; got str"):
        credit_tearsheet(text, results=res, generated=dt.date(2026, 6, 22))
    html = credit_tearsheet(json.loads(text), results=res, generated=dt.date(2026, 6, 22)).to_html()
    assert "Credit Assessment" in html


def test_credit_tearsheet_deterministic() -> None:
    res = _results()
    a = credit_tearsheet(_assessment(res), results=res, generated=dt.date(2026, 6, 22)).to_html()
    b = credit_tearsheet(_assessment(res), results=res, generated=dt.date(2026, 6, 22)).to_html()
    assert a == b


def test_credit_tearsheet_optional_sections_omitted() -> None:
    res = _results()
    html = credit_tearsheet(_assessment(res), results=res, generated=dt.date(2026, 6, 22)).to_html()
    assert "Per-Instrument Coverage" not in html
    assert "Covenant Compliance" not in html


def test_credit_tearsheet_rejects_unknown_section() -> None:
    res = _results()
    with pytest.raises(ValueError, match="unknown section"):
        credit_tearsheet(_assessment(res), sections=["ratios", "nope"])


def test_credit_tearsheet_tolerates_bad_rows() -> None:
    res = _results()
    asmt = json.loads(_assessment(res).to_json())
    asmt["series"] = [*asmt["series"], None, "bad"]  # malformed series points
    html = credit_tearsheet(asmt, results=res, covenants=[None], generated=dt.date(2026, 6, 22)).to_html()
    assert "Leverage &amp; Coverage" in html  # valid series points still render
    assert "Per-Instrument Coverage" not in html  # no borrowing reports were selected
    assert "Covenant Compliance" not in html  # all covenant rows bad -> skipped


def test_credit_tearsheet_accepts_arrow_table_covenants() -> None:
    from finstack_quant.covenants import (
        Covenant,
        CovenantEngine,
        CovenantSpec,
        CovenantType,
        reports_table,
    )

    res = _results()
    covenant = Covenant(CovenantType.max_debt_to_ebitda(4.5), "max_total_leverage").with_test_frequency("3M")
    engine = CovenantEngine().add_spec(CovenantSpec(covenant, "debt_to_ebitda"))
    table = reports_table(engine.evaluate({"debt_to_ebitda": 3.2}, "2025-12-31"))

    html = credit_tearsheet(_assessment(res), results=res, covenants=table, generated=dt.date(2026, 6, 22)).to_html()
    assert "Covenant Compliance" in html
    assert "max_total_leverage" in html


def test_credit_tearsheet_accepts_polars_covenants() -> None:
    pl = pytest.importorskip("polars")

    res = _results()
    html = credit_tearsheet(
        _assessment(res), results=res, covenants=pl.DataFrame(_COVENANTS), generated=dt.date(2026, 6, 22)
    ).to_html()
    assert "Covenant Compliance" in html
    assert "Max Leverage" in html
    assert "Min Coverage" in html


def test_credit_tearsheet_honors_section_order_and_requires_one_covenant_snapshot() -> None:
    import pandas as pd

    dated = [
        {**_COVENANTS[0], "as_of": "2025-12-31"},
        {**_COVENANTS[1], "as_of": "2025-12-31"},
    ]
    res = _results()
    sections = ["covenants", "ratios"]
    sheet = credit_tearsheet(_assessment(res), covenants=pd.DataFrame(dated), sections=sections)
    assert [section.title for section in sheet.sections] == ["Covenant Compliance", "Leverage & Coverage"]

    with pytest.raises(ValueError, match="one as-of date"):
        credit_tearsheet(
            _assessment(res), covenants=pd.DataFrame([dated[0], {**dated[1], "as_of": "2026-01-01"}]), sections=sections
        )


def test_credit_tearsheet_nan_ratios_render_placeholder_without_suffix() -> None:
    sheet = credit_tearsheet(
        {"period": "2025Q4", "leverage_ratio": float("nan"), "interest_coverage": float("inf")},
        sections=[],
    )
    values = {k.label: k.value for k in sheet.kpis}
    assert values["Leverage"] == "·"
    assert values["Interest Coverage"] == "·"
