"""Tests for the `statements_analytics` tabular and Arrow/pandas/Polars accessors.

Covers every tabular accessor (``to_pandas`` / ``to_polars`` / ``to_arrow`` /
``to_*_table``) on the domain's result and spec types: `VarianceReport`,
`SensitivityResult`, `ScenarioResults`, `BridgeChart`, `ScorecardReport`,
`CorkscrewReport`, `Exposure`, and the real-estate template specs.

Fixtures are built inline (public constructors, or ``from_json`` with a
hand-written canonical payload) so the tests stay self-contained and never
require a full statement-evaluation pipeline.
"""

from __future__ import annotations

import json

import pandas as pd
import pytest

from finstack_quant.statements_analytics import (
    BridgeChart,
    CorkscrewReport,
    Exposure,
    LeaseSpec,
    ParameterSpec,
    PropertyTemplateNodes,
    RenewalSpec,
    RentRollOutputNodes,
    ScenarioResults,
    ScorecardReport,
    SensitivityConfig,
    SensitivityResult,
    ValuationDiscounts,
    VarianceReport,
)

VARIANCE_COLUMNS = [
    "period",
    "metric",
    "baseline",
    "comparison",
    "abs_var",
    "variance_fraction",
]


def test_valuation_discounts_json_validates_discount_bounds() -> None:
    with pytest.raises(ValueError, match=r"dlom must be in \[0.0, 1.0\]"):
        ValuationDiscounts.from_json('{"dlom":1.5}')


def _statement_result(revenue_by_period: dict[str, float]) -> dict[str, object]:
    """Minimal canonical `StatementResult` payload with one node."""
    return {
        "schema_version": 1,
        "cells": {
            "revenue": {period: {"status": "value", "value": value} for period, value in revenue_by_period.items()}
        },
        "meta": {
            "eval_time_ms": None,
            "num_nodes": 1,
            "num_periods": len(revenue_by_period),
        },
    }


# VarianceReport


def _variance_report(rows: list[dict[str, object]]) -> VarianceReport:
    return VarianceReport.from_json(
        json.dumps({
            "baseline_label": "management_case",
            "comparison_label": "bank_case",
            "rows": rows,
        })
    )


def test_variance_report_to_dataframe_keeps_schema_when_empty() -> None:
    """An empty report must still carry every documented column."""
    df = _variance_report([]).to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 0
    assert list(df.columns) == VARIANCE_COLUMNS


def test_variance_report_to_dataframe_row_per_metric_period() -> None:
    rows = [
        {
            "period": "2025Q1",
            "metric": "revenue",
            "baseline": 100.0,
            "comparison": 110.0,
            "abs_var": 10.0,
            "variance_fraction": 0.1,
        },
        {
            "period": "2025Q2",
            "metric": "revenue",
            "baseline": 200.0,
            "comparison": 180.0,
            "abs_var": -20.0,
            "variance_fraction": -0.1,
        },
    ]
    report = _variance_report(rows)
    df = report.to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert list(df.columns) == VARIANCE_COLUMNS
    assert len(df) == len(report.rows) == 2
    assert list(df["period"]) == ["2025Q1", "2025Q2"]
    assert df.iloc[0]["abs_var"] == 10.0
    assert df.iloc[1]["variance_fraction"] == pytest.approx(-0.1)


def test_variance_report_to_dataframe_keeps_variance_fraction_column_when_all_null() -> None:
    """``variance_fraction`` is skipped by the Rust serde when ``None``.

    The binding emits it explicitly, so the column must survive a report where
    every baseline was effectively zero.
    """
    rows = [
        {
            "period": "2025Q1",
            "metric": "revenue",
            "baseline": 0.0,
            "comparison": 5.0,
            "abs_var": 5.0,
        }
    ]
    df = _variance_report(rows).to_pandas()
    assert "variance_fraction" in df.columns
    assert df["variance_fraction"].isna().all()


# BridgeChart


def _bridge_chart(steps: list[dict[str, object]]) -> BridgeChart:
    return BridgeChart.from_json(
        json.dumps({
            "target_metric": "ebitda",
            "period": "2025Q1",
            "baseline_label": "management_case",
            "comparison_label": "bank_case",
            "baseline_value": 100.0,
            "comparison_value": 130.0,
            "steps": steps,
            "unexplained": 5.0,
        })
    )


