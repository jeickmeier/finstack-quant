"""Exact ordering, key admission and restoration under FEATURES-001 through FEATURES-003."""

import datetime as dt
import json

import numpy as np
import pandas as pd
import polars as pl
import pytest

from finstack_quant import features


@pytest.mark.parametrize(
    "mixed",
    [
        ["2026-01-01", dt.date(2026, 1, 1)],
        [dt.datetime(2026, 1, 1), "2026-01-01T00:00:00.000000000"],
        [dt.date(2026, 1, 1), dt.datetime(2026, 1, 1)],
        [np.datetime64(1, "ns"), dt.date(1970, 1, 1)],
    ],
)
def test_key_representations_cannot_mix_within_a_column(mixed: list[object]) -> None:
    with pytest.raises(ValueError, match="entity must not mix"):
        features.transform_timeseries([1, 2], mixed, ["a", "b"], "lag")
    with pytest.raises(ValueError, match="order must not mix"):
        features.PanelTransformSpec([1, 2], [], order=mixed)
    with pytest.raises(ValueError, match="time_key must not mix"):
        features.transform_panel({"values": [1, 2], "time_key": mixed, "operations": []})
    with pytest.raises(ValueError, match="groups must not mix"):
        features.transform_cross_sectional([1, 2], ["t", "t"], "rank", groups=mixed)


@pytest.mark.parametrize("unit", ["ps", "fs", "as"])
def test_subnanosecond_timestamps_are_rejected_instead_of_colliding(unit: str) -> None:
    with pytest.raises(ValueError, match="whole nanoseconds"):
        features.transform_cross_sectional([1, 2], [np.datetime64(0, unit), np.datetime64(1, unit)], "rank")


def test_scaled_numpy_timestamp_overflow_is_a_validation_failure() -> None:
    # Multiplication by the 2 us unit overflows NumPy's signed 64-bit count.
    with pytest.raises(ValueError, match="years 0001 through 9999"):
        features.transform_timeseries([1], ["a"], [np.datetime64(9223372036854775807, "2us")], "lag")


def test_exact_nanoseconds_include_pre_epoch_and_scaled_numpy_ticks() -> None:
    # -1000 ps is the last ns of 1969. A tick of 10 ns is 10 ns past midnight.
    keys = [np.datetime64(-1000, "ps"), np.datetime64(1, "10ns")]
    spec = features.PanelTransformSpec([1, 2], [], order=keys)
    assert json.loads(spec.to_json())["order"] == ["1969-12-31T23:59:59.999999999", "1970-01-01T00:00:00.000000010"]


@pytest.mark.parametrize("zone", [None, "America/Toronto"])
def test_polars_neighboring_nanoseconds_remain_separate(zone: str | None) -> None:
    order = pl.Series([2, 1], dtype=pl.Datetime("ns", zone))
    assert features.transform_timeseries([5, 3], ["a", "a"], order, "diff") == [2, None]
    assert features.transform_cross_sectional([5, 3], order, "rank") == [0, 0]
    spec = features.PanelTransformSpec([5, 3], [], order=order)
    expected = (
        ["1970-01-01T00:00:00.000000002", "1970-01-01T00:00:00.000000001"]
        if zone is None
        else ["1970-01-01T00:00:00.000000002+00:00", "1970-01-01T00:00:00.000000001+00:00"]
    )
    assert json.loads(spec.to_json())["order"] == expected


def test_whole_second_utc_offset_can_roll_back_a_year_and_tie() -> None:
    # The first two keys in chronological order are the same UTC instant.
    order = [
        dt.datetime.fromisoformat("2026-01-01T00:00:00+00:00"),
        dt.datetime.fromisoformat("2026-01-01T00:00:00+00:00:01"),
        dt.datetime.fromisoformat("2025-12-31T23:59:59+00:00"),
    ]
    assert features.transform_timeseries([8, 2, 4], ["a", "a", "a"], order, "rolling_mean", {"window": 2}) == [
        6,
        None,
        3,
    ]


@pytest.mark.parametrize("key", ["entity", "order", "time_key"])
def test_unused_key_must_align_even_with_empty_pipeline(key: str) -> None:
    with pytest.raises(ValueError, match="length mismatch"):
        features.transform_panel({"values": [1], key: [], "operations": []})


def test_empty_request_rejects_nested_duplicate_counts_and_restoration_checks_unused_cells() -> None:
    raw = (
        '{"values":[],"entity":[],"order":[],"operations":['
        '{"family":"timeseries","name":"d","op":"lag","params":{"periods":null,"periods":1}}]}'
    )
    with pytest.raises(ValueError, match="duplicate"):
        features.PanelTransformSpec.from_json(raw)
    with pytest.raises(ValueError, match="PanelTransformResult"):
        features.PanelTransformResult.from_json('{"columns":[{"name":"A","values":[1]},{"name":"a","values":[1e400]}]}')


def test_polars_date_keys_preserve_both_inclusive_civil_endpoints() -> None:
    # Python date.min and date.max are -719162 and 2932896 days from 1970-01-01.
    order = pl.Series([2932896, -719162, 0], dtype=pl.Date)
    spec = features.PanelTransformSpec([5, 1, 3], [], order=order)
    assert json.loads(spec.to_json())["order"] == ["9999-12-31", "0001-01-01", "1970-01-01"]
    assert features.transform_timeseries([5, 1, 3], ["a", "a", "a"], order, "lag") == [3, None, 1]


@pytest.mark.parametrize("day", [-2147483648, -719163, 2932897, 2147483647])
def test_polars_out_of_range_dates_are_validation_failures(day: int) -> None:
    order = pl.Series([day], dtype=pl.Date)
    with pytest.raises(ValueError, match="years 0001 through 9999"):
        features.transform_timeseries([1], ["a"], order, "lag")


def test_pandas_timestamp_year_is_checked_in_utc_even_when_the_wall_date_is_outside_python_range() -> None:
    # Local years 0 and 10000 respectively. Both are valid after normalization.
    order = [
        pd.Timestamp("0001-01-01T00:00:00+00:00").tz_convert("Etc/GMT+1"),
        pd.Timestamp("0001-01-01T00:00:00+00:00").tz_convert("America/New_York"),
        pd.Timestamp("9999-12-31T23:00:00+00:00").tz_convert("Etc/GMT-1"),
    ]
    spec = features.PanelTransformSpec([1, 2, 3], [], order=order)
    assert json.loads(spec.to_json())["order"] == [
        "0001-01-01T00:00:00.000000000+00:00",
        "0001-01-01T00:00:00.000000000+00:00",
        "9999-12-31T23:00:00.000000000+00:00",
    ]
    offset = dt.timezone(dt.timedelta(hours=1, microseconds=1))
    inexact = pd.Timestamp("9999-12-31T23:00:00+00:00").tz_convert(offset)
    with pytest.raises(ValueError, match="whole seconds"):
        features.PanelTransformSpec([1], [], order=[inexact])


def test_negative_zero_replacement_is_positive_zero() -> None:
    values = features.transform_cross_sectional([None, -0.0], ["d", "d"], "fill_missing", {"value": -0.0})
    assert values == [0.0, 0.0]
    assert not np.signbit(values).any()
