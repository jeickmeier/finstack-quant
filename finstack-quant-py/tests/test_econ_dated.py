"""End-to-end controls from econ/tests/reference/dated_systems.R."""

from typing import Any

import pytest

from finstack_quant import econ
from finstack_quant.reporting import tables

# Consecutive quarters from 2019Q1 through 2024Q4, excluding the two forecast quarters.
cycle = [
    [1, 2],
    [2, 0],
    [3, -1],
    [2, 1],
    [0, 3],
    [-1, 1],
    [-2, 0],
    [-1, 1],
    [1, -2],
    [3, -1],
    [2, 2],
    [0, 3],
    [1, 2],
    [-1, 1],
    [-3, -1],
    [-2, -3],
    [1, -1],
    [2, 1],
    [3, 3],
    [0, 2],
    [-2, 0],
    [-1, 1],
    [0, -2],
    [2, -1],
]
linked = [
    [1, 3],
    [3, 2],
    [2, 4],
    [2, 2],
    [5, 3],
    [7, 6],
    [6, 7],
    [8, 7],
    [6, 6],
    [5, 4],
    [7, 5],
    [9, 8],
    [11, 10],
    [10, 11],
    [8, 8],
    [9, 7],
    [12, 11],
    [11, 12],
    [14, 12],
    [15, 14],
    [13, 14],
    [16, 14],
    [16, 17],
    [18, 17],
]
periods = list(range(76, 100))  # 2000Q1 = 0
names = ["output", "orders"]


def test_labelled_forecasts_share_the_dated_systems_reference() -> None:
    """The R controls below select output two quarters ahead for each system."""
    model: Any = {"names": names, "lags": 2, "intercept": True, "horizon": 2}
    estimated = {"values": cycle, "periods": periods}
    shock_spec: Any = {"spec": model, "source": {"estimated": estimated}, "method": "cholesky"}
    accounting = econ.shocks(shock_spec)["history"]
    assert accounting is not None
    assert accounting["periods"][0] == 78
    assert estimated["values"] is cycle
    fits = [
        econ.var(cycle, model),
        econ.var_analysis({"x": cycle, "model": model, "diagnostic_lags": 3}),
    ]
    for fit in fits:
        grid = tables.forecast_grid(fit)
        assert grid.index.name == "horizon"
        assert grid.index.tolist() == [1, 2]
        assert grid.columns.tolist() == names
        assert grid.loc[2, "output"] == pytest.approx(1.2595955155905261, abs=1e-9)

    system: Any = {
        "names": names,
        "levels": linked,
        "case": "constant",
        "lags": 2,
        "horizon": 2,
        "rank": {"fixed": {"rank": 1}},
        "normalization": ["output"],
    }
    svec = econ.svec({"system": system, "method": "gonzalo_ng"})
    with pytest.raises(ValueError, match="original series names"):
        tables.forecast_grid(svec)
    with pytest.raises(ValueError, match="one value per series"):
        tables.forecast_grid(svec, names=["output"])
    assert tables.forecast_grid(svec, names=names).loc[2, "output"] == pytest.approx(18.960863116141898, abs=1e-9)


def _study(rows: Any, rank_one: bool) -> Any:
    search: Any = {"names": names, "lags": 2, "intercept": True, "horizon": 2}
    order = econ.select_lags(rows, search)["bic"]
    model: Any = {**search, "lags": order}
    flat = [value for row in rows for value in row]
    if rank_one:
        system: Any = {
            "names": names,
            "levels": rows,
            "case": "constant",
            "lags": order,
            "horizon": 2,
            "rank": {"fixed": {"rank": 1}},
            "normalization": ["output"],
        }
        result: Any = econ.svec({"system": system, "method": "gonzalo_ng"})
        prediction = tables.forecast_grid(result, names=names).loc[2, "output"]
    else:
        fit = econ.var_analysis({"x": flat, "model": model, "diagnostic_lags": 3})
        prediction = tables.forecast_grid(fit).loc[2, "output"]
        result = econ.shocks({
            "spec": model,
            "source": {"estimated": {"values": flat, "periods": periods}},
            "method": "cholesky",
            "scales": [],
            "events": [],
            "bands": [],
            "cumulative": False,
        })
    direct = econ.structural_projection({
        "data": rows,
        "names": names,
        "lags": order,
        "max_horizon": 1,
        "bandwidth": 1,
        "level": 0.95,
    })
    return order, result["history"], prediction, tables.forecast_grid(direct).loc[2, "output"]


def _score(system: float, direct: float, actual: float) -> Any:
    releases = [
        {"id": "outturn", "issuer": "A", "target": "output", "period": 101, "available": 20285, "value": actual}
    ]
    decision = {
        "id": "2025Q2",
        "issuer": "A",
        "target": "output",
        "unit": "index",
        "scenario": "base",
        "cohort": "all",
        "slot": "close",
        "origin": 99,
        "period": 101,
        "origin_end": 20088,
        "period_end": 20269,
        "decision": 20088,
        "cutoff": 20087,
    }
    attempts = [
        {"schedule_id": "2025Q2", "model": name, "issued": 20087, "value": value}
        for name, value in [("system", system), ("direct", direct)]
    ]
    archive: Any = {
        "schedule": [decision],
        "models": ["system", "direct"],
        "actuals": releases,
        "as_of": 20285,
        "loss": "squared",
        "policy": "first",
        "forecasts": attempts,
    }
    return econ.forecast_accuracy({"evaluation": archive, "season": 4})["evaluation"]


@pytest.mark.parametrize(
    ("rows", "rank_one", "system", "direct", "actual"),
    [
        (cycle, False, 1.2595955155905261, 1.6794650275710512, 1.0),
        (linked, True, 18.960863116141898, 18.086037586833292, 19.0),
    ],
)
def test_dated_systems(rows: list[list[int]], rank_one: bool, system: float, direct: float, actual: float) -> None:
    order, history, system_fit, direct_fit = _study(rows, rank_one)
    assert order == 2
    assert history["reconstructed"] == pytest.approx([value for row in rows[2:] for value in row], abs=1e-9)
    assert system_fit == pytest.approx(system, abs=1e-9)
    assert direct_fit == pytest.approx(direct, abs=1e-9)
    assert _score(system_fit, direct_fit, actual)["matched"] == 1
