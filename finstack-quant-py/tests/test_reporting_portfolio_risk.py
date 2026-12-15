from __future__ import annotations

import datetime as dt
import json

import pytest

from finstack_quant.models.factor.risk import (
    RiskBudgetResult,
    evaluate_risk_budget,
    position_risk_report,
)
from finstack_quant.reporting import portfolio_risk_tearsheet
from finstack_quant.reporting.document import TearSheet

_IDS = ["Equity", "Credit", "Rates"]
_WEIGHTS = [0.5, 0.3, 0.2]
_COV = [[0.04, 0.006, 0.001], [0.006, 0.0225, 0.0015], [0.001, 0.0015, 0.0025]]

# Real Rust output: ``position_risk_report`` returns the typed
# ``PositionRiskDecomposition`` (``var_contributions`` / ``relative_var``).
_DECOMP_TYPED = position_risk_report({
    "position_ids": _IDS,
    "confidence": 0.95,
    "source": {"kind": "parametric", "weights": _WEIGHTS, "covariance": _COV},
}).decomposition
_DECOMP = json.loads(_DECOMP_TYPED.to_json())
_BUDGET = {
    "portfolio_var": 0.2040,
    "total_overbudget": 0.0519,
    "has_breach": True,
    "positions": [
        {
            "position_id": "Equity",
            "actual_component_var": 0.1539,
            "target_component_var": 0.1020,
            "target_pct": 0.5,
            "utilization": 1.509,
            "excess": 0.0519,
            "breach": True,
        },
        {
            "position_id": "Credit",
            "actual_component_var": 0.0485,
            "target_component_var": 0.0612,
            "target_pct": 0.3,
            "utilization": 0.793,
            "excess": -0.0126,
            "breach": False,
        },
    ],
}


def test_portfolio_risk_tearsheet_renders_all_sections() -> None:
    ts = portfolio_risk_tearsheet(_DECOMP, budget=_BUDGET, generated=dt.date(2026, 6, 23))
    assert isinstance(ts, TearSheet)
    html = ts.to_html()
    assert "Portfolio VaR" in html
    assert "Portfolio ES" in html
    assert "Confidence" in html
    assert "VaR Contributions" in html
    assert "Equity" in html
    assert "ES Contributions" in html
    assert "Risk Budget" in html
    assert "Breach" in html


def test_portfolio_risk_tearsheet_honors_section_order() -> None:
    ts = portfolio_risk_tearsheet(_DECOMP, budget=_BUDGET, sections=["budget", "es", "contributions"])
    assert [section.title for section in ts.sections] == ["Risk Budget", "ES Contributions", "VaR Contributions"]


def test_contribution_tables_show_all_positions_in_signed_loss_order() -> None:
    """Both tables retain the full book, with the largest losses first and offsets last."""
    ids = [f"Sleeve-{i:02}" for i in range(15)]
    decomposition = {
        f"{metric}_contributions": [{"position_id": name, f"component_{metric}": 1.0 - i} for i, name in enumerate(ids)]
        for metric in ("var", "es")
    }
    sections = portfolio_risk_tearsheet(decomposition).sections
    assert len(sections) == 2
    for section in sections:
        assert "<svg" not in section.body
        assert section.body.count("Sleeve-") == len(ids)
        offsets = [section.body.index(name) for name in reversed(ids)]
        assert offsets == sorted(offsets)


def test_portfolio_risk_tearsheet_refuses_json_text() -> None:
    with pytest.raises(TypeError, match="decomposition must be a typed contract or a dict; got str"):
        portfolio_risk_tearsheet(json.dumps(_DECOMP), generated=dt.date(2026, 6, 23))
    html = portfolio_risk_tearsheet(_DECOMP, generated=dt.date(2026, 6, 23)).to_html()
    assert "VaR Contributions" in html


def test_portfolio_risk_tearsheet_optional_sections_omitted() -> None:
    decomp = {key: value for key, value in _DECOMP.items() if key != "es_contributions"}
    html = portfolio_risk_tearsheet(decomp, generated=dt.date(2026, 6, 23)).to_html()
    assert "VaR Contributions" in html
    assert "ES Contributions" not in html
    assert "Risk Budget" not in html


