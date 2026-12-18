"""A borrower's reported table imported through a source mapping.

Mirrors ``finstack-quant-wasm/tests/facade/statements_source_mapping.test.mjs``:
the same table, mapping and hand-computed figures.
"""

from __future__ import annotations

import json

import pandas as pd
import polars as pl
import pytest

from finstack_quant import statements as s

ROWS: list[tuple[str, list[float | None]]] = [
    ("Total net sales", [1200.0, 1300.0]),
    ("Product costs", [-500.0, -520.0]),
    ("Service costs", [-200.0, -210.0]),
    ("SG&A", [-250.0, -260.0]),
    ("Depreciation and amortisation", [-50.0, -50.0]),
    ("Adjusted EBITDA", [310.0, 320.0]),
    ("Headcount", [0.9, 0.95]),
    ("Memo: bookings", [1.0, None]),
]
MAPPING = {
    "taxonomy": "corporate",
    "scale": 1000,
    "columns": [{"header": "Q1 25", "period": "2025Q1"}, {"header": "Q2 25", "period": "2025Q2"}],
    "rows": [
        {"source": "Total net sales", "section": "income", "to": "revenue"},
        {"source": "Product costs", "section": "income", "to": "cogs", "sign": -1},
        {"source": "Service costs", "section": "income", "to": "cogs", "sign": -1},
        {"source": "SG&A", "section": "income", "to": "opex", "sign": -1},
        {
            "source": "Depreciation and amortisation",
            "section": "income",
            "to": "depreciation_amortization",
            "sign": -1,
        },
        {"source": "Adjusted EBITDA", "section": "income", "to": "ebitda"},
        {"source": "Headcount", "section": "income", "kind": "stock", "scale": 1, "unit": "scalar"},
        {"source": "Memo: bookings", "section": "income", "ignore": "not a statement line"},
    ],
}


def income() -> s.SourceTable:
    return s.SourceTable.from_rows("income", ["Q1 25", "Q2 25"], ROWS)


def mapping(**changes: object) -> s.SourceMapping:
    return s.SourceMapping.from_json(json.dumps({**MAPPING, **changes}))


def builder() -> s.ModelBuilder:
    b = s.ModelBuilder("borrower")
    b.periods("2025Q1..Q4", "2025Q2")
    b.taxonomy(s.Taxonomy.load("corporate"))
    return b


def test_a_foreign_table_in_thousands_gives_standard_items_and_margins() -> None:
    b = builder()
    b.import_mapped(income(), mapping())
    b.add_available_metrics(s.Registry.with_builtins())
    model = b.build()

    sales = model.get_node("src.income.total_net_sales")
    assert sales.name == "Total net sales"
    assert sales.meta["source"] == {"label": "Total net sales", "section": "income", "row": 1, "tolerance": 1000.0}
    assert model.get_node("cogs").formula_text == "-src.income.product_costs - src.income.service_costs"
    assert (
        model.get_node("ebitda").formula_text
        == "coalesce(src.income.adjusted_ebitda, ebit + depreciation_amortization)"
    )
    assert not model.has_node("src.income.memo_bookings")

    result = s.Evaluator().evaluate(model)
    assert result.get("src.income.product_costs", "2025Q1") == -500_000.0
    assert result.get("src.income.headcount", "2025Q1") == 0.9
    assert result.get("cogs", "2025Q1") == 700_000.0
    assert result.get("gross_profit", "2025Q1") == 500_000.0
    assert result.get("fin.gross_margin", "2025Q1") == pytest.approx(0.4166666666666667)
    # The reported EBITDA (310) is used, not the derived 300.
    assert result.get("ebitda", "2025Q1") == 310_000.0
    assert result.get("fin.ebitda_margin", "2025Q1") == pytest.approx(0.25833333333333336)


