"""Goldens for ``finstack_quant.econ`` against R, Python and Julia references."""

from __future__ import annotations

from typing import TYPE_CHECKING, TypedDict

import numpy as np
import polars as pl
import pytest

from finstack_quant import econ

from .fixtures import load

if TYPE_CHECKING:
    from finstack_quant._wire import econ as wire


class _Case(TypedDict):
    spec: wire.ComparisonSpec
    law: str
    statistic: float
    p_value: float
    df: float | None
    denominator_df: float | None
    ties: list[list[int]]
    excluded: int
    continuity_correction: bool
    interval: list[float] | None


COMPARISONS: list[_Case] = load("econ/comparisons.json")["cases"]


@pytest.mark.parametrize("case", COMPARISONS, ids=[case["spec"]["method"] for case in COMPARISONS])
def test_comparisons_match_r(case: _Case) -> None:
    """Check each numerical result, reference law, exclusions and tie handling."""
    fit = econ.compare_groups(case["spec"])
    assert fit["method"] == case["spec"]["method"]
    assert fit["law"] == case["law"]
    assert fit["ties"] == case["ties"]
    assert fit["excluded"] == case["excluded"]
    assert fit["continuity_correction"] is case["continuity_correction"]
    assert fit["statistic"] == pytest.approx(case["statistic"], abs=2e-12, rel=0)
    assert fit["p_value"] == pytest.approx(case["p_value"], abs=2e-12, rel=0)
    for actual, expected in [(fit["df"], case["df"]), (fit["denominator_df"], case["denominator_df"])]:
        if expected is None:
            assert actual is None
        else:
            assert actual == pytest.approx(expected, abs=2e-12, rel=0)
    if case["interval"] is not None:
        assert fit["interval"] == pytest.approx(case["interval"], abs=2e-12, rel=0)


def test_weighted_polars_fit_matches_r_reference() -> None:
    """Weighted least squares and its covariances match R."""
    suite = load("econ/linear.json")
    tolerance = suite["meta"]["extra"]["abs_tolerance"]
    x = pl.DataFrame({"x": [-2, -1, 0, 1, 2, 3, 4, 6], "z": [1, 1, -1, 0, 2, -2, 1, 0]})
    y = pl.Series([2, -3, 1, 3, 6, 1, -2, 7])
    weights: list[float] = [1, 2, 1, 3, 1, 4, 2, 1]
    for case in suite["cases"]:
        method: wire.Covariance = case["method"]
        spec: wire.LinearSpec = {
            "names": ["x", "z"],
            "intercept": True,
            "level": 0.95,
            "weights": weights,
            "covariance": method,
        }
        if method.startswith("cr"):
            spec["clusters"] = [1, 1, 1, 2, 2, 2, 3, 3]
        fit = econ.linear(x, y, spec)
        assert fit.leverage is not None
        assert fit.cooks_distance is not None
        for key in ("covariance", "p_values", "lower", "leverage"):
            np.testing.assert_allclose(np.asarray(getattr(fit, key), dtype=float), case[key], atol=tolerance, rtol=0)
        np.testing.assert_allclose(fit.coefficients, case["beta"], atol=tolerance, rtol=0)
        np.testing.assert_allclose(np.asarray(fit.cooks_distance, dtype=float), case["cooks"], atol=tolerance, rtol=0)


def test_wild_cluster_fixed_and_enumerated_cr1() -> None:
    """Wild cluster tests match offset refits and dense CR1 covariances in R."""
    cases = load("econ/wild.json")["cases"]
    assert len(cases) == 6
    for case in cases:
        spec = case["spec"]
        fit = econ.wild_cluster(np.array(case["x"]).reshape(-1, 1), case["y"], spec)
        assert fit["cluster_count"] == 4
        assert fit["nulls"] == spec["nulls"]
        assert fit["estimate"] == pytest.approx(case["estimate"], abs=2e-12)
        assert fit["std_error"] == pytest.approx(case["std_error"], abs=2e-12)
        assert fit["statistics"] == pytest.approx(case["statistics"], abs=2e-12)
        assert fit["p_values"] == pytest.approx(case["p_values"], abs=2e-12)
        assert fit["exceedances"] == case["exceedances"]
        assert fit["accepted"] == case["accepted"]


def test_censored_reports_keep_latent_slopes_and_observed_means_separate() -> None:
    """Censored reports match survreg, with latent slopes apart from observed means."""
    cases = load("econ/limited.json")["cases"][0]["censored"]
    assert len(cases) == 10
    for case in cases:
        report = econ.report({"model": {"kind": "censored", "spec": case["spec"], "response": "volume"}})
        assert report.log_likelihood == pytest.approx(case["ll"], abs=2e-5)
        assert report.fitted == pytest.approx(case["fitted"], abs=2e-5)
        for row, expected in zip(report.coefficients, case["beta"], strict=True):
            assert row["estimate"] == pytest.approx(expected, abs=2e-5)
        chart = econ.exhibit({
            "title": "Expected volume",
            "source": "Limited response controls",
            "x_label": "Observation",
            "x_unit": "index",
            "data": {"censored": {"fit": econ.censored(case["spec"]), "unit": "units"}},
        })
        assert chart.panels[0]["series"][0]["y"] == pytest.approx(case["fitted"], abs=2e-5)


