"""Replay structural examples through the public wheel and compare with independent controls."""

from __future__ import annotations

import json
from typing import Any

import numpy as np
import pytest

from finstack_quant import econ


def _example(name: str) -> Any:
    return json.loads(econ.schema.get(f"{name}_spec.schema.json"))["examples"][0]


@pytest.mark.parametrize(
    ("method", "input_name", "output_name"),
    [
        ("steady_state", "model", "steady_state"),
        ("solve_policy", "policy", "policy"),
        ("dynamics", "dynamics", "dynamics"),
        ("recoverability", "recovery", "recovery"),
        ("realize", "realization", "realization"),
        ("perturbation", "perturbation", "perturbation"),
        ("recursive_utility", "utility", "utility"),
        ("transition_path", "transition", "transition"),
        ("constrained_minimum", "minimum", "minimum"),
        ("sovereign_default", "default", "default"),
        ("collocation", "collocation", "collocation"),
        ("estimate_model", "estimation", "estimation"),
        ("match_model", "match", "match"),
        ("dsge_var", "dsge_var", "dsge_var"),
        ("particle_filter", "particle", "particle"),
        ("smc_squared", "particle", "particle"),
        ("tempered_smc", "particle", "particle"),
        ("household", "household", "household"),
        ("household_choices", "household_choice", "household_choice"),
        ("hank", "hank", "hank"),
        ("aggregate_law", "aggregate_law", "aggregate_law"),
        ("cohorts", "cohort", "cohort"),
        ("continuous_economy", "continuous", "continuous"),
        ("information", "information", "information"),
        ("counterfactual", "counterfactual", "counterfactual"),
    ],
)
def test_structural_wire_and_errors(method: str, input_name: str, output_name: str) -> None:
    """Every exported operation accepts the input example and rejects foreign fields and lists."""
    run = getattr(econ, method)
    spec = _example(input_name)
    assert not json.loads(econ.schema.validate(f"{input_name}_spec.schema.json", json.dumps(spec, allow_nan=False)))[
        "has_errors"
    ]
    fit = run(spec)
    assert not json.loads(econ.schema.validate(f"{output_name}_fit.schema.json", json.dumps(fit, allow_nan=False)))[
        "has_errors"
    ]
    with pytest.raises(ValueError, match="unknown_setting"):
        run({**spec, "unknown_setting": True})
    with pytest.raises(TypeError):
        run([spec])


def test_custom_technology_block_selects_positive_root() -> None:
    """The positive root of x squared equal to four is two, with derivative four."""
    fit = econ.steady_state({
        "variables": [{"name": "x", "initial": 1.0, "lower": 0.0}],
        "blocks": [
            {
                "name": "technology",
                "equations": [
                    {
                        "label": "production",
                        "residual": [{"current": "x"}, {"pow": 2.0}, {"constant": 4.0}, "sub"],
                    }
                ],
            }
        ],
        "solver": "trust_region",
    })
    assert fit["levels"] == pytest.approx([2.0], abs=1e-10)
    assert fit["current"] == pytest.approx([4.0], abs=1e-10)


def test_linear_model_derivatives_and_directly_observed_innovation() -> None:
    """The residual is current x minus 0.8 lagged x and 0.3 times the observed innovation."""
    steady = econ.steady_state(_example("model"))
    assert steady["levels"] == [0.0]
    assert steady["lag"] == [-0.8]
    assert steady["current"] == [1.0]
    assert steady["lead"] == [0.0]
    assert steady["innovation"] == [-0.3]
    policy = econ.solve_policy(_example("policy"))
    assert policy["stationary"] is True
    assert policy["stable"] == 1
    assert policy["infinite"] == 1
    assert policy["transition"] == pytest.approx([0.8], abs=1e-12)
    assert policy["impact"] == pytest.approx([0.3], abs=1e-12)
    recovery = econ.recoverability(_example("recovery"))
    assert recovery["recoverable"] is True
    assert recovery["impact_rank"] == 1


def test_ar_impulse_and_stationary_variance_under_first_and_third_order_policies() -> None:
    """Scalar AR(1) geometric responses and infinite variance sum for persistence 0.8 and scale 0.3."""
    linear = econ.dynamics(_example("dynamics"))
    assert linear["responses"] == pytest.approx([0.3, 0.24, 0.192], abs=1e-11)
    assert linear["covariance"] == pytest.approx([0.25], abs=1e-11)
    cubic = econ.perturbation(_example("perturbation"))
    assert cubic["risk"] == pytest.approx([0.0], abs=1e-11)
    assert cubic["covariance"] is not None
    np.testing.assert_allclose(cubic["covariance"], [[0.25]], atol=1e-11, rtol=0)
    np.testing.assert_allclose(cubic["response"], [[0.3], [0.24], [0.192]], atol=1e-11, rtol=0)