def test_a_reported_subtotal_wins_in_actuals_and_the_derivation_fills_forecasts() -> None:
    b = builder()
    b.import_mapped(income(), mapping(currency="USD"))
    for item in ("revenue", "cogs", "opex", "depreciation_amortization"):
        b.forecast(item, s.ForecastSpec.growth(0.0))
    result = s.Evaluator().evaluate(b.build())

    assert result.get("ebitda", "2025Q2") == 320_000.0
    # Flat forecasts: 1300 - 730 - 260 = 310 of EBIT, plus 50 of D&A.
    assert result.get("ebitda", "2025Q3") == pytest.approx(360_000.0)
    money = result.get_money("ebitda", "2025Q2")
    assert money is not None
    assert str(money.currency) == "USD"
    # A row that states "unit": "scalar" stays a plain number.
    assert result.get_money("src.income.headcount", "2025Q1") is None
    assert result.get("src.income.headcount", "2025Q1") == 0.9


@pytest.mark.parametrize("frame", ["pandas", "polars"])
def test_a_numeric_frame_is_one_section(frame: str) -> None:
    columns = {"Q1 25": [cells[0] for _, cells in ROWS], "Q2 25": [cells[1] for _, cells in ROWS]}
    labels = [label for label, _ in ROWS]
    if frame == "pandas":
        table = s.SourceTable.from_dataframe(pd.DataFrame(columns, index=labels), "income")
    else:
        table = s.SourceTable.from_dataframe(pl.DataFrame({"label": labels, **columns}), "income")
    assert table.to_json() == income().to_json()
    assert table.sections[0]["rows"][-1] == {"label": "Memo: bookings", "cells": [1.0, None]}
    with pytest.raises(ValueError, match="is not numeric"):
        s.SourceTable.from_dataframe(pd.DataFrame({"Q1 25": ["(1,200)"]}, index=["Sales"]), "income")


@pytest.mark.parametrize("frame", ["pandas", "polars"])
def test_a_frame_keeps_repeated_labels_in_order(frame: str) -> None:
    labels = ["Sales", "Other", "Other"]
    if frame == "pandas":
        table = s.SourceTable.from_dataframe(pd.DataFrame({"Q1 25": [100.0, -30.0, -10.0]}, index=labels), "income")
    else:
        table = s.SourceTable.from_dataframe(
            pl.DataFrame({"line": labels, "Q1 25": [100.0, -30.0, -10.0]}), "income", label_column="line"
        )
    assert table.sections[0]["rows"] == [
        {"label": "Sales", "cells": [100.0]},
        {"label": "Other", "cells": [-30.0]},
        {"label": "Other", "cells": [-10.0]},
    ]
    b = builder()
    b.import_mapped(
        table,
        s.SourceMapping.from_json(
            json.dumps({
                "taxonomy": "corporate",
                "columns": [{"header": "Q1 25", "period": "2025Q1"}],
                "rows": [
                    {"source": "Sales", "section": "income", "to": "revenue"},
                    {"source": "Other", "section": "income", "to": "cogs", "sign": -1},
                    {"source": "Other", "section": "income", "occurrence": 2, "kind": "flow"},
                ],
            })
        ),
    )
    model = b.build()
    assert model.get_node("cogs").formula_text == "-src.income.other"
    assert model.has_node("src.income.other_2")


def test_tables_and_mappings_round_trip_and_combine() -> None:
    table = income()
    assert s.SourceTable.from_json(table.to_json()).to_json() == table.to_json()
    from_json, arguments = table.__reduce__()
    assert from_json(*arguments).to_json() == table.to_json()
    balance = s.SourceTable.from_rows("balance", ["Q1 25", "Q2 25"], [("Cash", [90.0, 95.0])])
    combined = table.append(balance)
    assert [section["id"] for section in combined.sections] == ["income", "balance"]
    assert len(table.sections) == 1
    with pytest.raises(ValueError, match="already has a section 'balance'"):
        combined.append(balance)
    with pytest.raises(ValueError, match="2 cells for 1 columns"):
        s.SourceTable.from_rows("income", ["Q1 25"], [("Sales", [1.0, 2.0])])

    saved = mapping(currency="USD")
    assert s.SourceMapping.from_json(saved.to_json()).to_json() == saved.to_json()
    assert (saved.taxonomy, saved.scale, saved.currency) == ("corporate", 1000.0, "USD")
    assert saved.columns == [{"header": "Q1 25", "period": "2025Q1"}, {"header": "Q2 25", "period": "2025Q2"}]
    assert saved.sections == {}
    assert saved.rows[1] == {"source": "Product costs", "section": "income", "to": "cogs", "sign": -1}
    with pytest.raises(ValueError, match="must set exactly one of"):
        mapping(rows=[{"source": "Sales", "section": "income"}])


