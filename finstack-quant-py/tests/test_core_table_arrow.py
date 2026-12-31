"""Structural and behavioral tests for ``finstack_quant.core.table``.

Verifies ``ArrowTable`` and ``LabeledSeries``: Arrow PyCapsule stream and
schema exports (``__arrow_c_stream__``, ``__arrow_c_schema__``), zero-copy
``pyarrow`` / ``polars`` interoperability, native pandas conversion when
``pyarrow`` is unavailable, IPC/pickle persistence, dict-like indexing on
``LabeledSeries``, and HTML notebook rendering.
"""

from __future__ import annotations

from datetime import date
from decimal import Decimal, localcontext
import math
import pickle
import sys

import numpy as np
import pandas as pd
import polars as pl
import pyarrow as pa
import pytest

import finstack_quant.core.table as table_module
from finstack_quant.core.table import ArrowTable, LabeledSeries


def test_table_module_exports_expected_classes() -> None:
    """The ``finstack_quant.core.table`` module exports ``ArrowTable`` and ``LabeledSeries``."""
    assert table_module.__all__ == ["ArrowTable", "LabeledSeries"]
    assert table_module.ArrowTable is ArrowTable
    assert table_module.LabeledSeries is LabeledSeries


def test_table_module_reports_qualified_package() -> None:
    """The submodule is registered under the ``finstack_quant.core`` package."""
    assert table_module.__package__ == "finstack_quant.core.table"
    assert table_module.__name__ == "finstack_quant.core.table"


def test_arrow_table_has_expected_methods() -> None:
    """``ArrowTable`` exposes row/column/schema/dict/records/capsule accessors."""
    for name in (
        "num_rows",
        "num_columns",
        "shape",
        "column_names",
        "schema",
        "to_dict",
        "to_records",
        "to_pandas",
        "to_polars",
        "to_pyarrow",
        "__arrow_c_stream__",
        "__arrow_c_schema__",
        "_repr_html_",
        "__repr__",
    ):
        assert hasattr(ArrowTable, name), f"ArrowTable missing `{name}`"


def test_arrow_table_module_and_name() -> None:
    """``ArrowTable`` and ``LabeledSeries`` report their canonical module path."""
    assert ArrowTable.__module__ == "finstack_quant.core.table"
    assert ArrowTable.__name__ == "ArrowTable"
    assert LabeledSeries.__module__ == "finstack_quant.core.table"
    assert LabeledSeries.__name__ == "LabeledSeries"


def test_arrow_table_class_docstring_cites_pycapsule_spec() -> None:
    """The class docs point readers at the Arrow PyCapsule interface spec."""
    doc = ArrowTable.__doc__ or ""
    assert "PyCapsule" in doc


def test_arrow_c_stream_docstring_mentions_capsule_name_and_schema_arg() -> None:
    """``__arrow_c_stream__`` documents the capsule name and ``requested_schema``."""
    doc = ArrowTable.__arrow_c_stream__.__doc__ or ""
    assert "arrow_array_stream" in doc
    assert "requested_schema" in doc


def test_arrow_table_has_no_python_constructor() -> None:
    """``ArrowTable`` is only producible from Rust or :meth:`from_ipc`."""
    with pytest.raises(TypeError):
        ArrowTable()


def test_arrow_table_shape_schema_dict_records_and_html() -> None:
    """``ArrowTable`` supports ``shape``, ``__arrow_c_schema__``, ``to_dict``, ``to_records``, and ``_repr_html_``."""
    s = LabeledSeries(["A&B", "<C>"], [1.25, 2.5], name="val<x>", index_name="key&1")
    at = s.to_arrow()
    assert at.shape == (2, 2)
    assert (at.num_rows, at.num_columns) == (2, 2)
    assert at.column_names() == ["key&1", "val<x>"]

    pa_schema = pa.schema(at)
    assert pa_schema.names == ["key&1", "val<x>"]
    assert at.to_dict() == {"key&1": ["A&B", "<C>"], "val<x>": [1.25, 2.5]}
    assert at.to_records() == [
        {"key&1": "A&B", "val<x>": 1.25},
        {"key&1": "<C>", "val<x>": 2.5},
    ]

    html = at._repr_html_()
    assert "&amp;" in html
    assert "&lt;C&gt;" in html
    assert "val&lt;x&gt;" in html
    assert "2 rows &times; 2 columns" in html


