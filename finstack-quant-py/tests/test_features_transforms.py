from __future__ import annotations

import datetime
import json
import pickle

import numpy as np
import pandas as pd
import pytest

from finstack_quant.features import (
    PanelTransformResult,
    PanelTransformSpec,
    neutralize,
    risk_scaled_weights,
    rolling_regression,
    transform_cross_sectional,
    transform_panel,
    transform_timeseries,
    transform_timeseries_pairwise,
)


def test_transform_timeseries_and_cross_sectional_entrypoints() -> None:
    values = [12.0, 10.0, 21.0, 20.0]
    entity = ["A", "A", "B", "B"]
    order = ["2026-01-02", "2026-01-01", "2026-01-02", "2026-01-01"]

    returns = transform_timeseries(values, entity, order, "returns", {"periods": 1})
    assert returns[0] == pytest.approx(0.2)
    assert returns[1] is None
    assert returns[2] == pytest.approx(0.05)

    ranks = transform_cross_sectional(
        [1.0, 2.0, 100.0, 5.0],
        ["2026-01-01", "2026-01-01", "2026-01-01", "2026-01-02"],
        "rank",
    )
    assert ranks == [0.0, 0.5, 1.0, 0.0]


def test_transform_entrypoints_accept_expanded_feature_ops() -> None:
    values = [1.0, 2.0, 2.0, 4.0]
    time_key = ["2026-01-01"] * 4

    percentile_rank = transform_cross_sectional(values, time_key, "percentile_rank")
    assert percentile_rank == pytest.approx([0.2, 0.5, 0.5, 0.8])

    buckets = transform_cross_sectional(
        values,
        time_key,
        "quantile_bucket",
        {"buckets": 4},
    )
    assert buckets == [0.0, 1.0, 1.0, 3.0]

    clipped = transform_cross_sectional(
        values,
        time_key,
        "winsorize",
        {"lower": 0.25, "upper": 0.75},
    )
    assert clipped == [1.75, 2.0, 2.0, 2.5]

    weights = transform_cross_sectional(values, time_key, "long_short_weights")
    assert weights == pytest.approx([-0.35714285714285715, -0.07142857142857142, -0.07142857142857142, 0.5])

    filled = transform_cross_sectional(
        [1.0, None, float("nan")],
        ["2026-01-01"] * 3,
        "fill_missing",
        {"value": 7.0},
    )
    assert filled == [1.0, 7.0, 7.0]

    entity = ["A", "A", "A"]
    order = ["2026-01-01", "2026-01-02", "2026-01-03"]
    diff = transform_timeseries([1.0, 3.0, 6.0], entity, order, "diff")
    assert diff == [None, 2.0, 3.0]

    ewma_mean = transform_timeseries(
        [1.0, 3.0, 5.0],
        entity,
        order,
        "ewma_mean",
        {"span": 3.0},
    )
    assert ewma_mean == pytest.approx([1.0, 2.0, 3.5])


@pytest.mark.parametrize("alias", ["clip_by_quantile", "dollar_neutral_weights"])
def test_transform_cross_sectional_rejects_removed_aliases(alias: str) -> None:
    with pytest.raises(ValueError, match=alias):
        transform_cross_sectional([1.0, 2.0], ["2026-01-01"] * 2, alias)


