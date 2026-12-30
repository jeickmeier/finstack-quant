"""Quarterly New Keynesian controls from econ/tests/reference/policy.md and julia/structural.md."""

from __future__ import annotations

from typing import TYPE_CHECKING

import numpy as np
import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from finstack_quant._wire import econ as wire


def _model(response: float = 1.5) -> wire.StructuralModelSpec:
    """The QuantFloor declarations in monetary_policy.ipynb, in quarterly decimal deviations."""
    return {
        "variables": [
            {"name": "natural", "initial": 0.0},
            {"name": "gap", "initial": 0.0},
            {"name": "inflation", "initial": 0.0},
            {"name": "rate", "initial": 0.0},
        ],
        "shocks": ["demand", "policy"],
        "parameters": [{"name": "response", "value": response, "lower": 1.05, "upper": 3.0}],
        "equations": [
            {
                "label": "process",
                "residual": [
                    {"current": "natural"},
                    {"lag": "natural"},
                    {"constant": 0.5},
                    "mul",
                    "sub",
                    {"shock": "demand"},
                    {"constant": 0.01},
                    "mul",
                    "sub",
                ],
            },
            {
                "label": "spending",
                "residual": [
                    {"current": "gap"},
                    {"lead": "gap"},
                    "sub",
                    {"current": "rate"},
                    "add",
                    {"lead": "inflation"},
                    "sub",
                    {"current": "natural"},
                    "sub",
                ],
            },
            {
                "label": "pricing",
                "residual": [
                    {"current": "inflation"},
                    {"lead": "inflation"},
                    {"constant": 0.96},
                    "mul",
                    "sub",
                    {"current": "gap"},
                    {"constant": 0.13},
                    "mul",
                    "sub",
                ],
            },
            {
                "label": "policy_rule",
                "residual": [
                    {"current": "rate"},
                    {"current": "inflation"},
                    {"parameter": "response"},
                    "mul",
                    "sub",
                    {"current": "gap"},
                    {"constant": 0.25},
                    "mul",
                    "sub",
                    {"shock": "policy"},
                    {"constant": 0.0025},
                    "mul",
                    "sub",
                ],
            },
        ],
    }


@pytest.mark.parametrize("method", ["klein", "sims", "blanchard_kahn"])
def test_determinate_policy_and_stronger_inflation_response(method: wire.PolicyMethod) -> None:
    """Check both rules against the generalized Schur controls for each solution method."""
    policy = econ.solve_policy({"model": _model(), "method": method})
    assert policy["status"] == "unique"
    assert policy["stationary"] is True
    assert policy["unstable"] == 2
    assert policy["infinite"] == 2
    assert policy["transition"] == pytest.approx(
        [0.5, 0, 0, 0, 0.5, 0, 0, 0, 0.125, 0, 0, 0, 0.3125, 0, 0, 0], abs=1e-12
    )
    assert policy["impact"] == pytest.approx(
        [0.01, 0, 0.01, -0.0017301038062283738, 0.0025, -0.0002249134948096886, 0.00625, 0.0017301038062283738],
        abs=1e-12,
    )
    strong = econ.solve_policy({"model": _model(2.0), "method": method})
    assert strong["status"] == "unique"
    assert strong["impact"] == pytest.approx(
        [
            0.01,
            0,
            0.008888888888888889,
            -0.0016556291390728477,
            0.0022222222222222222,
            -0.00021523178807947023,
            0.006666666666666667,
            0.0016556291390728477,
        ],
        abs=1e-12,
    )


def test_natural_and_policy_rates_reveal_both_structural_shocks() -> None:
    """The two contemporaneous loadings form an invertible triangular matrix."""
    report = econ.recoverability({
        "policy": {"model": _model()},
        "observables": ["natural", "rate"],
        "horizon": 3,
        "lags": 1,
        "subset_size": 1,
    })
    assert report["order"] == 1
    assert report["impact_rank"] == 2
    assert report["recoverable"] is True
    assert report["d"] == pytest.approx([0.01, 0.0, 0.00625, 0.0017301038062283738], abs=1e-12)
    np.testing.assert_allclose(report["explained"], [[1, 1], [1, 1], [1, 1]], atol=1e-10, rtol=0)