def test_bridge_chart_to_dataframe_keeps_schema_when_empty() -> None:
    df = _bridge_chart([]).to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 0
    assert list(df.columns) == ["driver", "contribution"]


def test_bridge_chart_to_dataframe_preserves_step_order() -> None:
    steps = [
        {"driver": "revenue", "contribution": 20.0},
        {"driver": "opex", "contribution": -5.0},
        {"driver": "cogs", "contribution": 10.0},
    ]
    chart = _bridge_chart(steps)
    df = chart.to_pandas()

    assert list(df.columns) == ["driver", "contribution"]
    assert len(df) == len(chart.steps) == 3
    # Row order is decomposition order, not sorted.
    assert list(df["driver"]) == ["revenue", "opex", "cogs"]
    assert df.iloc[1]["contribution"] == pytest.approx(-5.0)


# SensitivityResult


def _sensitivity_result(scenarios: list[dict[str, object]]) -> SensitivityResult:
    config = SensitivityConfig(
        "diagonal",
        [ParameterSpec("revenue", "2025Q1", 100.0, [-0.1, 0.1])],
        ["revenue"],
    )
    payload = {"config": json.loads(config.to_json()), "scenarios": scenarios}
    return SensitivityResult.from_json(json.dumps(payload))


def test_sensitivity_result_to_dataframe_keeps_scenario_column_when_empty() -> None:
    df = _sensitivity_result([]).to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 0
    assert list(df.columns) == ["scenario", "node_id", "period", "value"]


def test_sensitivity_result_to_dataframe_row_per_scenario() -> None:
    scenarios = [
        {
            "parameter_values": {"revenue@2025Q1": 90.0},
            "results": _statement_result({"2025Q1": 90.0}),
        },
        {
            "parameter_values": {"revenue@2025Q1": 110.0},
            "results": _statement_result({"2025Q1": 110.0}),
        },
    ]
    result = _sensitivity_result(scenarios)
    df = result.to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == len(result) == 2
    assert list(df.columns) == ["scenario", "revenue@2025Q1", "node_id", "period", "value"]
    # Sorting each column independently would destroy the property under test:
    # the reversed pairing {0: 110.0, 1: 90.0} sorts to the same two lists.
    assert df.set_index("scenario")["revenue@2025Q1"].to_dict() == {0: 90.0, 1: 110.0}


# ScenarioResults


def _scenario_result_set() -> ScenarioResults:
    return ScenarioResults.from_json(
        json.dumps({
            "base": _statement_result({"2025Q1": 100.0}),
            "downside": _statement_result({"2025Q1": 90.0}),
        })
    )


def test_scenario_result_set_to_dataframe_renders_the_comparison() -> None:
    """The frame's own values, including the derived relative-change column.

    The assertions pin both scenario values and the decimal-fraction change.
    """
    df = _scenario_result_set().to_pandas(["revenue"])

    assert isinstance(df, pd.DataFrame)
    assert list(df.columns) == [
        "period",
        "metric",
        "base",
        "downside",
        "downside_vs_base_frac",
    ]
    assert len(df) == 1
    row = df.iloc[0]
    assert row["period"] == "2025Q1"
    assert row["metric"] == "revenue"
    assert row["base"] == pytest.approx(100.0)
    assert row["downside"] == pytest.approx(90.0)
    # (90 - 100) / 100, a decimal fraction rather than a percentage.
    assert row["downside_vs_base_frac"] == pytest.approx(-0.1)


def test_scenario_result_set_unknown_metric_raises_key_error() -> None:
    """A metric missing from the baseline is Rust ``MissingData`` (kind NotFound)."""
    results = _scenario_result_set()
    with pytest.raises(KeyError, match="nope"):
        results.to_arrow(["nope"])
    with pytest.raises(KeyError, match="nope"):
        results.to_pandas(["nope"])


def test_scenario_result_set_to_arrow_matches_dataframe_schema() -> None:
    """Arrow and pandas exports agree on column names and row count."""
    results = _scenario_result_set()
    df = results.to_pandas(["revenue"])
    table = results.to_arrow(["revenue"])

    assert list(df.columns) == table.column_names()
    assert len(df) == table.num_rows == 1