def test_finance_specific_transform_entrypoints() -> None:
    time_key = ["2026-01-01"] * 4
    grouped = transform_cross_sectional(
        [1.0, 3.0, 10.0, 14.0],
        time_key,
        "zscore",
        groups=["tech", "tech", "fin", "fin"],
    )
    assert grouped == pytest.approx([-1.0, 1.0, -1.0, 1.0])

    residual = neutralize(
        [1.0, 2.0, 2.0, 4.0],
        time_key,
        [[0.0, 1.0, 0.0, 1.0]],
    )
    assert residual == pytest.approx([-0.5, -1.0, 0.5, 1.0])

    weights = risk_scaled_weights(
        [1.0, 2.0, 2.0, 4.0],
        time_key,
        [1.0, 2.0, 1.0, 2.0],
    )
    assert weights == pytest.approx([-0.25, -0.25, 0.25, 0.25])

    entity = ["A", "A", "A"]
    order = ["2026-01-01", "2026-01-02", "2026-01-03"]
    beta = transform_timeseries_pairwise(
        [1.0, 2.0, 3.0],
        [1.0, 2.0, 4.0],
        entity,
        order,
        "rolling_beta",
        {"window": 3, "min_periods": 3},
    )
    assert beta[:2] == [None, None]
    # Three-point OLS slope 9/14. The second regression ends with a residual of 1/3.
    assert beta[2] == pytest.approx(0.6428571428571429)

    rolling_residual = rolling_regression(
        [1.0, 2.0, 5.0],
        {"x": [0.0, 1.0, 2.0]},
        entity,
        order,
        {"window": 3, "min_periods": 3},
    ).get_column("residual")
    assert rolling_residual[:2] == [None, None]
    assert rolling_residual[2] == pytest.approx(0.3333333333333333)


def test_pipeline_helper_entrypoints() -> None:
    time_key = ["2026-01-01"] * 3
    cleaned = transform_cross_sectional(
        [1.0, 2.0, 100.0],
        time_key,
        "winsorize",
        {"lower": 0.0, "upper": 0.5},
    )
    assert cleaned == [1.0, 2.0, 2.0]

    normalized = transform_cross_sectional(
        [1.0, 2.0, 100.0],
        time_key,
        "rank",
    )
    assert normalized == [0.0, 0.5, 1.0]

    weights_panel = transform_panel(
        PanelTransformSpec(
            [1.0, 2.0, 100.0],
            [
                {"name": "rank", "family": "cross_sectional", "op": "rank"},
                {
                    "name": "weights",
                    "family": "cross_sectional",
                    "op": "long_short_weights",
                    "input": "rank",
                },
            ],
            time_key=time_key,
        )
    )
    assert weights_panel.get_column("weights") == pytest.approx([-0.5, 0.0, 0.5])

    neutralized = neutralize(
        [1.0, 2.0, 2.0, 4.0],
        ["2026-01-01"] * 4,
        [[0.0, 1.0, 0.0, 1.0]],
        {"output": "zscore"},
    )
    assert neutralized == pytest.approx([
        -0.6324555320336759,
        -1.2649110640673518,
        0.6324555320336759,
        1.2649110640673518,
    ])


def test_transform_panel_from_spec_text() -> None:
    spec = {
        "values": [10.0, 12.0, 20.0, 21.0],
        "entity": ["A", "A", "B", "B"],
        "order": ["2026-01-01", "2026-01-02", "2026-01-01", "2026-01-02"],
        "time_key": ["2026-01-01", "2026-01-02", "2026-01-01", "2026-01-02"],
        "operations": [
            {"name": "ret1", "family": "timeseries", "op": "returns", "params": {"periods": 1}},
            {"name": "rank", "family": "cross_sectional", "op": "rank", "input": "values"},
        ],
    }

    from finstack_quant.features import PanelTransformSpec, transform_panel

    result = json.loads(transform_panel(PanelTransformSpec.from_json(json.dumps(spec))).to_json())
    assert result["columns"][0]["name"] == "ret1"
    assert result["columns"][0]["values"][1] == pytest.approx(0.2)
    assert result["columns"][1]["name"] == "rank"
    assert result["columns"][1]["values"][2] == 1.0


def test_periods_count_finite_observations() -> None:
    entity = ["A"] * 5
    order = ["1", "2", "3", "4", "5"]
    diff = transform_timeseries([10.0, 12.0, 13.0, None, 17.0], entity, order, "diff", {"periods": 2})
    # The None row does not advance the lag: 17 is differenced against 12.
    assert diff == [None, None, 3.0, None, 5.0]
    lag = transform_timeseries([10.0, None, 13.0], entity[:3], order[:3], "lag")
    assert lag == [None, None, 10.0]


