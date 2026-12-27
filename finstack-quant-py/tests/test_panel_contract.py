"""Run the Rust panel admission and projection fixtures through the public Python surface."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant import econ, features

ENGINE = Path(__file__).resolve().parents[2] / "finstack-quant"
DATA = ENGINE / "features/tests/data"


def test_frozen_panel_snapshot_isolated_across_readers() -> None:
    values = [None, 3.0, 1.0, 2.0]
    keys = ["day", "day", "day", "day"]
    operations = [
        {"family": "cross_sectional", "name": "rank", "op": "rank"},
        {"family": "cross_sectional", "name": "weights", "op": "long_short_weights", "input": "rank"},
    ]
    spec = features.PanelTransformSpec(values, operations, time_key=keys)
    values.clear()
    keys.clear()
    operations.clear()
    spec.values.clear()
    with ThreadPoolExecutor(max_workers=4) as pool:
        results = list(pool.map(features.transform_panel, [spec] * 12))
    del spec
    for result in results:
        assert result.columns == ["rank", "weights"]
        assert result.get_column("rank") == [None, 1.0, 0.0, 0.5]
        assert result.get_column("weights") == [None, 0.5, -0.5, 0.0]


@pytest.mark.parametrize(
    "raw", ["{", '{"values":[],"values":[],"operations":[]}', '{"values":[],"operations":[],"extra":0}']
)
def test_raw_panel_rejects_malformed_duplicate_and_unknown_fields(raw: str) -> None:
    with pytest.raises(ValueError, match="invalid PanelTransformSpec JSON"):
        features.PanelTransformSpec.from_json(raw)


@pytest.mark.parametrize("case", json.loads((DATA / "panel_admission.json").read_text()), ids=lambda case: case["id"])
def test_panel_admission(case: dict[str, Any]) -> None:
    spec = case["spec"]
    document = json.dumps(spec)
    if not case["valid"]:
        with pytest.raises(ValueError, match=r"[Vv]alidation|panel"):
            features.transform_panel(spec)
        with pytest.raises(ValueError, match=r"[Vv]alidation|panel"):
            features.transform_panel(features.PanelTransformSpec.from_json(document))
        return
    for result in (
        features.transform_panel(spec),
        features.transform_panel(features.PanelTransformSpec.from_json(document)),
    ):
        if case["expected"]:
            assert result.columns == ["y"]
            if case["id"] in ("ewma_vol-valid", "ewma_zscore-valid"):
                missing, value = result.get_column("y")
                assert missing is None
                assert value == pytest.approx(case["expected"][1], rel=2e-15, abs=0), case["id"]
            else:
                assert result.get_column("y") == case["expected"], case["id"]
        else:
            assert result.columns == []


def test_panel_result_restoration_and_optional_groups() -> None:
    assert features.transform_cross_sectional([1, 3], ["t", "t"], "rank", groups=None) == [0, 1]
    for columns in (
        [{"name": " ", "values": [1]}],
        [{"name": "values", "values": [1]}],
        [{"name": "a", "values": [1]}, {"name": "a", "values": [2]}],
        [{"name": "a", "values": [1]}, {"name": "b", "values": [1, None]}],
    ):
        with pytest.raises(ValueError, match="column"):
            features.PanelTransformResult.from_json(json.dumps({"columns": columns}))
    result = features.PanelTransformResult.from_json('{"columns":[{"name":"a","values":[null,1,null]}]}')
    assert result.get_column("a") == [None, 1, None]


def test_grouped_operations_and_rank_weights() -> None:
    times = ["t1", "t1", "t1", "t1"]
    groups = ["g1", "g2", "g1", "g2"]
    for case in json.loads((DATA / "grouped_projection.json").read_text()):
        for operation, expected in case["grouped"].items():
            params = {"buckets": 2} if operation == "quantile_bucket" else {}
            result = features.transform_cross_sectional(case["values"], times, operation, params, groups=groups)
            assert result == expected, (case["id"], operation)
        panel = features.transform_panel({
            "values": case["values"],
            "time_key": times,
            "operations": [
                {"family": "cross_sectional", "name": "rank", "op": "rank"},
                {"family": "cross_sectional", "name": "weights", "op": "long_short_weights", "input": "rank"},
            ],
        })
        assert panel.columns == ["rank", "weights"]
        assert panel.get_column("rank") == case["rank"], case["id"]
        for cell, target in zip(panel.get_column("weights"), case["weights"], strict=True):
            if target is None or target == 0:
                assert cell == target, case["id"]
            else:
                assert cell == pytest.approx(target, rel=2e-15, abs=0), case["id"]


def test_finite_and_exact_period_lags() -> None:
    for case in json.loads((ENGINE / "test-utils/data/five_period_lags.json").read_text()):
        values = case["values"]
        ids = case["ids"]
        lag = features.transform_timeseries(values, ["A"] * len(ids), ids, "lag", {"periods": case["lag"]})
        assert lag == case["observation"], case["id"]
        panel = econ.sample({
            "names": ["x"],
            "units": ["USD"],
            "peers": ["A"],
            "data_cutoff": 10,
            "as_of": 10,
            "lag": case["lag"],
            "lead": 1,
            "rows": [
                {
                    "id": identifier,
                    "entity": "A",
                    "period": period,
                    "period_end": period,
                    "available": period,
                    "revision": 1,
                    "values": [value],
                }
                for identifier, period, value in zip(ids, case["periods"], values, strict=True)
            ],
        })
        assert [row["id"] for row in panel["rows"]] == ids, case["id"]
        assert [row[0] for row in panel["lags"]] == case["calendar"], case["id"]
        assert [row[0] for row in panel["lag_reasons"]] == case["reasons"], case["id"]


def test_neutralization_orthogonal_signals_and_exact_fit() -> None:
    for values, x, raw, standard in (
        (
            [1e15, 1000000000000003.0, 1e15],
            [-1, 0, 1],
            [-1, 2, -1],
            [-0.7071067811865476, 1.4142135623730951, -0.7071067811865476],
        ),
        ([3, 5, 7], [1, 2, 3], [0, 0, 0], [0, 0, 0]),
        (
            [-1.000244140625, 0.999755859375, -0.999755859375, 1.000244140625],
            [-1, 1, -1, 1],
            [-0.000244140625, -0.000244140625, 0.000244140625, 0.000244140625],
            [-1, -1, 1, 1],
        ),
    ):
        times = ["d"] * len(x)
        assert features.neutralize(values, times, [x]) == pytest.approx(raw, abs=1e-12)
        assert features.neutralize(values, times, [x], {"output": "zscore"}) == pytest.approx(standard, abs=1e-12)
        # A date without a complete row has nothing to fit, so it stays missing.
        missing = [None] * len(x)
        dates = ["c"] * len(x) + times
        for params, expected in ((None, raw), ({"output": "zscore"}, standard)):
            result = features.neutralize(values * 2, dates, [missing + x], params)
            assert result[: len(x)] == missing
            assert result[len(x) :] == pytest.approx(expected, abs=1e-12)
    for output in ("residual", "zscore"):
        with pytest.raises(ValueError, match=r"singular|rank"):
            features.neutralize([1, 2, 3], ["d", "d", "d"], [[1, 2, 3], [1, 2, 3]], {"output": output})
    with pytest.raises(ValueError, match="fit_intercept"):
        features.neutralize([1, 2, 3], ["d", "d", "d"], [[1, 2, 3]], {"output": "zscore", "fit_intercept": False})