def test_scenario_result_set_to_dataframe_rejects_empty_metrics() -> None:
    with pytest.raises(ValueError, match="metrics cannot be empty"):
        _scenario_result_set().to_pandas([])


# ScorecardReport


def _scorecard_report(metric_scores: list[dict[str, object]]) -> ScorecardReport:
    return ScorecardReport.from_json(
        json.dumps({
            "status": "success",
            "message": "Scorecard complete",
            "data": {
                "rating": "BBB",
                "total_score": 3.5,
                "metric_scores": metric_scores,
                "rating_scale": "sp",
                "period": "2025Q4",
                "partial": False,
                "weight_coverage": 1.0,
            },
            "warnings": ["leverage metric clipped"],
            "errors": [],
        })
    )


def test_scorecard_report_to_dataframe_is_one_row() -> None:
    df = _scorecard_report([]).to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "status",
        "message",
        "rating",
        "rating_scale",
        "period",
        "total_score",
        "partial",
        "weight_coverage",
        "warning_count",
        "error_count",
    ]
    row = df.iloc[0]
    assert row["status"] == "success"
    assert row["rating"] == "BBB"
    assert row["period"] == "2025Q4"
    assert row["weight_coverage"] == pytest.approx(1.0)
    assert row["warning_count"] == 1
    assert row["error_count"] == 0


def test_scorecard_report_metric_scores_dataframe() -> None:
    scores = [
        {
            "metric": "leverage",
            "value": 3.2,
            "score": 4.0,
            "weight": 0.6,
            "weighted_score": 2.4,
        },
        {
            "metric": "coverage",
            "value": 2.1,
            "score": 3.0,
            "weight": 0.4,
            "weighted_score": 1.2,
        },
    ]
    df = _scorecard_report(scores).to_metric_scores_table().to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == len(scores)
    assert list(df.columns) == ["metric", "value", "score", "weight", "weighted_score"]
    assert list(df["metric"]) == ["leverage", "coverage"]
    assert df.iloc[0]["weighted_score"] == pytest.approx(2.4)


def test_scorecard_metric_table_keeps_extra_fields_and_arrow_nulls() -> None:
    report = _scorecard_report([
        {"metric": "leverage", "value": 3.2, "admitted": False},
        {"metric": "coverage", "value": None},
    ])

    table = report.to_metric_scores_table().to_pyarrow()
    assert table.column_names == ["metric", "value", "score", "weight", "weighted_score", "admitted"]
    assert table["admitted"].to_pylist() == [False, None]
    assert table["value"].to_pylist() == [3.2, None]
    assert table["score"].to_pylist() == [None, None]


def test_scorecard_report_metric_scores_dataframe_keeps_schema_when_empty() -> None:
    df = _scorecard_report([]).to_metric_scores_table().to_pandas()
    assert len(df) == 0
    assert list(df.columns) == [
        "metric",
        "value",
        "score",
        "weight",
        "weighted_score",
    ]


# CorkscrewReport


def _corkscrew_report(validations: list[dict[str, object]]) -> CorkscrewReport:
    return CorkscrewReport.from_json(
        json.dumps({
            "status": "success",
            "message": "Balanced",
            "data": {"validations": validations},
            "warnings": [],
            "errors": [],
        })
    )


def test_corkscrew_report_to_dataframe_is_one_row() -> None:
    validations = [
        {
            "account": "debt",
            "type": "liability",
            "periods_validated": 4,
            "max_error": 0.0,
            "is_valid": True,
        }
    ]
    df = _corkscrew_report(validations).to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "status",
        "message",
        "account_count",
        "warning_count",
        "error_count",
    ]
    assert df.iloc[0]["account_count"] == 1