def test_pooled_choice_fits_match_glm_polr_and_multinom() -> None:
    """Pooled choice fits match glm, MASS and nnet."""
    cases = load("econ/choice.json")["cases"]
    assert len(cases) == 6
    for case in cases:
        spec = case["spec"]
        tolerance = 2e-7 if spec["model"].startswith("binary") else 2e-5
        fit = econ.choice(spec)
        assert fit["model"] == spec["model"]
        assert fit["categories"] == spec["categories"]
        assert fit["names"] == spec["names"]
        assert fit["effects"] == spec["effects"]
        assert fit["classification"] == case["classification"]
        assert fit["coefficients"] == pytest.approx(case["coefficients"], abs=tolerance)
        assert fit["log_likelihood"] == pytest.approx(case["log_likelihood"], abs=tolerance)
        report = econ.report({"model": {"kind": "choice", "spec": spec, "response": "selection"}})
        assert report.log_likelihood == pytest.approx(case["log_likelihood"], abs=tolerance)
        for row, expected in zip(report.coefficients, case["coefficients"], strict=True):
            assert row["estimate"] == pytest.approx(expected, abs=tolerance)
        for actual, expected in zip(fit["probabilities"], case["probabilities"], strict=True):
            assert actual == pytest.approx(expected, abs=tolerance)
        chart = econ.exhibit({
            "title": "Choice probabilities",
            "source": "Pooled choice controls",
            "x_label": "Observation",
            "x_unit": "index",
            "data": {"choice": fit},
        })
        assert [panel["label"] for panel in chart.panels] == spec["categories"]
        for panel, expected in zip(chart.panels, zip(*case["probabilities"], strict=True), strict=True):
            assert panel["unit"] == "probability"
            assert panel["series"][0]["y"] == pytest.approx(expected, abs=tolerance)
        for actual, expected in zip(fit["marginal_effects"], case["marginal_effects"], strict=True):
            assert actual == pytest.approx([expected], abs=tolerance)
        if case["effect_std_errors"] is not None:
            for actual, expected in zip(fit["effect_std_errors"], case["effect_std_errors"], strict=True):
                assert actual == pytest.approx([expected], abs=tolerance)
        diagnostic = fit["diagnostic"]
        expected_test = case["diagnostic"]
        if expected_test is None:
            assert diagnostic is None
        else:
            assert diagnostic is not None
            assert diagnostic["test"] == expected_test["name"]
            assert diagnostic["df"] == expected_test["df"]
            assert diagnostic["statistic"] == pytest.approx(expected_test["statistic"], abs=tolerance)
            assert diagnostic["p_value"] == pytest.approx(expected_test["probability"], abs=tolerance)


def test_household_multipliers_and_signed_balancing_match_independent_r_controls() -> None:
    """Household multipliers and signed balancing match direct R solves."""
    reference = load("econ/io.json")["cases"][0]
    study = reference["io"]
    fit = econ.leontief(study["spec"])
    assert fit["closed"] is not None
    for actual, expected in [(fit["open"], study["open"]), (fit["closed"], study["closed"])]:
        assert actual["output"] == pytest.approx(expected["output"], abs=1e-12, rel=1e-12)
        assert actual["income"] == pytest.approx(expected["income"], abs=1e-12, rel=1e-12)
        assert actual["employment"] == pytest.approx(expected["employment"], abs=1e-12, rel=1e-12)
    for case in reference["balancing"]:
        result = econ.balance(case["spec"])
        assert result["method"] == case["spec"]["method"]
        np.testing.assert_allclose(result["transactions"], case["transactions"], atol=1e-12, rtol=1e-12)
        assert result["max_error"] <= case["spec"]["tolerance"]


def test_quarterly_borrower_nowcast_and_guided_path_match_numpy() -> None:
    """The September bridge moments and both macro paths match NumPy least squares."""
    suite = load("econ/quarterly_borrower.json")
    assert len(suite["cases"]) == 1
    case = suite["cases"][0]
    expected = case["expected"]
    bridge = econ.nowcast(case["nowcast"])
    assert bridge["errors"] == expected["errors"]
    assert bridge["means"] == pytest.approx(expected["bridge_mean"], abs=1e-12, rel=0)
    assert bridge["covariance"] == pytest.approx(expected["bridge_covariance"], abs=1e-14, rel=0)
    fit = econ.conditional_var({
        **case["conditional_var"],
        "initial": {"mean": bridge["means"], "covariance": bridge["covariance"]},
    })
    assert fit["warnings"] == []
    base, downside = fit["paths"]
    assert (base["name"], downside["name"]) == ("base", "downside")
    assert base["lags"] == expected["lags"]
    assert base["innovations"] == pytest.approx(expected["innovations"], abs=1e-12, rel=0)
    assert base["mean"] == pytest.approx(expected["base_mean"], abs=1e-12, rel=0)
    assert downside["mean"] == pytest.approx(expected["downside_mean"], abs=1e-12, rel=0)