def test_unit_direct_effect_and_single_decaying_mode() -> None:
    """The impulse sequence after impact is geometric with a single pole at one half."""
    fit = econ.realize(_example("realization"))
    assert fit["order"] == 1
    assert fit["rank"] == 1
    assert fit["transition"] == pytest.approx([0.5], abs=1e-11)
    assert fit["direct"] == pytest.approx([1.0], abs=1e-11)


def test_flat_endowment_prices_and_riskless_debt() -> None:
    """Constant consumption, zero inflation and no default give deterministic discount prices."""
    utility = econ.recursive_utility(_example("utility"))
    assert utility["risky_value"] == pytest.approx(1.0, abs=1e-11)
    assert utility["real"]["prices"] == pytest.approx([0.98, 0.9604], abs=1e-11)
    assert utility["nominal"]["prices"] == pytest.approx([0.98, 0.9604], abs=1e-11)
    debt = econ.sovereign_default(_example("default"))
    assert debt["default_probability"] == [[0.0, 0.0]]
    np.testing.assert_allclose(debt["prices"], [[0.9615384615384616, 0.9615384615384616]], atol=1e-11, rtol=0)


def test_binding_constraints_and_quadratic_control() -> None:
    """The floor absorbs one impact unit, then the unconstrained scalar law halves each period."""
    path = econ.transition_path(_example("transition"))
    assert path["active_dates"] == [[0]]
    np.testing.assert_allclose(path["path"], [[-1.0], [-0.5], [-0.25]], atol=1e-10, rtol=0)
    np.testing.assert_allclose(path["lower_multipliers"], [[1.0], [0.0], [0.0]], atol=1e-10, rtol=0)
    # The quadratic centered at -2 has slope two at its constrained minimum of zero.
    minimum = econ.constrained_minimum(_example("minimum"))
    assert minimum["levels"] == pytest.approx([0.0], abs=1e-8)
    assert minimum["lower_multipliers"] == pytest.approx([2.0], abs=1e-8)
    # The quadratic reward peaks at saving half the state, with exogenous Gaussian transitions.
    projection = econ.collocation(_example("collocation"))
    assert projection["probe_policy"] == pytest.approx([0.25], abs=1e-9)
    assert projection["probe_values"] == pytest.approx([0.35714285714285715], abs=1e-9)


def test_missing_release_likelihood_and_smoothed_levels() -> None:
    """R joint Gaussian density and conditioning on dates one, three and four, including measurement noise."""
    fit = econ.estimate_model(_example("estimation"))
    assert fit["log_likelihood"] == pytest.approx(-0.7537390281629566, abs=1e-10)
    assert fit["innovation_ss"] == pytest.approx(2.40888956774095, abs=1e-10)
    assert fit["smoothed_levels"] == pytest.approx(
        [0.18228196120360468, 0.04563922407209408, -0.0681839010233695, 0.3565908049488315],
        abs=1e-10,
    )


def test_adaptive_tempering_of_a_continuous_persistence_prior() -> None:
    """Quadrature controls and Monte Carlo tolerances from econ/tests/reference/estimation.md."""
    request = _example("estimation")
    request["tempering"] = {
        "particles": 512,
        "max_stages": 16,
        "ess_fraction": 0.97,
        "step_size": 1.1,
        "seed": 751,
        "retain": True,
    }
    posterior = econ.estimate_model(request)["tempered"]
    assert posterior is not None
    assert posterior["temperatures"][-1] == 1.0
    assert posterior["draws"] is not None
    assert len(posterior["draws"]) == 512
    assert posterior["mean"] == pytest.approx([-0.07706620608402619], abs=0.15)
    assert posterior["log_evidence"] == pytest.approx(-0.6581185567971559, abs=0.11)


def test_impulse_match_and_structural_var_mixture() -> None:
    """Scalar lag-one target and R sequential Student-t and Gaussian predictive density mixture."""
    fit = econ.match_model(_example("match"))
    assert fit["rank"] == 1
    assert fit["estimates"] == pytest.approx([0.8], abs=1e-8)
    assert fit["fitted"] == pytest.approx([0.24], abs=1e-8)
    mixture = econ.dsge_var(_example("dsge_var"))
    assert mixture["map_index"] == 1
    assert mixture["log_evidence"] == pytest.approx(0.4480003332747201, abs=1e-11)
    assert mixture["coefficients"] == pytest.approx([0.8], abs=1e-11)
    assert mixture["responses"] == pytest.approx([0.3, 0.24, 0.192], abs=1e-11)


@pytest.mark.parametrize("method", ["particle_filter", "smc_squared", "tempered_smc"])
def test_single_calibration_prior_mass(method: str) -> None:
    """A single supported policy retains unit mass across a missing measurement."""
    fit = getattr(econ, method)(_example("particle"))
    assert fit["posterior"] == pytest.approx([1.0], abs=1e-12)
    assert fit["prior_overlap"] == pytest.approx(1.0, abs=1e-12)
    assert fit["stages"][-1]["periods"] == 3
    assert fit["stages"][-1]["temperature"] == 1.0