def test_corkscrew_report_validations_dataframe() -> None:
    validations = [
        {
            "account": "debt",
            "type": "liability",
            "periods_validated": 4,
            "max_error": 0.005,
            "is_valid": True,
        },
        {
            "account": "ppe",
            "type": "asset",
            "periods_validated": 4,
            "max_error": 12.5,
            "is_valid": False,
        },
    ]
    df = _corkscrew_report(validations).to_validations_table().to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == len(validations)
    assert list(df.columns) == [
        "account",
        "type",
        "periods_validated",
        "max_error",
        "is_valid",
    ]
    assert list(df["account"]) == ["debt", "ppe"]
    assert bool(df.iloc[1]["is_valid"]) is False


def test_corkscrew_report_validations_dataframe_keeps_schema_when_empty() -> None:
    df = _corkscrew_report([]).to_validations_table().to_pandas()
    assert len(df) == 0
    assert list(df.columns) == [
        "account",
        "type",
        "periods_validated",
        "max_error",
        "is_valid",
    ]


# Exposure


def test_exposure_to_dataframe_is_one_row() -> None:
    exposure = Exposure(
        id="loan-1",
        ead=1_000_000.0,
        lgd=0.4,
        eir=0.05,
        remaining_maturity_years=3.0,
        days_past_due=45,
    )
    df = exposure.to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "id",
        "ead",
        "undrawn",
        "ccf",
        "lgd",
        "eir",
        "remaining_maturity_years",
        "days_past_due",
        "current_rating",
        "origination_rating",
    ]
    row = df.iloc[0]
    assert row["id"] == "loan-1"
    assert row["ead"] == pytest.approx(1_000_000.0)
    assert row["undrawn"] == pytest.approx(0.0)
    assert row["ccf"] == pytest.approx(0.75)
    assert row["lgd"] == pytest.approx(0.4)
    assert row["days_past_due"] == 45


def test_exposure_to_dataframe_defaults_days_past_due_to_zero() -> None:
    df = Exposure(
        id="loan-2",
        ead=500_000.0,
        lgd=0.45,
        eir=0.06,
        remaining_maturity_years=2.0,
    ).to_pandas()
    assert df.iloc[0]["days_past_due"] == 0


# Real-estate template specs


def test_renewal_spec_to_dataframe() -> None:
    renewal = RenewalSpec(4, 0.75, downtime_periods=1, rent_factor=1.05, free_rent_periods=1)
    df = renewal.to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "downtime_periods",
        "term_periods",
        "probability",
        "rent_factor",
        "free_rent_periods",
    ]
    row = df.iloc[0]
    assert row["term_periods"] == 4
    assert row["probability"] == pytest.approx(0.75)
    assert row["rent_factor"] == pytest.approx(1.05)


def test_lease_spec_to_dataframe_summarises_nested_collections() -> None:
    lease = LeaseSpec(
        node_id="tenant_c",
        start="2025Q1",
        base_rent=30_000.0,
        end="2026Q4",
        growth_rate=0.02,
        renewal=RenewalSpec(4, 0.6),
    )
    df = lease.to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "node_id",
        "start",
        "end",
        "base_rent",
        "growth_rate",
        "growth_convention",
        "free_rent_periods",
        "occupancy",
        "rent_step_count",
        "free_rent_window_count",
        "has_renewal",
    ]
    row = df.iloc[0]
    assert row["growth_convention"] == "annual_escalator"
    assert row["rent_step_count"] == 0
    assert row["free_rent_window_count"] == 0
    assert bool(row["has_renewal"]) is True


def test_rent_roll_output_nodes_to_dataframe() -> None:
    df = RentRollOutputNodes().to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "rent_pgi_node",
        "free_rent_node",
        "vacancy_loss_node",
        "rent_effective_node",
    ]
    assert df.iloc[0]["rent_pgi_node"] == "rent_pgi"


def test_property_template_nodes_to_dataframe_flattens_rent_roll() -> None:
    df = PropertyTemplateNodes().to_pandas()

    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "rent_pgi_node",
        "free_rent_node",
        "vacancy_loss_node",
        "rent_effective_node",
        "other_income_total_node",
        "egi_node",
        "management_fee_node",
        "opex_total_node",
        "noi_node",
        "capex_total_node",
        "ncf_node",
    ]
    row = df.iloc[0]
    # The rent-roll block is flattened, never a dict in a cell.
    assert row["rent_effective_node"] == "rent_effective"
    assert row["ncf_node"] == "ncf"
