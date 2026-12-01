from __future__ import annotations

import datetime as dt
import json
from typing import Any

import pytest

from finstack_quant import statements
from finstack_quant.reporting import dcf_tearsheet
from finstack_quant.reporting.document import TearSheet
from finstack_quant.statements_analytics import DcfShockReport

_VAL: dict[str, Any] = {
    "equity_value": {"amount": "850.00", "currency": "USD"},
    "enterprise_value": {"amount": "1000.00", "currency": "USD"},
    "net_debt": {"amount": "150.00", "currency": "USD"},
    "other_equity_claims": {"amount": "0.00", "currency": "USD"},
    "valuation_discount": {"amount": "0.00", "currency": "USD"},
    "terminal_value_pv": {"amount": "600.00", "currency": "USD"},
    "equity_value_per_share": 8.5,
    "diluted_shares": 100.0,
}


def _shock_report(
    entries: list[tuple[str, float | None, float | None]],
) -> DcfShockReport:
    def endpoint(change: float | None, level: float) -> dict[str, Any]:
        if change is None:
            return {"status": "unavailable", "level": level, "reason": "Requested WACC < growth rate"}
        return {
            "status": "priced",
            "level": level,
            "enterprise_value": {"amount": str(1000.0 + change), "currency": "USD"},
            "change": {"amount": str(change), "currency": "USD"},
        }

    return DcfShockReport.from_json(
        json.dumps({
            "baseline_enterprise_value": {"amount": "1000", "currency": "USD"},
            "pairs": [
                {"parameter_id": name, "low": endpoint(low, 0.02), "high": endpoint(high, 0.04)}
                for name, low, high in entries
            ],
        })
    )


def _results() -> Any:
    b = statements.ModelBuilder("acme")
    b.periods("2025Q1..Q4", None)
    b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 108.0), ("2025Q3", 112.0), ("2025Q4", 118.0)])
    b.compute("ebitda", "revenue * 0.27")
    b.compute("ufcf", "ebitda * 0.6")
    b.compute("net_income", "ebitda * 0.5")
    return statements.Evaluator().evaluate(b.build())


def test_dcf_tearsheet_renders_all_sections() -> None:
    ts = dcf_tearsheet(
        _VAL,
        results=_results(),
        sensitivity=_shock_report([("WACC", -120.0, 140.0), ("Terminal Growth", -80.0, 90.0)]),
        generated=dt.date(2026, 6, 22),
    )
    assert isinstance(ts, TearSheet)
    html = ts.to_html()
    assert "Enterprise Value" in html
    assert "Equity Value" in html
    assert "Equity Bridge" in html
    assert "Unlevered Free Cash Flow" in html
    assert "Enterprise Value Sensitivity" in html
    assert "WACC" in html
    assert "Forecast Summary" in html
    assert "USD" in html


def test_dcf_tearsheet_refuses_json_text_valuation() -> None:
    with pytest.raises(TypeError, match="valuation must be a typed contract or a dict; got str"):
        dcf_tearsheet(json.dumps(_VAL), generated=dt.date(2026, 6, 22))
    html = dcf_tearsheet(json.loads(json.dumps(_VAL)), generated=dt.date(2026, 6, 22)).to_html()
    assert "DCF Valuation" in html
    assert "Equity Bridge" in html


def test_dcf_tearsheet_deterministic() -> None:
    a = dcf_tearsheet(_VAL, results=_results(), generated=dt.date(2026, 6, 22)).to_html()
    b = dcf_tearsheet(_VAL, results=_results(), generated=dt.date(2026, 6, 22)).to_html()
    assert a == b


def test_dcf_tearsheet_optional_sections_omitted() -> None:
    html = dcf_tearsheet(_VAL, generated=dt.date(2026, 6, 22)).to_html()
    assert "Unlevered Free Cash Flow" not in html
    assert "Enterprise Value Sensitivity" not in html
    assert "Forecast Summary" not in html
    assert "Equity Bridge" in html


def test_dcf_tearsheet_rejects_unknown_section() -> None:
    with pytest.raises(ValueError, match="unknown section"):
        dcf_tearsheet(_VAL, sections=["bridge", "nope"])


def test_dcf_tearsheet_rejects_bad_valuation() -> None:
    with pytest.raises(TypeError):
        dcf_tearsheet(12345)
    with pytest.raises(TypeError):
        dcf_tearsheet("[1, 2, 3]")  # a string is not read as JSON text


def test_dcf_tearsheet_zero_net_debt_renders_bridge() -> None:
    val = dict(_VAL)
    val["net_debt"] = {"amount": "0", "currency": "USD"}
    html = dcf_tearsheet(val, generated=dt.date(2026, 6, 22)).to_html()
    assert "Equity Bridge" in html


