"""Replay successful WASM facade calls in Python and check every result field.

Run against matching local packages from the workspace root with
node finstack-quant-wasm/tests/facade/econ_export.mjs | uv run --no-sync python finstack-quant/econ/tests/reference/host_check.py
"""

import json
import math
import re
import sys
from typing import Any

from finstack_quant import econ
from finstack_quant.core.math import stats

type _Value = dict[str, _Value] | list[_Value] | float | int | bool | str | None


def _reshape(name: str, args: list[Any]) -> None:
    """Restore observation rows for flat JS buffers passed to Python matrix inputs."""
    columns = {}
    if name in {
        "ardl",
        "linear",
        "wild_cluster",
        "logit",
        "fixed_effects",
        "var",
        "select_lags",
        "gmm",
        "quantile",
        "robust",
        "pca",
        "joint_metric_test",
        "rolling_linear",
        "chow_test",
        "johansen",
        "spread_study",
    }:
        columns[0] = len(args[-1]["names"])
    if name in {"reality_check", "spa_test"}:
        columns[1] = len(args[-1]["names"])
    if name in {"predict", "predict_logit", "predict_quantile", "predict_robust", "project_pca"}:
        columns[1] = len(args[2])
    if name == "reconstruct_pca":
        columns[1] = args[0]["components"]
    if name == "gmm":
        columns[2] = len(args[3]["instruments"])
    if name in {"iv", "anderson_rubin"}:
        columns[0] = len(args[4]["controls"])
        columns[3] = len(args[4]["instruments"])
    for position, width in columns.items():
        values = args[position]
        if values and not isinstance(values[0], list):
            if not width or len(values) % width:
                raise ValueError(f"{name} received a partial matrix row in argument {position}")
            args[position] = [values[i : i + width] for i in range(0, len(values), width)]


def _joint_mean(rows: list[list[float]]) -> dict[str, float]:
    """Pass the caller statistic that the facade case uses, the means of x and x times y."""
    x = stats.mean([row[0] for row in rows])
    xy = stats.mean([row[0] * row[1] for row in rows])
    if x is None or xy is None:
        raise ValueError("Empty resampled panel")
    return {"x": x, "xy": xy}


def _compare(actual: _Value, expected: _Value, path: str) -> float:
    """Require exact structure and discrete fields, and return peak absolute numeric error."""
    if isinstance(expected, dict) and isinstance(actual, dict):
        if actual.keys() != expected.keys():
            raise ValueError(f"{path} keys differ by {actual.keys() ^ expected.keys()}")
        return max((_compare(actual[k], v, f"{path}.{k}") for k, v in expected.items()), default=0)
    if isinstance(expected, list) and isinstance(actual, list):
        if len(actual) != len(expected):
            raise ValueError(f"{path} expected {len(expected)} entries, got {len(actual)}")
        return max((_compare(actual[i], v, f"{path}[{i}]") for i, v in enumerate(expected)), default=0)
    if isinstance(actual, float) and isinstance(expected, int | float) and not isinstance(expected, bool):
        error = abs(actual - expected)
        if math.isfinite(actual) and error <= 1e-10 + 1e-8 * abs(expected):
            return error
    elif type(actual) is type(expected) and actual == expected:
        return 0
    raise ValueError(f"{path} differs, got {actual!r}, expected {expected!r}")


def main() -> None:
    """Read the facade call array on stdin and reject any unexercised operation."""
    # `test_econ_tables.py` covers the table views, which rearrange the results compared here.
    operations = {
        name: getattr(econ, name)
        for name in econ.__all__
        if name != "schema" and not name.endswith("_table") and not isinstance(getattr(econ, name), type)
    }
    # The JS facade receives wire records. Python consumers require the
    # corresponding public fitted class, including after a persistence round trip.
    fitted_inputs = {
        "coefficient_table": econ.LinearFit,
        "cusum_test": econ.LinearFit,
        "panel_dependence": econ.FeFit,
        "predict": econ.LinearFit,
        "project_pca": econ.PcaFit,
        "reconstruct_pca": econ.PcaFit,
        "report_prediction_table": econ.ReportFit,
        "report_table": econ.ReportFit,
        "volatility_forecast": econ.GarchFit,
        "wald_test": econ.LinearFit,
    }
    tables = {
        "coefficient_table": econ.LinearFit.to_arrow,
        "prepared_table": econ.prepared_table,
        "report_table": econ.ReportFit.to_arrow,
        "report_prediction_table": econ.ReportFit.to_prediction_table,
    }
    operations.update(tables)
    seen = set()
    peak = 0.0
    calls = json.load(sys.stdin)
    for index, call in enumerate(calls):
        name = re.sub(r"([A-Z])", r"_\1", call["name"]).lower()
        args = call["args"]
        _reshape(name, args)
        if name == "metric_test" and args[2] == "mean":
            # JSON carries the name of the shared test statistic, never executable code.
            args[2] = stats.mean
        if name == "nonlinear_gmm" and args[1] == "nonlinearGmm":
            args[1] = lambda p: [p, p, p]
        if name == "smm" and args[1] == "smm":
            args[1] = lambda p, _innovations: [p, p, p]
        if name == "custom_covariance" and args[1] == "customCovariance":
            args[1] = lambda context: {"names": context["names"], "matrix": [[0.5]]}
        if name == "joint_metric_test":
            args[1] = {"joint_mean": _joint_mean, "joint_scalar": lambda rows: _joint_mean(rows)["xy"]}[args[1]]
        if name in fitted_inputs:
            args[0] = fitted_inputs[name].from_json(json.dumps(args[0], allow_nan=False))
        result = operations[name](*args)
        if hasattr(result, "to_json") and name not in tables:
            result = json.loads(result.to_json())
        if name in tables:
            actual_table = {"columns": result.to_dict(), "row_count": result.num_rows}
            expected_table = {
                "columns": {col["name"]: col["data"]["values"] for col in call["result"]["columns"]},
                "row_count": call["result"]["row_count"],
            }
            peak = max(peak, _compare(actual_table, expected_table, f"{name} call {index}"))
        else:
            peak = max(peak, _compare(result, call["result"], f"{name} call {index}"))
        seen.add(name)
    if missing := operations.keys() - seen:
        raise ValueError(f"No comparison for {sorted(missing)}")
    sys.stdout.write(f"Matched {len(calls)} calls across {len(seen)} operations, max absolute difference {peak:g}\n")


if __name__ == "__main__":
    main()
