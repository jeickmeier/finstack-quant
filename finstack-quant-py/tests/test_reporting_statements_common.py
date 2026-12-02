from __future__ import annotations

from decimal import Decimal
import json
from xml.dom import minidom

import pytest

from finstack_quant import statements
from finstack_quant.core.money import Money
from finstack_quant.reporting import format as fmt, statements_common as sc


def _results() -> object:
    """A small evaluated StatementResult with two nodes over two quarters."""
    b = statements.ModelBuilder("demo")
    b.periods("2025Q1..Q2", None)
    b.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    b.value("ebitda", [("2025Q1", 27.0), ("2025Q2", 31.0)])
    return statements.Evaluator().evaluate(b.build())


def test_parse_statement_object_and_dict_agree_and_json_text_is_refused() -> None:
    res = _results()
    with pytest.raises(TypeError, match="results must be a StatementResult, dict, or StatementView; got str"):
        sc.parse_statement(res.to_json())
    views = [
        sc.parse_statement(res),
        sc.parse_statement(json.loads(res.to_json())),
    ]
    for v in views:
        assert v.get("revenue", "2025Q1") == 100.0
        assert v.get("ebitda", "2025Q2") == 31.0
        assert v.get("revenue", "2099Q9") is None
        assert v.get("nope", "2025Q1") is None
        assert "revenue" in v.node_ids()
        assert v.periods() == ["2025Q1", "2025Q2"]


def test_parse_native_statement_uses_numeric_cells_without_json(monkeypatch: pytest.MonkeyPatch) -> None:
    builder = statements.ModelBuilder("reporting").periods("2025Q1..Q2")
    amount = Decimal("9007199254740993")
    builder.value_money("cash", [("2025Q1", Money.from_decimal(amount, "USD"))])
    builder.value("ratio", [("2025Q1", 1.0), ("2025Q2", 2.0)])
    builder.compute("unavailable", "lag(ratio, 2)")
    result = statements.Evaluator().evaluate(builder.build())
    expected = sc.parse_statement(json.loads(result.to_json()))

    def unexpected_json(*_args: object, **_kwargs: object) -> None:
        pytest.fail("native statement reporting should not use JSON")

    with monkeypatch.context() as patch:
        patch.setattr(json, "loads", unexpected_json)
        patch.setattr(json, "dumps", unexpected_json)
        view = sc.parse_statement(result)

    assert view.node_ids() == expected.node_ids()
    assert "unavailable" in view.node_ids()
    assert view.periods() == expected.periods() == ["2025Q1", "2025Q2"]
    assert view.meta_lines() == expected.meta_lines() == ["Numeric: float64"]
    assert view.get("cash", "2025Q1") == expected.get("cash", "2025Q1") == float(amount)
    assert view.get("cash", "2025Q2") is None
    assert view.get("unavailable", "2025Q1") is None
    assert view.get("unavailable", "2025Q2") is None


def test_parse_statement_passthrough_view() -> None:
    v = sc.parse_statement(_results())
    assert sc.parse_statement(v) is v


def test_parse_statement_rejects_bad_type() -> None:
    with pytest.raises(TypeError) as exc_info:
        sc.parse_statement(123)
    assert str(exc_info.value) == "results must be a StatementResult, dict, or StatementView; got int"


@pytest.mark.parametrize("text", ["{", "[1, 2, 3]", '{"cells": {}}'])
def test_parse_statement_does_not_read_a_string_as_json(text: str) -> None:
    with pytest.raises(TypeError) as exc_info:
        sc.parse_statement(text)
    assert str(exc_info.value) == "results must be a StatementResult, dict, or StatementView; got str"


def test_json_or_dict_takes_typed_or_dict_only() -> None:
    res = _results()
    assert sc.json_or_dict({"id": "demo"}) == {"id": "demo"}
    assert sc.json_or_dict(res) == json.loads(res.to_json())
    with pytest.raises(TypeError, match="value must be a typed contract or a dict; got str"):
        sc.json_or_dict('{"id": "demo"}')
    with pytest.raises(TypeError, match="value must be a typed contract or a dict; got int"):
        sc.json_or_dict(1)


def test_pl_matrix_table_lays_out_items_and_periods() -> None:
    v = sc.parse_statement(_results())
    out = sc.pl_matrix_table(
        v,
        [("Revenue", "revenue", fmt.money), ("EBITDA", "ebitda", fmt.money)],
        ["2025Q1", "2025Q2"],
    )
    assert 'class="dd"' in out
    assert "<th>2025Q1</th>" in out
    assert "<th>2025Q2</th>" in out
    assert "Revenue" in out
    assert "EBITDA" in out
    assert "100.00" in out  # fmt.money(100.0)
    minidom.parseString(f"<root>{out}</root>")  # well-formed fragment  # noqa: S318


def test_pl_matrix_table_missing_value_is_placeholder() -> None:
    v = sc.parse_statement(_results())
    out = sc.pl_matrix_table(v, [("Missing", "nope", fmt.money)], ["2025Q1"])
    assert "·" in out  # fmt.money(None) -> placeholder


def test_pl_matrix_table_escapes_formatter_output() -> None:
    v = sc.StatementView({"revenue": {"2025Q1": 100.0}})
    out = sc.pl_matrix_table(v, [("Revenue", "revenue", lambda _x: "<tag>&")], ["2025Q1"])
    assert "&lt;tag&gt;&amp;" in out
    assert "<tag>" not in out
