"""Python panel inputs and labelled multivariate forecast paths."""

from __future__ import annotations

from typing import TYPE_CHECKING, Any

import numpy as np
import pandas as pd
import pytest

from finstack_quant import econ
from finstack_quant.reporting import tables

if TYPE_CHECKING:
    from finstack_quant._wire import econ as wire


def test_bvar_preserves_missing_means_and_the_callers_frames() -> None:
    """Check the independently simulated scalar control from test_econ_conditional_risk."""
    history = pd.DataFrame({"r": [1.0, 1.0]})
    holdout = pd.DataFrame({"r": [1.0, 1.0, 1.0, 1.0, 1.0, 1.0]})
    fit = econ.bvar({
        "model": {"names": ["r"], "lags": 1, "intercept": False, "horizon": 6},
        "x": history,
        "actuals": holdout,
        "scales": [1.0],
        "own_lag": [0.0],
        "tightness": [1.0],
        "decay": 1.0,
        "seed": 1,
        "draws": 2048,
    })
    grid = tables.forecast_grid(fit)
    assert grid.index.tolist() == [1, 2, 3, 4, 5, 6]
    assert grid.loc[3, "r"] == pytest.approx(1.135414109758503, abs=1e-12)
    assert grid.loc[4, "r"] is pd.NA
    assert grid.loc[6, "r"] is pd.NA
    assert fit["log_score"] is not None
    assert history.columns.tolist() == ["r"]
    assert holdout.shape == (6, 1)


@pytest.mark.parametrize(
    ("rows", "message"),
    [
        ([[1.0], [2.0, 3.0, 4.0]], "ragged"),
        ([[1.0, 2.0, 3.0, 4.0]], "one column per variable"),
        (pd.DataFrame({"b": [1.0], "a": [2.0]}), "order must be"),
        (np.ma.array([[1.0, 2.0]], mask=[[True, False]]), "masked"),
    ],
)
def test_matrix_shape_and_labels_are_checked_before_flattening(rows: Any, message: str) -> None:
    model: wire.VarSpec = {"names": ["a", "b"], "lags": 1, "intercept": True, "horizon": 2}
    with pytest.raises(ValueError, match=message):
        econ.var_analysis({"model": model, "x": rows, "diagnostic_lags": 3})
    with pytest.raises(ValueError, match=message):
        econ.shocks({"spec": model, "source": {"estimated": {"values": rows}}, "method": "cholesky"})
    with pytest.raises(ValueError, match=message):
        econ.bvar({
            "model": model,
            "x": [[1.0, 2.0], [2.0, 3.0], [2.0, 5.0]],
            "actuals": rows,
            "own_lag": [0.0, 0.0],
            "tightness": [0.1],
            "decay": 1.0,
            "seed": 1,
            "draws": 2,
        })


def test_dataframe_series_order_cannot_change_recursive_identification() -> None:
    model: wire.VarSpec = {"names": ["a", "b"], "lags": 1, "intercept": True, "horizon": 2}
    frame = pd.DataFrame({"b": [1.0, 2.0], "a": [3.0, 4.0]})
    with pytest.raises(ValueError, match="order must be"):
        econ.var(frame, model)
    with pytest.raises(ValueError, match="order must be"):
        econ.select_lags(frame, model)


def test_wire_rows_and_noncontiguous_arrays_keep_series_order() -> None:
    model: wire.VarSpec = {"names": ["y"], "lags": 1, "intercept": False, "horizon": 2}
    wire_spec: wire.VarAnalysisSpec = {"model": model, "x": [1, 1, 0, 0, 1], "diagnostic_lags": 2}
    rows = np.array([[1, 9], [1, 9], [0, 9], [0, 9], [1, 9]])[:, :1]
    array_spec: Any = {"model": model, "x": rows, "diagnostic_lags": 2}
    array_fit = econ.var_analysis(array_spec)
    assert array_spec["x"] is rows
    assert array_fit == econ.var_analysis(wire_spec)
    with pytest.raises(ValueError, match="original column order"):
        tables.forecast_grid(array_fit, names=["unrelated"])