def test_an_import_lists_every_problem_and_changes_nothing() -> None:
    rows = [dict(row) for row in MAPPING["rows"][:-1]]  # type: ignore[index]
    rows[0]["to"] = "turnover"
    b = builder()
    b.value_scalar("cash", [("2025Q1", 5.0)])
    with pytest.raises(ValueError, match="Cannot import") as raised:
        b.import_mapped(income(), mapping(rows=rows, columns=[{"header": "Q1 25", "period": "2025Q1"}]))
    message = str(raised.value)
    assert "maps to 'turnover', which is not an item of taxonomy 'corporate'" in message
    assert "source row 'Memo: bookings' (section 'income') is not in the mapping" in message
    assert "column 2 'Q2 25' (section 'income') has no entry in the mapping" in message
    assert b.build().node_ids() == ["cash"]

    bare = s.ModelBuilder("bare")
    bare.periods("2025Q1..Q4")
    with pytest.raises(ValueError, match="the builder has no taxonomy"):
        bare.import_mapped(income(), mapping())


def test_a_mapping_sets_the_model_currency_and_dates_every_figure() -> None:
    b = builder()
    document = mapping(
        currency="USD",
        available_on="2025-08-14",
        columns=[
            {"header": "Q1 25", "period": "2025Q1", "available_on": "2025-05-10"},
            {"header": "Q2 25", "period": "2025Q2"},
        ],
    )
    assert document.available_on == "2025-08-14"
    assert document.columns[0]["available_on"] == "2025-05-10"
    b.import_mapped(income(), document)
    model = json.loads(b.build().to_json())
    assert model["meta"]["currency"] == "USD"
    # The column's own date, then the document's.
    assert model["nodes"]["src.income.total_net_sales"]["availability_dates"] == {
        "2025Q1": "2025-05-10",
        "2025Q2": "2025-08-14",
    }

    assert mapping().available_on is None
    other = builder()
    other.currency("EUR")
    with pytest.raises(ValueError, match="the mapping is in USD and the model's currency is"):
        other.import_mapped(income(), document)


REVENUE_ROWS: list[tuple[str, list[float | None]]] = [
    ("Product", [60.0, 50.0]),
    ("Service", [40.0, 30.0]),
    ("Total revenue", [100.0, 80.0]),
]


def revenue_mapping(columns: list[dict[str, object]], total: dict[str, object]) -> s.SourceMapping:
    rows = [
        {"source": "Product", "section": "income", "to": "revenue"},
        {"source": "Service", "section": "income", "to": "revenue"},
        {"source": "Total revenue", "section": "income", **total},
    ]
    return s.SourceMapping.from_json(json.dumps({"taxonomy": "corporate", "columns": columns, "rows": rows}))


def test_a_total_and_its_children_cannot_map_to_one_item() -> None:
    document = revenue_mapping(MAPPING["columns"], {"to": "revenue", "total_of": ["Product", "Service"]})
    table = s.SourceTable.from_rows("income", ["Q1 25", "Q2 25"], REVENUE_ROWS)
    with pytest.raises(ValueError, match="both map to 'revenue', which would count the child twice"):
        builder().import_mapped(table, document)

    with pytest.raises(ValueError, match="invalid SourceMapping JSON"):
        revenue_mapping(MAPPING["columns"], {"to": "revenue", "total_of": [{"source": "Product", "occurence": 2}]})