def test_unknown_params_and_ops_are_rejected_with_listings() -> None:
    with pytest.raises(ValueError, match="unknown panel transform parameter 'windows'"):
        transform_timeseries([1.0, 2.0], ["A", "A"], ["1", "2"], "rolling_mean", {"windows": 2})
    with pytest.raises(ValueError, match="accepted ops: returns, log_returns"):
        transform_timeseries([1.0], ["A"], ["1"], "not_an_op")
    with pytest.raises(ValueError, match="accepted ops: zscore"):
        transform_cross_sectional([1.0], ["d"], "nope")


def test_op_enums_and_key_coercion() -> None:
    from finstack_quant.features import CrossSectionalOp, PairwiseOp, TimeSeriesOp

    assert TimeSeriesOp.from_name("returns") == TimeSeriesOp.RETURNS
    assert TimeSeriesOp.values()[0] == "returns"
    assert CrossSectionalOp.WINSORIZE.param_keys == ["lower", "upper"]
    assert PairwiseOp.values() == ["rolling_cov", "rolling_corr", "rolling_beta", "ewma_corr"]
    assert repr(TimeSeriesOp.from_name("ewma_vol")) == "TimeSeriesOp.EWMA_VOL"
    with pytest.raises(ValueError, match="accepted ops"):
        TimeSeriesOp.from_name("bogus")
    out = transform_timeseries(
        [100.0, 102.0],
        ["A", "A"],
        [datetime.date(2026, 1, 1), datetime.date(2026, 1, 2)],
        TimeSeriesOp.RETURNS,
    )
    assert out[0] is None
    assert out[1] == pytest.approx(0.02)


def test_op_enums_hash_and_pickle_by_value() -> None:
    from finstack_quant.features import CrossSectionalOp, PairwiseOp, TimeSeriesOp

    for cls in (CrossSectionalOp, PairwiseOp, TimeSeriesOp):
        for name in cls.values():
            op = cls.from_name(name)
            restored = pickle.loads(pickle.dumps(op))  # noqa: S301 - trusted in-process round trip
            assert type(restored) is cls
            assert {op: name}[restored] == name


@pytest.mark.parametrize("nanos", [np.iinfo(np.int64).min + 1, 1, np.iinfo(np.int64).max - 1])
def test_numpy_datetime64_keys_preserve_nanoseconds(nanos: int) -> None:
    order = np.array([nanos + 1, nanos], dtype="datetime64[ns]")
    assert transform_timeseries([2.0, 1.0], ["A", "A"], order, "diff") == [1.0, None]
    assert transform_cross_sectional([1.0, 2.0], order, "rank") == [0.0, 0.0]
    same_time = [order[1], pd.Timestamp(nanos, unit="ns")]
    assert transform_cross_sectional([1.0, 2.0], same_time, "rank") == [0.0, 1.0]


def test_numpy_datetime64_keys_reject_nat_and_mixed_awareness() -> None:
    naive = np.datetime64(1, "ns")
    aware = pd.Timestamp(2, unit="ns", tz="UTC")
    with pytest.raises(ValueError, match="must not contain NaT"):
        transform_timeseries([1.0, 2.0], ["A", "A"], [naive, np.datetime64("NaT", "ns")], "diff")
    for order in ([naive, aware], [aware, naive]):
        with pytest.raises(ValueError, match="must not mix timezone-aware and naive datetimes"):
            transform_timeseries([1.0, 2.0], ["A", "A"], order, "diff")


def test_numpy_datetime64_keys_reject_out_of_range_year_without_wrapping() -> None:
    order = [np.datetime64("10000", "Y")]
    with pytest.raises(ValueError, match="timestamp outside the NumPy nanosecond range"):
        transform_timeseries([1.0], ["A"], order, "diff")


