from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio import PortfolioMetrics
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.composite import WeightingMethod

DATA = Path(__file__).parent / "data"


def test_metric_series_decodes_components_and_preserves_measure_order() -> None:
    payload = json.loads((DATA / "instrument_bond_result.json").read_text())
    payload["measures"] = {
        "bucketed_dv01": -3.0,
        "bucketed_dv01::USD-OIS::10y": -1.0,
        "bucketed_cs01::ACME": 8.0,
        "bucketed_dv01::EUR/USD::_empty": -2.0,
        "bucketed_dv01::curve-ray": -4.0,
        "bucketed_dv01::curve_x5fx2dray": -5.0,
        "bucketed_dv01::curve_x5fxray": -6.0,
        "bucketed_dv01::curve_x5fx5fx2dray": -7.0,
    }
    result = ValuationResult.from_json(json.dumps(payload))

    assert result.metric_series("bucketed_dv01") == [
        (["USD-OIS", "10y"], -1.0),
        (["EUR/USD", ""], -2.0),
        (["curve-ray"], -4.0),
        (["curve_x2dray"], -5.0),
        (["curve_xray"], -6.0),
        (["curve_x5fx2dray"], -7.0),
    ]
    assert result.metric_series("dv01") == []


def test_portfolio_metrics_series_preserves_aggregated_metric_payloads() -> None:
    metrics = PortfolioMetrics.from_json(
        json.dumps({
            "aggregated": {
                "bucketed_dv01": {
                    "metric_id": "bucketed_dv01",
                    "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                    "currency": "USD",
                    "total": -3.0,
                    "by_entity": {},
                },
                "bucketed_dv01::USD-OIS::10y": {
                    "metric_id": "bucketed_dv01::USD-OIS::10y",
                    "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                    "currency": "USD",
                    "total": -1.0,
                    "by_entity": {"FUND_Z": -0.25, "FUND_A": -0.75},
                },
            },
            "by_position": {},
        })
    )

    series = metrics.metric_series("bucketed_dv01")
    assert series == [
        {
            "components": ["USD-OIS", "10y"],
            "total": -1.0,
            "by_entity": {"FUND_Z": -0.25, "FUND_A": -0.75},
            "basis": {"aggregation": "native_money", "shock": "direct_rate"},
            "currency": "USD",
            "theta_period_days": None,
            "missing_positions": [],
            "complete": True,
        }
    ]
    assert list(series[0]["by_entity"]) == ["FUND_Z", "FUND_A"]

    buckets = metrics.to_bucketed_table("bucketed_dv01")
    assert buckets.column_names() == [
        "component_1",
        "component_2",
        "total",
        "by_entity",
        "aggregation",
        "shock",
        "currency",
        "theta_period_days",
        "missing_positions",
        "complete",
    ]
    (row,) = buckets.to_records()
    for key in ("by_entity", "missing_positions"):
        row[key] = json.loads(row[key])
    assert [row.pop("component_1"), row.pop("component_2")] == series[0]["components"]
    assert {"aggregation": row.pop("aggregation"), "shock": row.pop("shock")} == series[0]["basis"]
    assert row == {key: value for key, value in series[0].items() if key not in ("components", "basis")}
    assert list(json.loads(buckets.to_dict()["by_entity"][0])) == ["FUND_Z", "FUND_A"]

    empty = metrics.to_bucketed_table("dv01")
    assert empty.num_rows == 0
    assert empty.column_names() == ["component_1", *buckets.column_names()[2:]]
    with pytest.raises(ValueError, match="noncanonical"):
        metrics.to_bucketed_table("custom_xray")
    with pytest.raises(ValueError, match="orient"):
        metrics.to_bucketed_table("bucketed_dv01", orient="bad")  # type: ignore[arg-type]


@pytest.mark.parametrize("location", ["aggregated", "by_position"])
def test_portfolio_metric_maps_reject_noncanonical_keys(location: str) -> None:
    key = "bucketed_dv01::USD_x2dOIS::10y"
    payload = {"aggregated": {}, "by_position": {}}
    if location == "aggregated":
        payload[location] = {
            key: {
                "metric_id": key,
                "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                "currency": "USD",
                "total": 1.0,
                "by_entity": {},
            }
        }
    else:
        payload[location] = {"POS": {"currency": "USD", "metrics": {key: 1.0}}}
    with pytest.raises(ValueError, match="noncanonical"):
        PortfolioMetrics.from_json(json.dumps(payload))


def test_metric_weighted_parses_wire_keys() -> None:
    assert isinstance(WeightingMethod.metric_weighted("pv01::USD-OIS", "A", 1.0, False), WeightingMethod)
    with pytest.raises(ValueError, match="noncanonical"):
        WeightingMethod.metric_weighted("pv01::USD_x2dOIS", "A", 1.0, False)


def test_metric_weighted_requires_neutralize() -> None:
    """Rust ``MetricWeighted.neutralize`` has no default; the binding must not invent one."""
    with pytest.raises(TypeError):
        WeightingMethod.metric_weighted("dv01", "A", 1.0)  # type: ignore[call-arg]
    neutral = WeightingMethod.metric_weighted("dv01", "A", 1.0, True)
    assert json.loads(neutral.to_json()) == json.loads(WeightingMethod.dv01_neutral("A", 1.0).to_json())


def test_metric_series_uses_canonical_custom_base_keys() -> None:
    base = "custom_x5fxray"
    key = f"{base}::USD-OIS"
    payload = json.loads((DATA / "instrument_bond_result.json").read_text())
    payload["measures"] = {key: 1.0}
    result = ValuationResult.from_json(json.dumps(payload))
    assert result.metric_series(base) == [(["USD-OIS"], 1.0)]
    metrics = PortfolioMetrics.from_json(
        json.dumps({
            "aggregated": {
                key: {
                    "metric_id": key,
                    "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                    "currency": "USD",
                    "total": 1.0,
                    "by_entity": {},
                }
            },
            "by_position": {},
        })
    )
    (point,) = metrics.metric_series(base)
    assert point["components"] == ["USD-OIS"]
    assert point["total"] == 1.0
    assert point["by_entity"] == {}
    for values in [result, metrics]:
        with pytest.raises(ValueError, match="noncanonical"):
            values.metric_series("custom_xray")


def test_valuation_concat_unions_metrics_and_preserves_row_order() -> None:
    first_wire = {
        **json.loads((DATA / "instrument_bond_result.json").read_text()),
        "instrument_id": "BOND-1",
        "measures": {"dv01": 20.0},
    }
    second_wire = {
        **first_wire,
        "instrument_id": "BOND-2",
        "measures": {"cs01": 3.5},
    }
    first = ValuationResult.from_json(json.dumps(first_wire))
    second = ValuationResult.from_json(json.dumps(second_wire))
    table = ValuationResult.concat([second, first])
    assert isinstance(table, ArrowTable)
    assert table.column_names() == ["instrument_id", "as_of_date", "pv", "currency", "cs01", "dv01"]
    df = table.to_pandas()
    assert df["instrument_id"].tolist() == ["BOND-2", "BOND-1"]
    assert df["cs01"].iloc[0] == 3.5
    assert df["dv01"].iloc[1] == 20.0
    assert df["cs01"].isna().tolist() == [False, True]
    pl_df = table.to_polars()
    assert pl_df["instrument_id"].to_list() == ["BOND-2", "BOND-1"]
    assert ValuationResult.concat([]).column_names() == table.column_names()[:4]
