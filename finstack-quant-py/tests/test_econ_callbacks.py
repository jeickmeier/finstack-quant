"""Synchronous callback contracts for custom covariance, nonlinear GMM and SMM."""

from __future__ import annotations

import csv
from pathlib import Path
from typing import TYPE_CHECKING, cast

import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from collections.abc import Callable

    from finstack_quant._wire import econ as wire

_COVARIANCE: wire.CustomCovarianceSpec = {
    "names": [],
    "x": [[], []],
    "y": [0.0, 2.0],
    "groups": [["9007199254740993", "9007199254740994"]],
    "intercept": True,
}
_MODEL: wire.MomentSpec = {
    "parameters": ["location"],
    "moments": ["mean"],
    "observed": [[1.0], [2.0], [6.0]],
    "initial": [1.0],
    "weighting": "two_step",
}
_SIMULATION: wire.SmmSpec = {
    "model": _MODEL,
    "simulation_length": 3,
    "burn_in": 1,
    "innovations": [99.0, 0.0, 1.0, 2.0],
}


def test_covariance_estimator_is_reentrant_and_receives_an_isolated_context() -> None:
    def estimate(context: wire.CovarianceInput) -> wire.CovarianceOutput:
        assert context["names"] == ["intercept"]
        assert context["scores"] == [[-0.5], [0.5]]
        assert context["weights"] == [1.0, 1.0]
        assert context["groups"] == [["9007199254740993", "9007199254740994"]]
        assert context["n_obs"] == 2
        assert context["rank"] == 1
        assert context["residual_df"] == 1
        inner = econ.custom_covariance(_COVARIANCE, lambda c: {"names": c["names"], "matrix": [[1.0]]})
        assert inner["std_errors"] == [1.0]
        context["scores"][0][0] = 99.0
        context["groups"][0].clear()
        return {"names": context["names"], "matrix": [[0.5]]}

    fit = econ.custom_covariance(_COVARIANCE, estimate)
    assert fit["context"]["scores"] == [[-0.5], [0.5]]
    assert fit["context"]["groups"] == [["9007199254740993", "9007199254740994"]]
    assert fit["estimate"] == {"names": ["intercept"], "matrix": [[0.5]]}


def test_covariance_rejects_invalid_named_matrices() -> None:
    for result in [
        {"names": ["other"], "matrix": [[1.0]]},
        {"names": ["intercept"], "matrix": [[1.0, 0.0]]},
        {"names": ["intercept"], "matrix": [[-1.0]]},
        {"names": ["intercept"], "matrix": [[float("nan")]]},
    ]:
        with pytest.raises(ValueError, match=r"(?i)covariance|finite"):
            econ.custom_covariance(_COVARIANCE, lambda _, value=result: cast("wire.CovarianceOutput", value))


def test_simulation_replays_all_innovations_across_reentrant_calls() -> None:
    # The additive location experiment in econ/tests/golden/moments.md.
    calls = 0

    def simulate(parameters: list[float], innovations: list[float]) -> list[list[float]]:
        nonlocal calls
        if not calls:
            inner = econ.nonlinear_gmm(_MODEL, lambda p: [p, p, p])
            assert inner["coefficients"] == pytest.approx([3.0], abs=1e-7)
        calls += 1
        assert innovations == [99.0, 0.0, 1.0, 2.0]
        rows = [[parameters[0] + draw] for draw in innovations]
        innovations.clear()
        parameters.clear()
        return rows

    fit = econ.smm(_SIMULATION, simulate)
    assert calls > 1
    assert fit["coefficients"] == pytest.approx([2.0], abs=1e-7)
    assert fit["simulation_multiplier"] == 2.0
    assert fit["covariance"][0][0] == pytest.approx(3.111111111111111, abs=1e-7)


@pytest.mark.parametrize("method", ["custom_covariance", "nonlinear_gmm", "smm"])
def test_callbacks_reject_async_noncallables_and_propagate_the_original_exception(method: str) -> None:
    spec = {"custom_covariance": _COVARIANCE, "nonlinear_gmm": _MODEL, "smm": _SIMULATION}[method]
    invoke: Callable[..., object] = getattr(econ, method)
    failure = ArithmeticError("callback stopped")
    calls = 0

    def abort(*_args: object) -> None:
        nonlocal calls
        calls += 1
        raise failure

    async def deferred(*_args: object) -> None:
        raise AssertionError("deferred callback ran")

    with pytest.raises(ArithmeticError) as exc:
        invoke(spec, abort)
    assert exc.value is failure
    assert calls == 1
    with pytest.raises(TypeError, match="synchronous"):
        invoke(spec, deferred)
    with pytest.raises(TypeError, match="callable"):
        invoke(spec, 0)


def test_moment_estimators_reject_short_wide_and_nonfinite_batches() -> None:
    for rows in [[[1.0]], [[1.0, 2.0]] * 3, [[float("inf")]] * 3]:
        with pytest.raises(ValueError, match=r"rows|column|finite"):
            econ.nonlinear_gmm(_MODEL, lambda _, batch=rows: batch)
    for rows in [[[1.0]] * 3, [[1.0, 2.0]] * 4, [[float("nan")]] * 4]:
        with pytest.raises(ValueError, match=r"rows|column|finite"):
            econ.smm(_SIMULATION, lambda _p, _draws, batch=rows: batch)


def test_overidentified_gmm_matches_the_independent_r_reference() -> None:
    # Observed columns and model loadings are fixed in golden/moments.csv.
    path = Path(__file__).resolve().parents[2] / "finstack-quant/econ/tests/golden/moments.csv"
    with path.open(encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream)
        assert next(reader) == ["y", "x", "z1", "z2", "yz1", "yz2", "xz1", "xz2"]
        rows = [tuple(map(float, row)) for row in reader]

    def model(parameters: list[float]) -> list[list[float]]:
        a, b = parameters
        return [[a + b * x, a * z1 + b * xz1, a * z2 + b * xz2] for _, x, z1, z2, _, _, xz1, xz2 in rows]

    spec: wire.MomentSpec = {
        "parameters": ["constant", "slope"],
        "moments": ["constant", "z1", "z2"],
        "observed": [[row[0], row[4], row[5]] for row in rows],
        "initial": [1.1490191694445444, 0.6325807095818895],
        "weighting": "optimal",
        "center": True,
    }
    fit = econ.nonlinear_gmm(spec, model)
    assert fit["coefficients"] == pytest.approx([1.1475061072304333, 0.6358179540873119], abs=1e-7)
    assert fit["covariance"][1][1] == pytest.approx(0.006970459204981667, abs=1e-7)
    test = fit["test"]
    assert test is not None
    assert test["df"] == 1
    assert test["hansen_j"] == pytest.approx(0.04845180237409213, abs=1e-7)
    assert test["p_value"] == pytest.approx(0.825779489324426, abs=1e-7)