@pytest.mark.parametrize(
    "bad_key",
    [9, 1.5, True, object(), datetime.timedelta(days=2), pd.Timedelta(days=2), datetime.time(9, 30)],
)
def test_non_string_non_date_keys_are_rejected(bad_key: object) -> None:
    """Keys are strings (as in WASM); the binding does not invent a str() coercion.

    Durations and times have an ``isoformat`` too, but their text does not sort
    chronologically (``P10D`` sorts before ``P2D``), so they are rejected.
    """
    from finstack_quant.features import PanelTransformSpec, transform_panel

    with pytest.raises(TypeError, match="order entries must be str, datetime or date"):
        transform_timeseries([1.0, 2.0], ["A", "A"], ["x", bad_key], "diff")
    ops = [{"name": "d", "family": "timeseries", "op": "diff"}]
    with pytest.raises(TypeError, match="order entries must be str, datetime or date"):
        transform_panel({"values": [1.0, 2.0], "operations": ops, "entity": ["A", "A"], "order": ["x", bad_key]})
    with pytest.raises(TypeError, match="order entries must be str, datetime or date"):
        PanelTransformSpec([1.0, 2.0], ops, entity=["A", "A"], order=["x", bad_key])


def test_transform_panel_typed_twin() -> None:
    from finstack_quant.features import PanelTransformResult, PanelTransformSpec, transform_panel

    spec = PanelTransformSpec(
        [10.0, 12.0, 20.0, 21.0],
        [{"name": "rank", "family": "cross_sectional", "op": "rank"}],
        time_key=["1", "2", "1", "2"],
    )
    result = transform_panel(spec)
    assert isinstance(result, PanelTransformResult)
    assert result.columns == ["rank"]
    assert result.get_column("rank") == [0.0, 0.0, 1.0, 1.0]
    assert transform_panel(PanelTransformSpec.from_json(spec.to_json())).to_json() == result.to_json()
    with pytest.raises(TypeError, match="expected PanelTransformSpec or dict"):
        transform_panel(spec.to_json())
    assert pickle.loads(pickle.dumps(result)).columns == ["rank"]  # noqa: S301 - trusted in-process round trip
    with pytest.raises(KeyError):
        result.get_column("missing")
    pd = pytest.importorskip("pandas")
    frame = result.to_pandas(index=pd.Index([10, 11, 12, 13]))
    assert list(frame.index) == [10, 11, 12, 13]
    pl = pytest.importorskip("polars")
    pa = pytest.importorskip("pyarrow")
    assert result.to_polars().equals(pl.DataFrame(result))
    assert result.to_pyarrow().equals(pa.table(result))
    assert result.to_arrow().column_names() == ["rank"]


def test_transform_panel_dict_and_loader_share_rust_validation() -> None:
    from finstack_quant.features import PanelTransformSpec, transform_panel

    ops = [{"name": "r", "family": "cross_sectional", "op": "rank"}]
    bad = {"values": [1.0, 3.0], "time_key": ["d", "d"], "operations": ops, "bogus": 1}
    with pytest.raises(ValueError, match=r"^invalid panel transform spec: unknown field `bogus`") as from_dict:
        transform_panel(bad)
    with pytest.raises(ValueError, match="unknown field `bogus`") as from_json:
        transform_panel(PanelTransformSpec.from_json(json.dumps(bad)))
    # Same serde message after each route's own prefix; the JSON-text loader adds the parse position.
    detail = str(from_dict.value).removeprefix("invalid panel transform spec: ")
    assert str(from_json.value).startswith(
        f"Validation error: invalid PanelTransformSpec JSON: {detail} at line 1 column "
    )
    with pytest.raises(TypeError, match="expected PanelTransformSpec or dict"):
        transform_panel(json.dumps(bad))
    with pytest.raises(ValueError, match="missing field `values`"):
        transform_panel({"time_key": ["d"], "operations": ops})
    # NaN still marks a missing value on the dict path.
    assert (
        transform_panel({"values": [1.0, float("nan"), 3.0], "time_key": ["d"] * 3, "operations": ops}).get_column("r")[
            1
        ]
        is None
    )


