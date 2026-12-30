//! Structural models, equilibrium policies and household decisions.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._structural", "aggregate_law")]
#[pyfunction]
pub(super) fn aggregate_law<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AggregateLawSpec", econ::aggregate_law)
}

#[doc = pydoc!("finstack_quant.econ._structural", "cohorts")]
#[pyfunction]
pub(super) fn cohorts<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CohortSpec", econ::cohorts)
}

#[doc = pydoc!("finstack_quant.econ._structural", "collocation")]
#[pyfunction]
pub(super) fn collocation<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CollocationSpec", econ::collocation)
}

#[doc = pydoc!("finstack_quant.econ._structural", "constrained_minimum")]
#[pyfunction]
pub(super) fn constrained_minimum<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MinimumSpec", econ::constrained_minimum)
}

#[doc = pydoc!("finstack_quant.econ._structural", "continuous_economy")]
#[pyfunction]
pub(super) fn continuous_economy<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ContinuousSpec", econ::continuous_economy)
}

#[doc = pydoc!("finstack_quant.econ._structural", "counterfactual")]
#[pyfunction]
pub(super) fn counterfactual<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CounterfactualSpec", econ::counterfactual)
}

#[doc = pydoc!("finstack_quant.econ._structural", "dsge_var")]
#[pyfunction]
pub(super) fn dsge_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DsgeVarSpec", econ::dsge_var)
}

#[doc = pydoc!("finstack_quant.econ._structural", "dynamics")]
#[pyfunction]
pub(super) fn dynamics<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DynamicsSpec", econ::dynamics)
}

#[doc = pydoc!("finstack_quant.econ._structural", "estimate_model")]
#[pyfunction]
pub(super) fn estimate_model<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EstimationSpec", econ::estimate_model)
}

#[doc = pydoc!("finstack_quant.econ._structural", "hank")]
#[pyfunction]
pub(super) fn hank<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "HankSpec", econ::hank)
}

#[doc = pydoc!("finstack_quant.econ._structural", "household")]
#[pyfunction]
pub(super) fn household<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "HouseholdSpec", econ::household)
}

#[doc = pydoc!("finstack_quant.econ._structural", "household_choices")]
#[pyfunction]
pub(super) fn household_choices<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "HouseholdChoiceSpec", econ::household_choices)
}

#[doc = pydoc!("finstack_quant.econ._structural", "information")]
#[pyfunction]
pub(super) fn information<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "InformationSpec", econ::information)
}

#[doc = pydoc!("finstack_quant.econ._structural", "match_model")]
#[pyfunction]
pub(super) fn match_model<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MatchSpec", econ::match_model)
}

#[doc = pydoc!("finstack_quant.econ._structural", "particle_filter")]
#[pyfunction]
pub(super) fn particle_filter<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ParticleSpec", econ::particle_filter)
}

#[doc = pydoc!("finstack_quant.econ._structural", "perturbation")]
#[pyfunction]
pub(super) fn perturbation<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PerturbationSpec", econ::perturbation)
}

#[doc = pydoc!("finstack_quant.econ._structural", "realize")]
#[pyfunction]
pub(super) fn realize<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RealizationSpec", econ::realize)
}

#[doc = pydoc!("finstack_quant.econ._structural", "recoverability")]
#[pyfunction]
pub(super) fn recoverability<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RecoverySpec", econ::recoverability)
}

#[doc = pydoc!("finstack_quant.econ._structural", "recursive_utility")]
#[pyfunction]
pub(super) fn recursive_utility<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "UtilitySpec", econ::recursive_utility)
}

#[doc = pydoc!("finstack_quant.econ._structural", "smc_squared")]
#[pyfunction]
pub(super) fn smc_squared<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ParticleSpec", econ::smc_squared)
}

#[doc = pydoc!("finstack_quant.econ._structural", "solve_policy")]
#[pyfunction]
pub(super) fn solve_policy<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PolicySpec", econ::solve_policy)
}

#[doc = pydoc!("finstack_quant.econ._structural", "sovereign_default")]
#[pyfunction]
pub(super) fn sovereign_default<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DefaultSpec", econ::sovereign_default)
}

#[doc = pydoc!("finstack_quant.econ._structural", "steady_state")]
#[pyfunction]
pub(super) fn steady_state<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ModelSpec", econ::steady_state)
}

#[doc = pydoc!("finstack_quant.econ._structural", "tempered_smc")]
#[pyfunction]
pub(super) fn tempered_smc<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ParticleSpec", econ::tempered_smc)
}

#[doc = pydoc!("finstack_quant.econ._structural", "transition_path")]
#[pyfunction]
pub(super) fn transition_path<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "TransitionSpec", econ::transition_path)
}