def test_arrow_table_html_truncates_over_25_rows() -> None:
    """``_repr_html_`` truncates large tables to head + ellipsis + tail."""
    labels = [f"k{i:02d}" for i in range(30)]
    values = [float(i) for i in range(30)]
    at = LabeledSeries(labels, values, name="metric").to_arrow()
    html = at._repr_html_()
    assert "<td>k00</td>" in html
    assert "<td>k09</td>" in html
    assert "<td>...</td>" in html
    assert "<td>k29</td>" in html
    assert "<td>k15</td>" not in html
    assert "30 rows &times; 2 columns" in html


def test_arrow_table_to_pandas_without_pyarrow(monkeypatch: pytest.MonkeyPatch) -> None:
    """Pandas conversion is identical when ``pyarrow`` is not importable."""
    series_pop = LabeledSeries(["FUND", "BENCH"], [1.25, 0.75], name="sharpe", index_name="ticker")
    series_null = LabeledSeries(["FUND", "BENCH"], [1.25, None], name="sharpe", index_name="ticker")
    series_empty = LabeledSeries([], [], name="sharpe", index_name="ticker")

    for src in (series_pop, series_null, series_empty):
        at = src.to_arrow()
        expected = at.to_pandas()
        with monkeypatch.context() as patch:
            patch.setitem(sys.modules, "pyarrow", None)
            pd.testing.assert_frame_equal(at.to_pandas(), expected, check_dtype=True)


def _native_arrow_table(table: pa.Table) -> ArrowTable:
    sink = pa.BufferOutputStream()
    with pa.ipc.new_stream(sink, table.schema) as stream:
        stream.write_table(table)
    return ArrowTable.from_ipc(sink.getvalue().to_pybytes())


def test_arrow_ipc_and_stream_keep_nested_metadata_and_empty_nullable_fields() -> None:
    schema = pa.schema(
        [
            pa.field("label", pa.string(), metadata={b"finstack:metadata": b'{"tags":[null,{"code":"A"}]}'}),
            pa.field("units", pa.int64()),
            pa.field("available", pa.bool_()),
            pa.field("as_of", pa.date32()),
            pa.field("count", pa.uint32()),
            pa.field("value", pa.float64()),
        ],
        metadata={b"finstack:metadata": b'{"tags":{"source":null}}'},
    )
    empty = _native_arrow_table(schema.empty_table())
    for table in (empty, ArrowTable.from_ipc(empty.to_ipc())):
        assert pa.table(table).schema.equals(schema, check_metadata=True)
        assert table.num_rows == 0
        assert table.to_polars().dtypes == [pl.String, pl.Int64, pl.Boolean, pl.Date, pl.UInt32, pl.Float64]
        assert list(table.to_pandas().columns) == schema.names


def test_host_conversions_distinguish_nan_null_and_signed_zero() -> None:
    table = _native_arrow_table(
        pa.table({
            "label": ["", None, "東京", "é", "a"],
            "units": pa.array([-9223372036854775808, None, 9007199254740993, 0, 9223372036854775807], pa.int64()),
            "value": [math.nan, None, -0.0, math.inf, -math.inf],
        })
    )
    restored = ArrowTable.from_ipc(table.to_ipc())
    pandas = restored.to_pandas()
    for columns, missing in (
        (pa.table(restored).to_pydict(), None),
        (restored.to_polars().to_dict(as_series=False), None),
        (restored.to_dict(), None),
        (pandas, pd.NA),
    ):
        assert list(columns["label"]) == ["", missing, "東京", "é", "a"]
        assert list(columns["units"]) == [-9223372036854775808, missing, 9007199254740993, 0, 9223372036854775807]
        values = columns["value"]
        assert math.isnan(values[0])
        assert values[1] is missing
        assert values[2] == 0.0
        assert math.copysign(1.0, values[2]) == -1.0
        assert values[3] == math.inf
        assert values[4] == -math.inf


