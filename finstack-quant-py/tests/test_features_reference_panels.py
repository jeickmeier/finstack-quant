"""Multi-column feature functions against the fixed references shared with Rust and WASM."""

import json
from pathlib import Path

import pandas as pd
import polars as pl
import pyarrow as pa
import pytest

from finstack_quant import econ, features

_DATA = Path(__file__).resolve().parents[2] / "finstack-quant/features/tests/data/reference_panels.json"
_REFERENCE = json.loads(_DATA.read_text())
_CASES = _REFERENCE["cases"]


def _table(columns: list[dict]) -> pd.DataFrame:
    """A table that keeps repeated column names and unequal lengths."""
    table = pd.DataFrame({i: pd.Series(column["values"], dtype=float) for i, column in enumerate(columns)})
    table.columns = [column["name"] for column in columns]
    return table


def _run(case: dict) -> list[float | None] | features.PanelTransformResult:
    params = case.get("params")
    if case["function"] == "combine_columns":
        return features.combine_columns(columns=case["columns"], params=params)
    if case["function"] == "neutralize":
        return features.neutralize(
            values=case["values"],
            time_key=case["time_key"],
            exposures=case["exposures"],
            params=params,
            groups=case.get("groups"),
            weights=case.get("weights"),
        )
    if case["function"] == "rolling_robust_zscore":
        return features.transform_timeseries(
            values=case["values"],
            entity=case["entity"],
            order=case["order"],
            op=features.TimeSeriesOp.ROLLING_ROBUST_ZSCORE,
            params=params,
        )
    if case["function"] == "rolling_regression":
        return features.rolling_regression(
            values=case["values"],
            factors=_table(case["factors"]),
            entity=case["entity"],
            order=case["order"],
            params=params,
        )
    if case["function"] == "ewma_corr":
        return features.transform_timeseries_pairwise(
            values=case["values"],
            other=case["other"],
            entity=case["entity"],
            order=case["order"],
            op=features.PairwiseOp.EWMA_CORR,
            params=params,
        )
    raise AssertionError(f"no runner for {case['function']}")


@pytest.mark.parametrize("case", _CASES, ids=[f"{case['function']}-{case['id']}" for case in _CASES])
def test_reference_panels(case: dict) -> None:
    if "error" in case:
        assert case["error"] == "validation"
        with pytest.raises(ValueError):  # noqa: PT011
            _run(case)
        return
    tolerance = _REFERENCE["tolerance"][case["function"]]
    actual = _run(case)
    if "result" in case:
        assert actual.columns == [column["name"] for column in case["result"]]
        pairs = [(actual.get_column(column["name"]), column["values"]) for column in case["result"]]
    else:
        pairs = [(actual, case["y"])]
    for column, target in pairs:
        assert [value is None for value in column] == [value is None for value in target]
        for observed, expected in zip(column, target, strict=True):
            if expected is not None:
                assert abs(observed - expected) <= tolerance * max(1.0, abs(expected))


def test_neutralize_on_one_date_equals_fixed_effects() -> None:
    case = next(case for case in _CASES if case["id"] == "sectors_and_two_exposures")
    rows = [
        row
        for row, date in enumerate(case["time_key"])
        if date == "d1" and None not in (case["values"][row], *(column[row] for column in case["exposures"]))
    ]
    values = [case["values"][row] for row in rows]
    exposures = [[column[row] for row in rows] for column in case["exposures"]]
    sectors = [case["groups"][row] for row in rows]

    residual = features.neutralize(values, ["d1"] * len(rows), exposures, groups=sectors)

    codes = {"a": 1, "b": 2, "c": 3}
    panel = {"entities": [codes[sector] for sector in sectors], "periods": rows, "time_effects": False}
    spec = {"names": ["duration", "leverage"], "panel": panel, "covariance": "classical", "level": 0.95}
    fit = econ.fixed_effects(list(zip(*exposures, strict=True)), values, spec)
    assert residual == pytest.approx(fit["fit"]["residuals"], abs=1e-10)


def test_rolling_regression_equals_rolling_linear_on_one_full_series() -> None:
    case = next(case for case in _CASES if case["id"] == "two_correlated_factors")
    rows = range(16, 30)  # the longest stretch of the first entity without a gap
    values = [case["values"][row] for row in rows]
    factors = {factor["name"]: [factor["values"][row] for row in rows] for factor in case["factors"]}

    fit = features.rolling_regression(values, factors, ["A"] * len(rows), [f"{row}" for row in rows], {"window": 8})

    settings = {
        "names": list(factors),
        "intercept": True,
        "window": 8,
        "bandwidth": 1,
        "kernel": "bartlett",
        "level": 0.95,
    }
    other = econ.rolling_linear(list(zip(*factors.values(), strict=True)), values, settings)
    for at, name in enumerate(["intercept", "beta_mkt", "beta_size"]):
        expected = [window[at] for window in other["coefficients"]]
        assert fit.get_column(name)[7:] == pytest.approx(expected, abs=1e-12)


def test_rolling_regression_takes_a_dict_or_any_table() -> None:
    case = next(case for case in _CASES if case["id"] == "two_correlated_factors")
    named = {factor["name"]: factor["values"] for factor in case["factors"]}
    rest = (case["entity"], case["order"], case["params"])

    expected = features.rolling_regression(case["values"], named, *rest).to_json()

    for table in (pl.DataFrame(named), pl.DataFrame(named).to_arrow(), pd.DataFrame(named)):
        assert features.rolling_regression(case["values"], table, *rest).to_json() == expected
    with pytest.raises(TypeError, match="factors must be a DataFrame"):
        features.rolling_regression(case["values"], list(named.values()), *rest)
    with pytest.raises(TypeError, match="factors names must be str"):
        features.rolling_regression(case["values"], {1: case["values"]}, *rest)


def test_tables_are_read_by_position() -> None:
    rows = [[1.0, 2.0], [3.0, 4.0]]
    repeated = pa.table([[1.0, 3.0], [2.0, 4.0]], names=["x", "x"])
    for table in (pd.DataFrame(rows), pd.DataFrame(rows, columns=["x", "x"]), repeated):
        assert features.combine_columns(table) == [1.5, 3.5]

    keys = (["A", "A"], ["1", "2"])
    with pytest.raises(ValueError, match="x"):
        features.rolling_regression([1.0, 2.0], repeated, *keys)
    with pytest.raises(TypeError, match="factors names must be str"):
        features.rolling_regression([1.0, 2.0], pd.DataFrame(rows), *keys)
