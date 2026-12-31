"""Typed dynamic term-structure bindings (Diebold-Li, PCA)."""

import datetime
import json
import pickle

import numpy as np
import pandas as pd
import pytest

from finstack_quant.models.rates.dtsm import (
    DieboldLi,
    FactorTimeSeries,
    YieldForecast,
    YieldPanel,
    YieldPca,
    YieldPcaView,
    nelson_siegel_yields,
)

TENORS = [1.0, 2.0, 5.0, 10.0]
UNSTABLE_YIELDS = [
    [0.020, 0.025, 0.030, 0.035],
    [0.021, 0.024, 0.031, 0.034],
    [0.019, 0.026, 0.029, 0.036],
    [0.022, 0.025, 0.032, 0.033],
    [0.020, 0.027, 0.030, 0.037],
    [0.023, 0.026, 0.033, 0.035],
]
YIELDS = UNSTABLE_YIELDS[3:] + UNSTABLE_YIELDS[:3]
DATES = [datetime.date(2025, 1, d) for d in range(1, 7)]


def test_yield_panel_dates_and_dataframe_round_trip() -> None:
    panel = YieldPanel(
        TENORS, YIELDS, ["2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04", "2025-01-05", "2025-01-06"]
    )
    assert panel.dates == DATES
    frame = panel.to_pandas()
    assert isinstance(frame.index, pd.DatetimeIndex)
    assert frame.columns.tolist() == ["1", "2", "5", "10"]
    rebuilt = YieldPanel.from_dataframe(frame)
    assert rebuilt.dates == DATES
    assert rebuilt.yields == panel.yields
    assert YieldPanel.from_json(panel.to_json()).num_dates == 6
    assert pickle.loads(pickle.dumps(panel)).tenors == TENORS  # noqa: S301
    with pytest.raises(ValueError, match=r"strictly ascending"):
        YieldPanel([2.0, 1.0], YIELDS)


def test_panel_labels_use_the_same_tenor_parser() -> None:
    frame = pd.DataFrame(YIELDS, columns=["1", "2Y", "5", "1_0"])
    with pytest.raises(ValueError, match="1_0"):
        YieldPanel.from_dataframe(frame)
    frame.columns = [1.0, "2Y", 5, "10"]
    assert YieldPanel.from_dataframe(frame).tenors == TENORS


def test_constant_fit_scores_and_pca_restore() -> None:
    repeated = YieldPanel([1, 2, 4, 8], [[0.01, 0.02, 0.02, 0.01]] * 2)
    factors = DieboldLi(np.log(2.0)).extract_factors(repeated).factors
    assert factors is not None
    restored = FactorTimeSeries.from_json(factors.to_json())
    assert restored.r_squared == [None] * 4
    assert restored.r_squared_avg is None
    assert restored.to_pandas().shape == (2, 3)
    state = json.loads(factors.to_json())
    with pytest.raises(ValueError, match="constant"):
        FactorTimeSeries.from_json(json.dumps(state | {"r_squared": [1.0] * 4, "r_squared_avg": 1.0}))
    del state["r_squared_avg"]
    with pytest.raises(ValueError, match="r_squared_avg"):
        FactorTimeSeries.from_json(json.dumps(state))
    fit = YieldPca.fit(YieldPanel(TENORS, YIELDS), "indexed")
    saved = json.loads(fit.to_json())
    assert "eigenvalues" not in saved
    saved["loadings"][0][0] = 2.0
    with pytest.raises(ValueError, match="orthonormal"):
        YieldPca.from_json(json.dumps(saved))