def test_a_total_and_a_row_beneath_its_subtotal_cannot_map_to_one_item() -> None:
    rows: list[tuple[str, list[float | None]]] = [*REVENUE_ROWS[:2], ("Net sales", [100.0, 80.0]), REVENUE_ROWS[2]]
    document = s.SourceMapping.from_json(
        json.dumps({
            "taxonomy": "corporate",
            "columns": MAPPING["columns"],
            "rows": [
                {"source": "Product", "section": "income", "to": "revenue"},
                {"source": "Service", "section": "income", "to": "revenue"},
                {"source": "Net sales", "section": "income", "kind": "flow", "total_of": ["Product", "Service"]},
                {"source": "Total revenue", "section": "income", "to": "revenue", "total_of": ["Net sales"]},
            ],
        })
    )
    table = s.SourceTable.from_rows("income", ["Q1 25", "Q2 25"], rows)
    with pytest.raises(
        ValueError, match=r"which it totals through 'Net sales' \(section 'income'\), both map to 'revenue'"
    ):
        builder().import_mapped(table, document)


def test_a_total_mapped_beside_its_lines_is_a_coverage_finding() -> None:
    b = builder()
    b.import_mapped(
        s.SourceTable.from_rows("income", ["Q1 25", "Q2 25"], REVENUE_ROWS),
        revenue_mapping(MAPPING["columns"], {"to": "revenue"}),
    )
    findings = b.coverage(s.Registry.with_builtins()).findings
    assert [(finding["code"], finding["item"]) for finding in findings] == [("double_counted", "revenue")]
    assert "row 'Total revenue' (section 'income') equals the sum of the other rows" in findings[0]["message"]
    assert len(findings[0]["rows"]) == 3


def test_a_position_entry_that_states_its_header_matches_only_that_column() -> None:
    columns = [
        {"section": "income", "column": 1, "header": "Q1 25", "period": "2025Q1"},
        {"section": "income", "column": 2, "header": "Q2 25", "period": "2025Q2"},
    ]
    document = revenue_mapping(columns, {"ignore": "total"})
    builder().import_mapped(s.SourceTable.from_rows("income", ["Q1 25", "Q2 25"], REVENUE_ROWS), document)

    # The next document has other columns at the same positions.
    following = s.SourceTable.from_rows("income", ["Q2 25", "Q3 25"], REVENUE_ROWS)
    with pytest.raises(ValueError, match=r"column 1 'Q2 25' .* has no entry in the mapping"):
        builder().import_mapped(following, document)
    diff = json.loads(document.diff(following).to_json())
    assert [column["header"] for column in diff["new_columns"]] == ["Q2 25", "Q3 25"]
    assert [column["header"] for column in diff["gone_columns"]] == ["Q1 25", "Q2 25"]


def test_one_figure_mapped_twice_to_an_item_is_a_coverage_finding() -> None:
    net_income: list[tuple[str, list[float | None]]] = [("Net income", [10.0, 8.0])]
    table = s.SourceTable.from_rows("income", ["Q1 25", "Q2 25"], net_income).append(
        s.SourceTable.from_rows("cash_flow", ["Q1 25", "Q2 25"], net_income)
    )
    document = s.SourceMapping.from_json(
        json.dumps({
            "taxonomy": "corporate",
            "columns": MAPPING["columns"],
            "rows": [
                {"source": "Net income", "section": "income", "to": "net_income"},
                {"source": "Net income", "section": "cash_flow", "to": "net_income"},
            ],
        })
    )
    b = builder()
    b.import_mapped(table, document)
    findings = b.coverage(s.Registry.with_builtins()).findings
    assert [(finding["code"], finding["item"]) for finding in findings] == [("double_counted", "net_income")]
    assert "so the item counts them twice" in findings[0]["message"]