def test_arrow_table_native_exports_preserve_scalars(monkeypatch: pytest.MonkeyPatch) -> None:
    """All three native exports preserve scale, precision, dates, and nulls."""
    large_signed = 2**53 + 1
    large_unsigned = 2**64 - 1
    decimal128 = Decimal("-123456789012345678901234567890.2300")
    decimal256 = Decimal("12345678901234567890123456789012345678901234567890.0200")
    negative_scale = Decimal("-7.12E+4")
    first_day = date(1969, 12, 8)
    second_day = date(2025, 4, 2)
    arrow = pa.table({
        "signed": pa.array([large_signed, None], type=pa.int64()),
        "unsigned": pa.array([None, large_unsigned], type=pa.uint64()),
        "text": pa.array(["São Paulo", None], type=pa.large_string()),
        "flag": pa.array([True, None], type=pa.bool_()),
        "date32": pa.array([first_day, None], type=pa.date32()),
        "date64": pa.array([None, second_day], type=pa.date64()),
        "decimal128": pa.array([decimal128, None], type=pa.decimal128(38, 4)),
        "decimal256": pa.array([None, decimal256], type=pa.decimal256(76, 4)),
        "negative_scale": pa.array([None, negative_scale], type=pa.decimal128(3, -2)),
        "Float32": pa.array([float("nan"), None], type=pa.float32()),
        "Float64": pa.array([None, 2.5], type=pa.float64()),
        "null": pa.nulls(2),
    })
    table = _native_arrow_table(arrow)

    expected = arrow.to_pydict()
    expected.pop("Float32")
    frame_with_pyarrow = table.to_pandas()
    monkeypatch.setitem(sys.modules, "pyarrow", None)
    with localcontext() as context:
        context.prec = 3
        frame = table.to_pandas()
        cols = table.to_dict()
        rows = table.to_records()

    pd.testing.assert_frame_equal(frame, frame_with_pyarrow, check_dtype=True)
    assert {name: cols[name] for name in expected} == expected
    assert [{name: row[name] for name in expected} for row in rows] == [
        dict(zip(expected, values, strict=True)) for values in zip(*expected.values(), strict=True)
    ]
    assert frame["signed"].iloc[0] == large_signed
    assert frame["signed"].iloc[1] is pd.NA
    assert frame["unsigned"].iloc[0] is pd.NA
    assert frame["unsigned"].iloc[1] == large_unsigned
    assert frame["text"].tolist() == ["São Paulo", pd.NA]
    assert frame["flag"].tolist() == [True, pd.NA]
    assert frame["decimal128"].iloc[0].as_tuple() == decimal128.as_tuple()
    assert frame["decimal256"].iloc[1].as_tuple() == decimal256.as_tuple()
    assert cols["decimal128"][0].as_tuple() == decimal128.as_tuple()
    assert rows[1]["decimal256"].as_tuple() == decimal256.as_tuple()
    assert rows[1]["negative_scale"].as_tuple() == negative_scale.as_tuple()
    assert frame["date32"].tolist() == [first_day, None]
    assert frame["date64"].tolist() == [None, second_day]
    assert frame["Float32"].dtype == pd.Float32Dtype()
    assert math.isnan(frame["Float32"].iloc[0])
    assert frame["Float32"].iloc[1] is pd.NA
    assert math.isnan(cols["Float32"][0])
    assert rows[1]["Float32"] is None
    assert frame["Float64"].iloc[0] is pd.NA
    assert frame["Float64"].iloc[1] == 2.5