def test_pca_shock_orientation_and_centered_rank_on_restore() -> None:
    fit = YieldPca.fit_yield_changes([[0.001, -0.002], [-0.001, 0.002], [0.0, 0.0]], [1.0, 5.0], "indexed")
    assert fit.scenario([1.0]) == pytest.approx([-0.001, 0.002])
    assert YieldPca.from_json(fit.to_json()).scenario([1.0]) == fit.scenario([1.0])
    short = YieldPca.fit_yield_changes([[0.001, 0.0005], [-0.01, -0.001]], [1.0, 5.0], "indexed")
    assert short.components_for_threshold(1.0) == 1
    view = json.loads(short.truncated(1).to_json())
    view["total_variance"] *= 2.0
    view["explained_variance_ratio"] = view["cumulative_variance"] = [0.5]
    with pytest.raises(ValueError, match="spectrum"):
        YieldPcaView.from_json(json.dumps(view))


@pytest.mark.parametrize("small", [[1e-17, -1e-17] * 2, [1e-17] * 4])
def test_pca_rejects_small_dependent_or_uncentered_scores(small: list[float]) -> None:
    fit = YieldPca.fit_yield_changes([[0.001, 0.0], [-0.001, 0.0]] * 2, [1.0, 5.0], "indexed")
    saved = json.loads(fit.to_json())
    saved["spectrum"]["left"][0] = small
    with pytest.raises(ValueError, match="uncorrelated"):
        YieldPca.from_json(json.dumps(saved))


def test_pca_small_correlated_axes_and_scenario_overflow() -> None:
    saved = {
        "tenors": [1.0, 2.0, 3.0],
        "loadings": [np.eye(3).ravel().tolist(), 3, 3],
        "spectrum": {
            "exponent": 1,
            "singular_values": [0.7071067811865476, 7.071067811865476e-9, 3.535533905932738e-9],
            "left": [
                [
                    0.7071067811865476,
                    -0.7071067811865476,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.7071067811865476,
                    -0.7071067811865476,
                    0.0,
                    0.0,
                    0.7071067811865476,
                    -0.7071067811865476,
                ],
                4,
                3,
            ],
        },
        "cadence": "indexed",
        "mean_origin": [[0, 0, 0], 3, None],
        "mean_offset": [[0, 0, 0], 3, None],
    }
    with pytest.raises(ValueError, match="uncorrelated"):
        YieldPca.from_json(json.dumps(saved))
    pca = YieldPca.fit_yield_changes([[-2.0, 0.0], [2.0, 0.0]], [1.0, 5.0], "indexed")
    assert pca.components_for_threshold(0.0) == 0
    for invalid in (-1.0, 1.1, np.nan, np.inf):
        with pytest.raises(ValueError, match="threshold"):
            pca.components_for_threshold(invalid)
    with pytest.raises(RuntimeError, match="scenario"):
        pca.scenario([1e308])
    with pytest.raises(RuntimeError, match="scenario"):
        pca.apply_scenario([1.0, 5.0], [1e308, 0.0], [4e307])


def test_diebold_li_typed_pipeline() -> None:
    panel = YieldPanel(TENORS, YIELDS, DATES)
    model = DieboldLi(0.7308).fit(panel, "daily")
    assert model.lambda_ == pytest.approx(0.7308)
    assert model.phi is not None
    assert len(model.phi) == 3
    factors = model.factors
    assert isinstance(factors, FactorTimeSeries)
    frame = factors.to_pandas()
    assert frame.columns.tolist() == ["level", "slope", "curvature"]
    assert isinstance(frame.index, pd.DatetimeIndex)
    assert factors.dates == DATES
    forecast = model.forecast(2)
    assert isinstance(forecast, YieldForecast)
    assert forecast.to_pandas().columns.tolist() == ["tenor", "yield", "lower_95", "upper_95"]
    assert DieboldLi.from_json(model.to_json()).forecast(2).yields == forecast.yields
    with pytest.raises(ValueError, match="fit_var"):
        DieboldLi(0.7308).extract_factors(panel).forecast(1)
    with pytest.raises(ValueError, match=r"Lambda must be positive"):
        DieboldLi(-1.0)


