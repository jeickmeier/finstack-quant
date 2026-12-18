"""Public conditional-risk regressions against independent constrained and moment checks."""

import json
from pathlib import Path

import pytest

from finstack_quant import econ


def test_gjr_active_constraints() -> None:
    """A positive feasible slope cannot be hidden by softmax saturation."""
    sample = [
        0.003,
        -0.002,
        0.009,
        0.009,
        -0.008,
        -0.002,
        0.002,
        0.0,
        0.005,
        0.009,
        -0.007,
        0.0,
        -0.007,
        -0.005,
        -0.007,
        0.001,
        0.007,
        0.008,
        -0.008,
        -0.003,
        -0.003,
        0.008,
        -0.005,
        0.007,
    ]
    fit = econ.garch(sample, {"model": "gjr_garch"})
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
    # Independent NumPy PCG64, inverse Gamma(2) and Box–Muller draws,
    # polynomial forecasts and type-7 quantiles. Allow binary64 variation.
    controls = {
        1: {
            "forecasts": [0.49992896983270735, 0.5706395878714179, 0.9390003006352168],
            "p10": [
                -0.648022846623096,
                -0.7580633741760446,
                -0.9606309917133551,
                -0.9811432938336955,
                -1.051102248698033,
                -1.072662352552521,
            ],
            "p50": [
                0.5100311014811918,
                0.36312236268480447,
                0.24266261918868626,
                0.23315043298368282,
                0.1930530590136333,
                0.18246648665918574,
            ],
            "p90": [
                1.6643420100696718,
                1.9467450638937644,
                2.208415064537519,
                2.5789907532702663,
                2.750822849617057,
                3.3604146094879974,
            ],
        },
        2: {
            "forecasts": [0.47880111282239723, 0.6058853479921529, 0.44805457086478456],
            "p10": [
                -0.6936471505170902,
                -0.6995481528004576,
                -0.8485365458214579,
                -0.9236741545043198,
                -1.0041550022316041,
                -1.0694505234963638,
            ],
            "p50": [
                0.49773603646689657,
                0.3985612324466849,
                0.2810834618359369,
                0.2210534478862265,
                0.22156244366493555,
                0.16700640930787608,
            ],
            "p90": [
                1.6461696821580123,
                1.9115145535843234,
                2.1178654398299126,
                2.508681143623202,
                2.6750187178386207,
                2.9662677229910828,
            ],
        },
    }[seed]
    assert result["forecasts"][:3] == pytest.approx(controls["forecasts"], rel=1e-10)
    assert result["forecasts"][3:] == [None] * 3
    assert result["forecast_unavailable"][:3] == [None] * 3
    assert all(result["forecast_unavailable"][3:])
    for name in ("p10", "p50", "p90"):
        assert result[name] == pytest.approx(controls[name], rel=1e-10)
    assert result["coverage"] == 1.0
    assert result["log_score"] == pytest.approx(-3.2813960886557427, abs=1e-12)


@pytest.mark.parametrize(
    ("rows", "last_period", "depth", "target_mean"),
    [
        (189, 24308, 1, [0.00130211665057, 0.00361963900081, 0.00487085162149, 0.00495853280640]),
        (188, 24307, 2, [0.00149036105436, 0.00178813965556, 0.00233293820061, 0.00000393815843]),
    ],
)
def test_rotation_targets_october_with_known_market_closes(
    rows: int, last_period: int, depth: int, target_mean: list[float]
) -> None:
    """Compare Juniper's four-market forecasts with the analytic means in golden/bayesian.R."""
    panel = Path(__file__).resolve().parents[2] / "finstack-quant/econ/examples/investment.json"
    # 2025-09-30 includes September's close at row 189, the preceding
    # cutoff through August only. These input ranges are fixed in advance.
    known = json.loads(panel.read_text())["market"][:rows]
    assert known[-1]["period"] == last_period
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
    # Three standard errors based on independent historical monthly
    # volatilities (1.43%, 1.59%, 2.74%, 3.81%) and 199 paths. The band
    # cannot widen with the variance of the simulated draws.
    for value, expected, band in zip(fit["forecasts"][-4:], target_mean, [0.003, 0.0033, 0.0058, 0.008], strict=True):
        assert value == pytest.approx(expected, rel=0, abs=band)
