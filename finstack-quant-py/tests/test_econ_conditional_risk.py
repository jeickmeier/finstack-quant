"""Public conditional-risk regressions against independent constrained and moment checks."""

import json
import math
from pathlib import Path
from statistics import stdev

import pytest

from finstack_quant import econ


def test_gjr_active_constraints() -> None:
    """A positive feasible slope cannot be hidden by softmax saturation."""
    sample = [3, -2, 9, 9, -8, -2, 2, 0, 5, 9, -7, 0, -7, -5, -7, 1, 7, 8, -8, -3, -3, 8, -5, 7]
    fit = econ.garch([v * 0.001 for v in sample], {"model": "gjr_garch"})
    assert fit["log_likelihood"] == pytest.approx(89.5011802648649, rel=0, abs=1e-9)
    assert fit["next_variance"] == pytest.approx(5.069066681934672e-5, rel=0, abs=1e-10)
    assert fit["std_errors"] is None


@pytest.mark.parametrize("seed", [1, 2])
def test_bvar_means_need_finite_moments(seed: int) -> None:
    """A scalar posterior with four degrees of freedom supports only the first three means."""
    result = econ.bvar({
        "model": {"names": ["r"], "lags": 1, "intercept": False, "horizon": 6},
        "x": [1.0, 1.0],
        "scales": [1.0],
        "own_lag": [0.0],
        "tightness": [1.0],
        "decay": 1.0,
        "seed": seed,
        "draws": 2048,
        "actuals": [1.0] * 6,
    })
    assert not json.loads(econ.schema.validate("bvar_fit.schema.json", json.dumps(result, allow_nan=False)))
    assert all(v is not None and math.isfinite(v) for v in result["forecasts"][:3])
    assert result["forecasts"][3:] == [None] * 3
    assert result["forecast_unavailable"][:3] == [None] * 3
    assert all(result["forecast_unavailable"][3:])
    assert all(math.isfinite(v) for v in result["p10"] + result["p50"] + result["p90"])
    assert result["coverage"] is not None
    assert result["log_score"] is not None


@pytest.mark.parametrize(
    ("cutoff", "depth", "target_mean"),
    [
        (20361, 1, [0.00130211665057, 0.00361963900081, 0.00487085162149, 0.00495853280640]),
        (20360, 2, [0.00149036105436, 0.00178813965556, 0.00233293820061, 0.00000393815843]),
    ],
)
def test_rotation_targets_october_with_known_market_closes(cutoff: int, depth: int, target_mean: list[float]) -> None:
    """Compare Juniper's four-market forecasts with the analytic means in golden/bayesian.R."""
    panel = Path(__file__).resolve().parents[2] / "finstack-quant/econ/examples/investment.json"
    known = [m for m in json.loads(panel.read_text())["market"] if max(m["available"], m["end"]) <= cutoff]
    assert 2025 * 12 + 9 - known[-1]["period"] == depth
    fit = econ.bvar({
        "model": {"names": ["treasury", "ig", "hy", "equity"], "lags": 1, "intercept": True, "horizon": depth},
        "x": [v for month in known for v in month["returns"][:4]],
        "scales": None,
        "tightness": [0.1, 0.2, 0.5],
        "own_lag": [0.0] * 4,
        "decay": 1.0,
        "seed": 20261215,
        "draws": 199,
        "retain_draws": True,
    })
    assert fit["tightness"] == 0.1
    assert fit["forecast_unavailable"] == [None] * depth
    for i, expected in enumerate(target_mean, start=-4):
        mc_error = stdev(draw["forecasts"][i] for draw in fit["draws"]) / math.sqrt(len(fit["draws"]))
        assert fit["forecasts"][i] == pytest.approx(expected, rel=0, abs=5 * mc_error)
