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
    assert fit.log_likelihood == pytest.approx(89.5011802648649, rel=0, abs=1e-9)
    assert fit.next_variance == pytest.approx(5.069066681934672e-5, rel=0, abs=1e-10)
    assert fit.std_errors is None
    report = econ.report({
        "model": {
            "kind": "garch",
            "fit": fit,
            "response": "variance",
            "forecast": {"horizon": 1, "seed": 42, "simulations": 1000},
        }
    })
    assert report.coefficient_band == "unavailable"
    assert report.predictions[0]["estimate"] == pytest.approx(5.069066681934672e-5, rel=0, abs=1e-10)
    assert report.predictions[0]["lower"] is None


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
    assert not json.loads(econ.schema.validate("bvar_fit.schema.json", json.dumps(result, allow_nan=False)))[
        "has_errors"
    ]
    # Independent NumPy PCG64, inverse Gamma(2) and Box–Muller draws,
    # polynomial forecasts and type-7 quantiles. Parameters use stream 0 and
    # draw i the SplitMix64 output for state i. Allow binary64 variation.
    controls = {
        1: {
            "forecasts": [0.5107764582314754, 0.6531025165958453, 1.135414109758503],
            "p10": [
                -0.6061067922160366,
                -0.7408724202922342,
                -0.875494545226179,
                -0.8780326395353995,
                -1.0447480194964793,
                -1.044138609841133,
            ],
            "p50": [
                0.4971476271637747,
                0.40921242276974135,
                0.30207200628004693,
                0.23252101837975825,
                0.20794418989850835,
                0.1752756406916572,
            ],
            "p90": [
                1.6835472529544322,
                2.112997714143934,
                2.2808850906187064,
                2.746708894049694,
                2.961611407000268,
                3.53788927092116,
            ],
        },
        2: {
            "forecasts": [0.5367607754232832, 0.7842631192326908, 1.913774033914524],
            "p10": [
                -0.653575738558878,
                -0.6659011534764753,
                -0.8730311461938552,
                -0.8418886825378205,
                -1.080980275764886,
                -1.0150881926539173,
            ],
            "p50": [
                0.5289174749963026,
                0.39169810912068115,
                0.2752091918597478,
                0.2528693167026491,
                0.208369599834967,
                0.191892131909223,
            ],
            "p90": [
                1.7101440600723536,
                2.064084819904745,
                2.050550573762695,
                2.622598219496958,
                2.7350354166239033,
                3.543625007137477,
            ],
        },
    }[seed]
    assert result["forecasts"][:3] == pytest.approx(controls["forecasts"], rel=1e-10)
    assert result["forecasts"][3:] == [None] * 3
    assert result["forecast_unavailable"][:3] == [None] * 3
    assert all(result["forecast_unavailable"][3:])
    for name in ("p10", "p50", "p90"):
        assert result[name] == pytest.approx(controls[name], rel=1e-10)
    chart = econ.exhibit({
        "title": "Posterior forecasts",
        "source": "One AR pair",
        "x_label": "Horizon",
        "x_unit": "periods",
        "data": {"bvar": {"fit": result, "units": ["decimal"]}},
    })
    median = chart.panels[0]["series"][0]
    assert median["x"] == [1, 2, 3, 4, 5, 6]
    assert median["y"] == pytest.approx(controls["p50"], rel=1e-10)
    assert median["band"] is not None
    assert median["band"]["kind"] == "prediction"
    assert median["band"]["level"] == 0.8
    assert median["band"]["lower"] == pytest.approx(controls["p10"], rel=1e-10)
    assert median["band"]["upper"] == pytest.approx(controls["p90"], rel=1e-10)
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
    """Compare Juniper's four-market forecasts with the analytic means in reference/bayesian.R."""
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