def test_dcf_tearsheet_custom_ufcf_node() -> None:
    b = statements.ModelBuilder("acme2")
    b.periods("2025Q1..Q2", None)
    b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    b.compute("fcff", "revenue * 0.15")
    res = statements.Evaluator().evaluate(b.build())
    html = dcf_tearsheet(
        _VAL, results=res, ufcf_node="fcff", sections=["ufcf"], generated=dt.date(2026, 6, 22)
    ).to_html()
    assert "Unlevered Free Cash Flow" in html


def test_dcf_tearsheet_rejects_unsupported_sensitivity() -> None:
    """PYPY-006: an unsupported entry raises instead of being silently skipped."""
    with pytest.raises(TypeError):
        dcf_tearsheet(_VAL, sensitivity=[None], sections=["sensitivity", "bridge"])
    with pytest.raises(TypeError):
        dcf_tearsheet(_VAL, sensitivity={"parameter_id": "x"}, sections=["sensitivity"])


def test_bridge_reconciles_to_rust_equity_value_with_valuation_discounts() -> None:
    """The bridge total is Rust's equity value, with the DLOM shown as its own step."""
    import re

    from finstack_quant.core.money import Money
    from finstack_quant.statements_analytics import (
        CorporateDcfRequest,
        DcfInputs,
        DcfOptions,
        DcfProjection,
        EquityBridge,
        StatementValuationCut,
        TerminalFcffBasis,
        TerminalValueSpec,
        ValuationDiscounts,
        evaluate_dcf,
    )

    builder = statements.ModelBuilder("dcf").periods("2025..2026").source_snapshot("dcf-report-forecast")
    builder.value_money("ufcf", [("2025", Money(100.0, "USD")), ("2026", Money(110.0, "USD"))])
    builder.with_meta("currency", "USD")
    request = CorporateDcfRequest(
        cut=StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
        inputs=DcfInputs(wacc=0.10, terminal_value=TerminalValueSpec.gordon_growth(0.02)),
        projection=DcfProjection(
            terminal_date="2026-12-31", normalized_annual_fcff=TerminalFcffBasis.trailing_additive()
        ),
        options=DcfOptions(
            equity_bridge=EquityBridge(total_debt=500.0, cash=100.0, minority_interest=50.0),
            valuation_discounts=ValuationDiscounts(dlom=0.25),
        ),
    )
    result = evaluate_dcf(builder.build(), request)
    equity = result.equity_value.amount
    assert result.net_debt.amount == 400.0
    assert result.other_equity_claims.amount == 50.0
    bridge = (
        result.enterprise_value.amount
        - result.net_debt.amount
        - result.other_equity_claims.amount
        - result.valuation_discount.amount
    )
    assert bridge == pytest.approx(equity, abs=0.01)
    assert result.valuation_discount.amount > 0.0

    html = dcf_tearsheet(result, sections=["bridge"]).to_html()
    bars = dict(re.findall(r'data-label="([^"]+)" data-val="([^"]+)"', html))
    assert "− Other Equity Claims" in bars
    assert "− Valuation Discounts" in bars
    assert float(bars["Equity Value"].replace(",", "")) == pytest.approx(equity, abs=1.0)


def test_dcf_sensitivity_keeps_rust_swing_order() -> None:
    """PYPY-005: rows keep the |upside - downside| order Rust returns."""
    shocks = _shock_report([("margin", -5.0, 5.0), ("capex", -10.0, -8.0)])
    sheet = dcf_tearsheet(_VAL, sensitivity=shocks, sections=["sensitivity"])
    body = sheet.sections[0].body
    assert body.index("margin") < body.index("capex")


def test_dcf_tearsheet_provenance_comes_from_the_statement_result() -> None:
    """PYPY-008: the numeric-mode line is the result's own stamp, or absent."""
    assert dcf_tearsheet(_VAL, results=_results(), sections=[]).meta_lines == ["Numeric: float64"]
    assert dcf_tearsheet(_VAL, sections=[]).meta_lines == []


def test_dcf_sensitivity_shows_an_unavailable_endpoint_and_its_priced_peer() -> None:
    report = _shock_report([("wacc", None, 20.0)])
    body = dcf_tearsheet(_VAL, sensitivity=report, sections=["sensitivity"]).sections[0].body
    assert "wacc low (0.02): Requested WACC &lt; growth rate" in body
    assert "wacc high (0.04)" in body
    assert "20" in body
    assert "<svg" not in body