def test_portfolio_risk_tearsheet_deterministic() -> None:
    a = portfolio_risk_tearsheet(_DECOMP, budget=_BUDGET, generated=dt.date(2026, 6, 23)).to_html()
    b = portfolio_risk_tearsheet(_DECOMP, budget=_BUDGET, generated=dt.date(2026, 6, 23)).to_html()
    assert a == b


def test_portfolio_risk_tearsheet_rejects_unknown_section() -> None:
    with pytest.raises(ValueError, match="unknown section"):
        portfolio_risk_tearsheet(_DECOMP, sections=["contributions", "nope"])


def test_portfolio_risk_tearsheet_tolerates_bad_rows() -> None:
    decomp = dict(_DECOMP)
    decomp["var_contributions"] = [*_DECOMP["var_contributions"], None, "bad"]
    html = portfolio_risk_tearsheet(decomp, generated=dt.date(2026, 6, 23)).to_html()
    assert "VaR Contributions" in html  # valid rows still render, no crash


def test_portfolio_risk_tearsheet_positions_kpi_without_method() -> None:
    decomp = {k: v for k, v in _DECOMP.items() if k != "method"}
    html = portfolio_risk_tearsheet(decomp, generated=dt.date(2026, 6, 23)).to_html()
    assert "Positions" in html


def test_portfolio_risk_tearsheet_es_budget_bad_rows() -> None:
    es = {"es_contributions": [*_DECOMP["es_contributions"], None, "bad"]}
    budget = {**_BUDGET, "positions": [*_BUDGET["positions"], None, 42]}
    html = portfolio_risk_tearsheet({**_DECOMP, **es}, budget=budget, generated=dt.date(2026, 6, 23)).to_html()
    assert "ES Contributions" in html
    assert "Risk Budget" in html


def test_portfolio_risk_tearsheet_reads_native_position_breaches(monkeypatch: pytest.MonkeyPatch) -> None:
    names = ["Breached", "At threshold", "Above target", "Below target"]
    budget = evaluate_risk_budget(names, [-40.0, -33.0, -27.0, 0.0], [0.25, 0.30, 0.25, 0.20], -100.0, 1.10)
    mapping = json.loads(budget.to_json())

    def reject_json(_budget: RiskBudgetResult) -> str:
        raise AssertionError("The tear sheet must read typed risk-budget rows")

    monkeypatch.setattr(RiskBudgetResult, "to_json", reject_json)
    (section,) = portfolio_risk_tearsheet(_DECOMP_TYPED, budget=budget, sections=["budget"]).sections
    (mapped_section,) = portfolio_risk_tearsheet(_DECOMP_TYPED, budget=mapping, sections=["budget"]).sections

    assert section == mapped_section
    assert [row.utilization for row in budget.positions] == pytest.approx([1.6, 1.1, 1.08, 0.0])
    assert [row.breach for row in budget.positions] == [True, False, False, False]
    assert budget.positions[2].excess > 0.0
    assert section.subtitle == "Breach — total over-budget 20.00."
    rows = section.body.split("<tbody>", 1)[1].split("</tr>")[:-1]
    for row, name, status in zip(rows, names, ["Breach", "OK", "OK", "OK"], strict=True):
        assert row.startswith(f'<tr><td class="">{name}</td>')
        assert row.endswith(f'<td class="">{status}</td>')


def test_portfolio_risk_tearsheet_renders_var_contributions_from_typed_rust_results() -> None:
    """PYPY-007: the typed decomposition both VaR engines return renders its contributions."""
    sheet = portfolio_risk_tearsheet(_DECOMP_TYPED, generated=dt.date(2026, 6, 23))
    assert [s.title for s in sheet.sections] == ["VaR Contributions", "ES Contributions"]
    body = sheet.sections[0].body
    for row in _DECOMP["var_contributions"]:
        # The share column is the Rust ``relative_var`` scaled to percent.
        assert f"{row['relative_var'] * 100:.1f}%" in body
    pnls = [[float((s * (i + 3)) % 7 - 3) * (i + 1) for s in range(60)] for i in range(3)]
    historical = position_risk_report({
        "position_ids": _IDS,
        "confidence": 0.95,
        "source": {"kind": "historical", "pnls": pnls},
    }).decomposition
    assert [s.title for s in portfolio_risk_tearsheet(historical).sections] == ["VaR Contributions", "ES Contributions"]