@pytest.mark.parametrize("method", ["to_pandas", "to_dict", "to_records"])
def test_arrow_table_native_exports_reject_unsupported_types(method: str) -> None:
    """Native exports fail clearly instead of producing a placeholder or another dtype."""
    arrow = pa.table({"nested": pa.array([], type=pa.list_(pa.int64()))})
    table = _native_arrow_table(arrow)
    with pytest.raises(TypeError, match="native Arrow export does not support List"):
        getattr(table, method)()
    assert table.to_pyarrow().equals(arrow)


def test_arrow_table_native_exports_preserve_duplicate_names_where_representable() -> None:
    """Pandas keeps both columns when a repeated name would overwrite a dictionary entry."""
    table = _native_arrow_table(pa.table([[1], [2]], names=["value", "value"]))
    frame = table.to_pandas()
    assert frame.columns.tolist() == ["value", "value"]
    assert frame.iloc[0].tolist() == [1, 2]
    with pytest.raises(ValueError, match="requires unique column names"):
        table.to_dict()
    with pytest.raises(ValueError, match="requires unique column names"):
        table.to_records()


def test_labeled_series_dtypes_and_empty() -> None:
    """``LabeledSeries`` infers and honors ``float64``, nullable ``float64``, ``int64``, and empty inputs."""
    f_series = LabeledSeries(["a", "b"], [1.0, 2.5], name="x", index_name="id")
    assert f_series.name == "x"
    assert f_series.index_name == "id"
    assert f_series.index == ["a", "b"]
    assert f_series.to_arrow().schema() == [("id", "Utf8", False), ("x", "Float64", False)]

    nf_series = LabeledSeries(["a", "b", "c"], [1.0, None, float("nan")], name="x")
    assert nf_series.to_arrow().schema() == [("label", "Utf8", False), ("x", "Float64", True)]
    nullable_floats = nf_series.to_pandas()
    assert nullable_floats.dtype == pd.Float64Dtype()
    assert nullable_floats["b"] is pd.NA
    assert math.isnan(nullable_floats["c"])
    assert nullable_floats.isna().tolist() == [False, True, False]

    i_series = LabeledSeries(["a", "b", "c"], [10, None, -3], name="days")
    assert i_series.to_arrow().schema() == [("label", "Utf8", False), ("days", "Int64", True)]
    assert i_series.to_pandas().dtype == pd.Int64Dtype()
    assert i_series["a"] == 10
    assert i_series["b"] is None

    i_non_null = LabeledSeries(["a", "b"], [1, 2], name="days")
    np_int = i_non_null.to_numpy()
    assert np_int.dtype == np.int64
    assert list(np_int) == [1, 2]

    np_obj = i_series.to_numpy()
    assert np_obj.dtype == object
    assert list(np_obj) == [10, None, -3]

    f_forced = LabeledSeries(["a", "b"], [1, 2], dtype="float64")
    assert f_forced.to_arrow().schema() == [("label", "Utf8", False), ("value", "Float64", False)]

    empty = LabeledSeries([], [], name="m")
    assert len(empty) == 0
    assert empty.to_list() == []
    assert empty.to_pandas().empty


def test_labeled_series_validation_errors() -> None:
    """``LabeledSeries`` rejects booleans, mismatched lengths, and invalid dtypes cleanly."""
    with pytest.raises(ValueError, match="equal length"):
        LabeledSeries(["a"], [1.0, 2.0])
    with pytest.raises(ValueError, match="unsupported dtype"):
        LabeledSeries(["a"], [1.0], dtype="decimal")
    with pytest.raises(TypeError, match="booleans"):
        LabeledSeries(["a"], [True])
    with pytest.raises(TypeError, match="booleans"):
        LabeledSeries(["a"], [np.bool_(False)])
    with pytest.raises(TypeError, match="int64"):
        LabeledSeries(["a"], [1.5], dtype="int64")
    with pytest.raises(TypeError):
        LabeledSeries(["a"], "not-numbers")