def test_temperatures_are_exclusive_to_tempered_updates() -> None:
    spec = _example("particle")
    spec["temperatures"] = [0.5, 1.0]
    fit = econ.tempered_smc(spec)
    assert fit["stages"][0]["temperature"] == 0.5
    assert fit["stages"][0]["periods"] == 3
    with pytest.raises(ValueError, match="powers"):
        econ.particle_filter(spec)
    with pytest.raises(ValueError, match="powers"):
        econ.smc_squared(spec)


def test_unanchored_forecast_does_not_restart_at_observed_capital() -> None:
    """Constant capital against a single doubling gives a log error of 69.3147 percent."""
    fit = econ.aggregate_law(_example("aggregate_law"))
    assert fit["method"] == "den_haan"
    assert fit["forecast"] == pytest.approx([2.0, 2.0], abs=1e-12)
    assert fit["maximum"] == pytest.approx(69.31471805599453, abs=1e-11)
    assert fit["mean"] == pytest.approx(34.657359027997266, abs=1e-11)


def test_bank_deposits_and_monetary_rule_experiments() -> None:
    """The independent NumPy bisection and invariant distribution are documented in tests/reference/hank.md."""
    fit = econ.hank(_example("hank"))
    assert fit["steady_output"] == pytest.approx(1.30873861339823, abs=1e-8)
    assert fit["steady_deposits"] == pytest.approx(0.4369306699115098, abs=1e-8)
    impact = fit["baseline"]["periods"][0]
    assert impact["output"] == pytest.approx(1.297658349828714, abs=2e-8)
    assert impact["deposits"] == pytest.approx(0.43009437786578825, abs=2e-8)
    assert impact["nominal_rate"] == pytest.approx(0.022584387656381037, abs=2e-8)
    assert impact["inflation"] == pytest.approx(-0.0005959416310302891, abs=2e-8)
    assert fit["counterfactual"] is not None
    assert fit["counterfactual"]["periods"][0]["output"] == pytest.approx(1.2981303077493058, abs=2e-8)


def test_lumpy_assets_without_a_saving_incentive() -> None:
    """A certain unit income, zero returns and impatient saving leave both asset stocks empty."""
    fit = econ.household_choices(_example("household_choice"))
    assert fit["assets"] == pytest.approx(0.0, abs=1e-11)
    assert fit["illiquid_assets"] == pytest.approx(0.0, abs=1e-11)
    assert fit["consumption"] == pytest.approx(1.0, abs=1e-11)
    assert fit["employment"] == pytest.approx(1.0, abs=1e-11)


def test_stationary_household_income_and_age_distributions() -> None:
    """Equal income leaves consumption at one, with discrete and continuous two-state balance weights."""
    household = econ.household(_example("household"))
    assert household["assets"] == pytest.approx(0.0, abs=1e-11)
    assert household["consumption"] == pytest.approx(1.0, abs=1e-11)
    assert household["state_mass"] == pytest.approx([0.1, 0.9], abs=1e-11)
    stationary = econ.continuous_economy(_example("continuous"))["stationary"]
    assert stationary["income_mass"] == pytest.approx([0.3333333333333333, 0.6666666666666666], abs=1e-9)
    assert stationary["capital"] == pytest.approx(1.0, abs=1e-9)
    assert stationary["consumption_mean"] == pytest.approx(1.0, abs=1e-9)
    # Half of each cohort survives to retirement. Actuarially fair annuities fund old-age consumption.
    ages = econ.cohorts(_example("cohort"))
    assert ages["kind"] == "life_cycle"
    assert ages["population"] == pytest.approx([0.6666666666666666, 0.3333333333333333], abs=1e-11)
    assert ages["initial"]["consumption"] == pytest.approx([2.0, 6.0], abs=1e-9)
    assert ages["initial"]["saving"] == pytest.approx([1.0, 0.0], abs=1e-9)


def test_one_bit_attention_and_common_policy_shift() -> None:
    """One bit quarters scalar Gaussian uncertainty. Equal policy exposures remove the mean forecast gap."""
    signal = econ.information(_example("information"))
    assert signal["method"] == "gaussian"
    np.testing.assert_allclose(signal["posterior"], [[1.0]], atol=1e-11, rtol=0)
    np.testing.assert_allclose(signal["gain"], [[0.75]], atol=1e-11, rtol=0)
    forecast = econ.counterfactual(_example("counterfactual"))
    assert forecast["rank"] == 1
    assert forecast["shifts"] == pytest.approx([-1.5], abs=1e-11)
    assert forecast["path"] == pytest.approx([-0.5, 0.5], abs=1e-11)
    assert forecast["loss"] == pytest.approx(0.5, abs=1e-11)


def test_attention_capacity_and_policy_vintage_validation() -> None:
    attention = _example("information")
    attention["budget"] = {"bits": -1.0}
    with pytest.raises(ValueError, match="nonnegative"):
        econ.information(attention)
    policy = _example("counterfactual")
    policy["vintage"] = 1
    with pytest.raises(ValueError, match="future information"):
        econ.counterfactual(policy)