def test_floor_binds_only_on_impact_of_negative_demand() -> None:
    """The one-period binding regime and slack continuation are derived in reference/constraints.md."""
    request: wire.TransitionSpec = {
        "model": _model(),
        "method": "occ_bin",
        "horizon": 6,
        "bounds": [{"variable": "rate", "equation": "policy_rule", "lower": -0.005}],
        "shocks": [{"shock": "demand", "date": 0, "announced": 0, "value": -1.0}],
    }
    constrained = econ.transition_path(request)
    assert constrained["active_dates"] == [[0]]
    np.testing.assert_allclose(
        constrained["path"],
        [
            [-0.01, -0.01125, -0.0026625, -0.005],
            [-0.005, -0.005, -0.00125, -0.003125],
            [-0.0025, -0.0025, -0.000625, -0.0015625],
            [-0.00125, -0.00125, -0.0003125, -0.00078125],
            [-0.000625, -0.000625, -0.00015625, -0.000390625],
            [-0.0003125, -0.0003125, -0.000078125, -0.0001953125],
        ],
        atol=1e-10,
        rtol=0,
    )
    slack = econ.transition_path({
        **request,
        "horizon": 3,
        "shocks": [{"shock": "demand", "date": 0, "announced": 0, "value": 1.0}],
    })
    assert slack["active_dates"] == [[]]
    np.testing.assert_allclose(
        slack["path"],
        [[0.01, 0.01, 0.0025, 0.00625], [0.005, 0.005, 0.00125, 0.003125], [0.0025, 0.0025, 0.000625, 0.0015625]],
        atol=1e-10,
        rtol=0,
    )


def test_policy_rule_likelihood_and_identification_from_three_quarters() -> None:
    """Use the joint six-dimensional Gaussian density in golden/julia/structural.md."""
    request: wire.EstimationSpec = {
        "model": _model(),
        "observables": [
            {"name": "natural", "terms": [{"variable": "natural", "shift": 0, "weight": 1.0}], "error_sd": 0.001},
            {"name": "rate", "terms": [{"variable": "rate", "shift": 0, "weight": 1.0}], "error_sd": 0.001},
        ],
        "data": [[0.01, 0.00625], [0.005, 0.003125], [0.0025, 0.0015625]],
        "parameters": [{"name": "response"}],
    }
    observed = econ.estimate_model(request)
    assert observed["identification_rank"] == 1
    assert observed["log_likelihood"] == pytest.approx(26.277231963729104, abs=1e-10)
    # Independent R optimize on (1.05, 3). The demand loading on the observed rate is
    # 0.0025(1+phi)/(0.625+0.25 phi) and its policy loading is 0.0025/(1.25+0.13 phi).
    # The precision in 2026-12-30-structural.md reflects a shallow maximum.
    fitted = econ.estimate_model({**request, "method": "maximum_likelihood"})
    assert fitted["values"] == pytest.approx([2.312095222330813], abs=1e-4)
    assert fitted["log_likelihood"] == pytest.approx(26.33122470617059, abs=1e-8)


def test_oversized_policy_response_rejected_before_simulation() -> None:
    """Use the same horizon and production preflight as the Node and browser workers."""
    with pytest.raises(ValueError, match="workspace"):
        econ.dynamics({"policy": {"model": _model()}, "horizon": 100_000_000, "innovations": []})


def test_signed_intervention_only_offsets_the_first_gap() -> None:
    """One policy innovation has gap impact -1/578 and no persistence under this rule."""
    model = _model()
    policy = econ.solve_policy({"model": model})
    history = econ.dynamics({
        "policy": {"model": model},
        "horizon": 6,
        "innovations": [[-1, 0], [0, 0], [0, 0], [0, 0], [0, 0], [0, 0]],
    })
    fit = econ.counterfactual({
        "decision": 0,
        "vintage": 0,
        "dates": [1, 2, 3, 4, 5, 6],
        "outcomes": ["gap"],
        "instruments": ["surprise"],
        "units": ["policy shock units"],
        "baseline": [row[1] for row in history["simulation"]],
        "source": {"policy": {"fit": policy, "shocks": ["policy"]}},
    })
    assert fit["shifts"] == pytest.approx([-5.78], abs=1e-10)
    assert fit["path"] == pytest.approx([0, -0.005, -0.0025, -0.00125, -0.000625, -0.0003125], abs=1e-12)
    assert fit["loss"] == pytest.approx(0.00003330078125, abs=1e-14)