def test_labeled_series_mapping_protocol_and_exports() -> None:
    """``LabeledSeries`` implements dict-like indexing and host conversions."""
    s = LabeledSeries(["FUND", "BENCH"], [1.5, None], name="calmar", index_name="ticker")

    assert len(s) == 2
    assert "FUND" in s
    assert "BENCH" in s
    assert "MISSING" not in s
    assert 123 not in s
    assert s["FUND"] == 1.5
    assert s["BENCH"] is None
    with pytest.raises(KeyError):
        _ = s["MISSING"]
    assert s.get("FUND") == 1.5
    assert s.get("BENCH", -1.0) is None
    assert s.get("MISSING") is None
    assert s.get("MISSING", -1.0) == -1.0

    assert s.keys() == ["FUND", "BENCH"]
    assert s.to_list() == [1.5, None]
    assert s.to_list() == [1.5, None]
    assert s.items() == [("FUND", 1.5), ("BENCH", None)]
    assert list(s) == ["FUND", "BENCH"]
    assert s.to_dict() == {"FUND": 1.5, "BENCH": None}

    np_arr = s.to_numpy()
    assert np_arr[0] == 1.5
    assert math.isnan(np_arr[1])

    pd_s = s.to_pandas()
    assert isinstance(pd_s, pd.Series)
    assert pd_s.name == "calmar"
    assert list(pd_s.index) == ["FUND", "BENCH"]
    assert pd_s["FUND"] == 1.5
    assert pd_s["BENCH"] is pd.NA

    pl_df = s.to_polars()
    assert isinstance(pl_df, pl.DataFrame)
    assert pl_df.columns == ["ticker", "calmar"]
    assert pl_df.equals(pl.DataFrame(s))

    pa_tbl = s.to_pyarrow()
    assert pa_tbl.equals(pa.table(s))
    assert pa.schema(s).names == ["ticker", "calmar"]
    assert "calmar" in (s._repr_html_() or "")


def test_labeled_series_ipc_and_pickle_roundtrip() -> None:
    """``LabeledSeries`` round-trips through Arrow IPC bytes and pickle (including ``NaN`` and ``None``)."""
    for orig in (
        LabeledSeries(["A", "B"], [1.25, 2.5], name="sharpe", index_name="ticker"),
        LabeledSeries(["A", "B", "C"], [1.0, None, float("nan")], name="sortino", index_name="ticker"),
        LabeledSeries(["A", "B"], [42, None], name="duration", index_name="ticker"),
    ):
        rebuilt_ipc = LabeledSeries.from_ipc(orig.to_ipc())
        assert rebuilt_ipc == orig
        rebuilt_pickle = pickle.loads(pickle.dumps(orig))  # noqa: S301
        assert rebuilt_pickle == orig


def test_duplicate_labels_preserve_rows_but_reject_ambiguous_mapping() -> None:
    """Duplicate rows remain available through ordered exports and IPC."""
    source = LabeledSeries(["A", "A", "B"], [1, 2, None])
    for series in (source, LabeledSeries.from_ipc(source.to_ipc())):
        assert series.items() == [("A", 1), ("A", 2), ("B", None)]
        assert series["B"] is None
        assert series.get("C", 42) == 42
        with pytest.raises(KeyError):
            _ = series["C"]
        with pytest.raises(ValueError, match="duplicate"):
            _ = series["A"]
        with pytest.raises(ValueError, match="duplicate"):
            series.get("A", 42)
        with pytest.raises(ValueError, match="duplicate"):
            series.to_dict()


def test_duplicate_native_series_cannot_be_collapsed_by_json_bridge() -> None:
    """Repeated Merton horizons preserve both rows, including after IPC."""
    from finstack_quant.core.config import FinstackConfig
    from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel

    result = MertonModel(
        100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ).default_probabilities([1.0, 1.0])
    restored = LabeledSeries.from_ipc(result.to_ipc())
    assert len(restored) == 2
    assert restored.items() == result.items()
    with pytest.raises(ValueError, match="duplicate"):
        FinstackConfig().set_extension("series", restored)