def test_var_requires_residual_degrees_of_freedom_and_stability() -> None:
    short = YieldPanel(TENORS, YIELDS[:5], DATES[:5])
    extracted = DieboldLi(0.7308).extract_factors(short)
    assert extracted.factors is not None
    with pytest.raises(ValueError, match="at least 6"):
        extracted.fit_var("daily")
    with pytest.raises(ValueError, match="at least 6"):
        DieboldLi(0.7308).fit(short, "daily")
    with pytest.raises(ValueError, match="strictly stable"):
        DieboldLi(0.7308).fit(YieldPanel(TENORS, UNSTABLE_YIELDS, DATES), "daily")


def test_var_intercept_stationary_mean_and_rank_one_innovation() -> None:
    # MODELS-ANALYTIC-27 six-row regression has one residual degree of freedom.
    rows = [(1, 0, 1), (0, 1, 1), (1, 1, -1), (0, -1, 1), (-1, -1, -1), (0, 0, -1)]
    # Independent NumPy Nelson-Siegel loadings at 0.7308 per year and
    # least-squares VAR(1) on the six factor rows above.
    yields = [
        [1.2279405084549695, 1.2936789349181237, 1.2407006489064836, 1.1360744860080425],
        [0.9374046339778315, 0.8192228636303936, 0.5072886697286759, 0.272819128040787],
        [1.4815236170678925, 1.2318649937941464, 1.025887371915709, 1.0006701560247024],
        [-0.48152361706789243, -0.23186499379414627, -0.025887371915708862, -0.0006701560247022453],
        [-1.9374046339778315, -1.8192228636303938, -1.507288669728676, -1.272819128040787],
        [-0.22794050845496955, -0.2936789349181237, -0.24070064890648354, -0.1360744860080424],
    ]
    for row, expected in zip(rows, yields, strict=True):
        assert nelson_siegel_yields(0.7308, row, TENORS) == pytest.approx(expected, abs=1e-14)
    panel = YieldPanel(TENORS, yields)
    model = DieboldLi(0.7308).fit(panel, "indexed")
    assert model.intercept is not None
    assert model.long_run_mean is not None
    assert model.phi is not None
    assert model.q_cov is not None
    np.testing.assert_allclose(model.intercept, [0.1, 0.0, -0.4], rtol=0, atol=1e-12)
    np.testing.assert_allclose(model.phi, [[-0.6, 0.8, 0.1], [-0.5, 0.5, 0.5], [1.4, -0.2, -0.4]], rtol=0, atol=1e-12)
    np.testing.assert_allclose(
        model.long_run_mean, [-0.08333333333333333, -0.25, -0.3333333333333333], rtol=0, atol=1e-12
    )
    np.testing.assert_allclose(model.q_cov, [[0.4, 1, 0.4], [1, 2.5, 1], [0.4, 1, 0.4]], rtol=0, atol=1e-12)
    np.testing.assert_allclose(model.forecast(1).factors, [0.0, -0.5, 0.0], rtol=0, atol=1e-12)


def test_yield_pca_view_from_yield_changes() -> None:
    panel = YieldPanel(TENORS, YIELDS)
    view = YieldPca.fit_yield_changes(panel.yield_changes(), TENORS, "indexed").truncated(2)
    assert isinstance(view, YieldPcaView)
    assert view.tenors == TENORS
    assert view.num_components == 2
    assert YieldPcaView.from_json(view.to_json()) == view