def test_operation_enum_families_match_their_string_inputs() -> None:
    from finstack_quant.features import CrossSectionalOp, PairwiseOp, TimeSeriesOp

    cases = [
        (
            transform_timeseries,
            ([1.0, 3.0], ["A"] * 2, ["1", "2"]),
            TimeSeriesOp.DIFF,
            CrossSectionalOp.RANK,
            None,
        ),
        (transform_cross_sectional, ([1.0, 3.0], ["d"] * 2), CrossSectionalOp.RANK, TimeSeriesOp.DIFF, None),
        (
            transform_timeseries_pairwise,
            ([1.0, 3.0], [2.0, 6.0], ["A"] * 2, ["1", "2"]),
            PairwiseOp.ROLLING_CORR,
            TimeSeriesOp.DIFF,
            {"window": 2},
        ),
    ]
    for transform, args, operation, wrong_family, params in cases:
        assert transform(*args, operation, params) == transform(*args, operation.name, params)
        with pytest.raises(TypeError, match="corresponding operation enum"):
            transform(*args, wrong_family, params)


def test_slice_47_retired_names_and_validation_contracts() -> None:
    import finstack_quant.features as features_mod
    from finstack_quant.features import CrossSectionalOp

    for retired in (
        "transform_cross_sectional_grouped",
        "rank_to_weights",
        "neutralize_and_zscore",
    ):
        assert not hasattr(features_mod, retired)

    with pytest.raises(TypeError):
        transform_cross_sectional(  # type: ignore[misc]
            [1.0, 3.0],
            ["d", "d"],
            "zscore",
            None,
            ["g1", "g2"],
        )

    assert transform_cross_sectional(
        [1.0, 3.0, 10.0, 14.0],
        ["d"] * 4,
        CrossSectionalOp.ZSCORE,
        groups=["tech", "tech", "fin", "fin"],
    ) == pytest.approx([-1.0, 1.0, -1.0, 1.0])

    with pytest.raises(ValueError, match="fit_intercept"):
        neutralize(
            [1.0, 2.0, 4.0],
            ["d"] * 3,
            [[0.0, 1.0, 2.0]],
            {"fit_intercept": False, "output": "zscore"},
        )
    for bad_params in ({"output": "unknown"}, {"output": None}):
        with pytest.raises(ValueError, match="output"):
            neutralize([1.0, 2.0, 4.0], ["d"] * 3, [[0.0, 1.0, 2.0]], bad_params)

    with pytest.raises(ValueError, match="params"):
        PanelTransformSpec.from_json(
            json.dumps({
                "values": [1.0, 2.0],
                "entity": ["A", "A"],
                "order": ["1", "2"],
                "operations": [{"name": "m", "family": "timeseries", "op": "lag", "params": None}],
            })
        )
    with pytest.raises(ValueError, match="window"):
        transform_timeseries([1.0, 2.0], ["A", "A"], ["1", "2"], "rolling_mean", {"window": None})

    with pytest.raises(ValueError, match="length mismatch"):
        transform_panel(PanelTransformSpec([], [], entity=["A"], order=[], time_key=[]))
    with pytest.raises(ValueError, match="length mismatch"):
        transform_panel(
            PanelTransformSpec(
                [1.0, 2.0],
                [{"name": "lag", "family": "timeseries", "op": "lag"}],
                entity=["A", "A"],
                order=["1", "2"],
                time_key=["d"],
            )
        )

    assert transform_cross_sectional(
        [1.0, 2.0],
        ["d", "d"],
        "quantile_bucket",
        {"buckets": 2**32 - 1},
    ) == [0.0, float(2**32 - 2)]
    with pytest.raises(ValueError, match="portable"):
        transform_cross_sectional(
            [1.0, 2.0],
            ["d", "d"],
            "quantile_bucket",
            {"buckets": 2**32},
        )

    for bad_result in (
        {"columns": [{"name": "a", "values": [1.0]}, {"name": "b", "values": [1.0, 2.0]}]},
        {"columns": [{"name": "a", "values": [1.0]}, {"name": "a", "values": [2.0]}]},
        {"columns": [{"name": "   ", "values": [1.0]}]},
        {"columns": [{"name": "values", "values": [1.0]}]},
    ):
        with pytest.raises(ValueError, match="panel transform result column"):
            PanelTransformResult.from_json(json.dumps(bad_result))