def test_yield_pca_typed_api() -> None:
    panel = YieldPanel(TENORS, YIELDS)
    pca = YieldPca.fit(panel, "indexed")
    assert pca.tenors == TENORS
    assert pca.to_pandas().columns.tolist()[:2] == ["PC1", "PC2"]
    assert len(pca.scenario([2.0])) == 4
    assert pca.apply_scenario(TENORS, YIELDS[-1], [0.0]) == pytest.approx(YIELDS[-1])
    view = pca.truncated(1)
    assert view.explained_variance_ratio == pca.variance_explained[:1]
    # Sample covariance trace across the four columns of five yield changes.
    assert view.total_variance == pytest.approx(0.0000211, abs=1e-15)
    altered = json.loads(view.to_json())
    altered["eigenvalues"][0] = 0.0
    with pytest.raises(ValueError, match="diagnostics"):
        YieldPcaView.from_json(json.dumps(altered))
    with pytest.raises(ValueError, match="tenor grid"):
        pca.apply_scenario([1.0, 2.0, 5.0, 11.0], YIELDS[-1], [0.0])
    empty = pca.truncated(0)
    assert empty.num_components == 0
    assert empty.scores == [[], [], [], [], []]
    assert YieldPcaView.from_json(empty.to_json()) == empty
    with pytest.raises(ValueError, match=r"n_components must be in"):
        pca.truncated(5)


def test_reextracting_factors_clears_stale_var_state() -> None:
    original = DieboldLi(0.7308).fit(YieldPanel(TENORS, YIELDS), "indexed")
    replacement_yields = [
        [0.032, 0.035, 0.042, 0.043],
        [0.030, 0.037, 0.040, 0.047],
        [0.033, 0.036, 0.043, 0.045],
        [0.030, 0.035, 0.040, 0.045],
        [0.031, 0.034, 0.041, 0.044],
        [0.029, 0.036, 0.039, 0.046],
    ]
    replacement = original.extract_factors(YieldPanel(TENORS, replacement_yields))
    assert original.phi is not None
    assert replacement.phi is None
    assert replacement.intercept is None
    assert replacement.long_run_mean is None
    assert replacement.q_cov is None
    with pytest.raises(ValueError, match="fit_var"):
        replacement.forecast(1)


def test_yield_panel_tenor_labels_and_numpy_axes() -> None:
    yields = np.asarray([[0.021, 0.033], [0.025, 0.035], [0.023, 0.037]])
    frame = pd.DataFrame(yields, columns=["6M", "2Y"], index=pd.to_datetime(DATES[:3]))
    panel = YieldPanel.from_dataframe(frame)
    assert panel.tenors == [0.5, 2.0]
    assert panel.dates == DATES[:3]
    copied = panel.to_numpy()
    assert copied.dtype == np.float64
    np.testing.assert_array_equal(copied, yields)
    copied[0, 1] = 1.0
    np.testing.assert_array_equal(panel.to_numpy(), yields)
    with pytest.raises((TypeError, ValueError)):
        YieldPanel.from_dataframe(frame.set_axis(["invalid", "2025-01-02", "2025-01-03"]))


def test_cadence_is_explicit_and_dated_pca_preserves_endpoints() -> None:
    panel = YieldPanel(TENORS, YIELDS, DATES)
    for cadence in ("indexed", "monthly"):
        with pytest.raises(ValueError, match="cadence"):
            DieboldLi(0.7308).fit(panel, cadence)
        with pytest.raises(ValueError, match="cadence"):
            YieldPca.fit(panel, cadence)
    fit = YieldPca.fit(panel, "daily")
    view = fit.truncated(1)
    assert json.loads(view.to_json())["dates"] == json.loads(fit.to_json())["dates"]
    assert json.loads(view.to_json())["cadence"] == "daily"


def test_yield_pca_shock_survives_variance_underflow() -> None:
    # Record 28: the sample standard deviation of two opposites is sqrt(2) times the magnitude.
    fit = YieldPca.fit_yield_changes([[1e-200, 0.0], [-1e-200, 0.0]], [1.0, 5.0], "indexed")
    assert fit.num_components == 1
    with pytest.raises(RuntimeError):
        _ = fit.eigenvalues
    assert fit.scenario([1.0]) == pytest.approx([1.414213562373095e-200, 0.0], abs=1e-214, rel=0.0)
