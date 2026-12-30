//! Latent states, volatility and nowcasting.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._latent", "arfima")]
#[pyfunction]
pub(super) fn arfima<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ArfimaSpec", econ::arfima)
}

#[doc = pydoc!("finstack_quant.econ._latent", "bayesian_var")]
#[pyfunction]
pub(super) fn bayesian_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BayesianVarSpec", econ::bayesian_var)
}

#[doc = pydoc!("finstack_quant.econ._latent", "bekk")]
#[pyfunction]
pub(super) fn bekk<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BekkSpec", econ::bekk)
}

#[doc = pydoc!("finstack_quant.econ._latent", "components")]
#[pyfunction]
pub(super) fn components<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ComponentsSpec", econ::components)
}

#[doc = pydoc!("finstack_quant.econ._latent", "conditional_variance")]
#[pyfunction]
pub(super) fn conditional_variance<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "ConditionalVarianceSpec",
        econ::conditional_variance,
    )
}

#[doc = pydoc!("finstack_quant.econ._latent", "factor_system")]
#[pyfunction]
pub(super) fn factor_system<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FactorSystemSpec", econ::factor_system)
}

#[doc = pydoc!("finstack_quant.econ._latent", "factor_var")]
#[pyfunction]
pub(super) fn factor_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FactorVarSpec", econ::factor_var)
}

#[doc = pydoc!("finstack_quant.econ._latent", "garch_midas")]
#[pyfunction]
pub(super) fn garch_midas<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "GarchMidasSpec", econ::garch_midas)
}

#[doc = pydoc!("finstack_quant.econ._latent", "generalized_factors")]
#[pyfunction]
pub(super) fn generalized_factors<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "GeneralizedFactorsSpec",
        econ::generalized_factors,
    )
}

#[doc = pydoc!("finstack_quant.econ._latent", "grouped_news")]
#[pyfunction]
pub(super) fn grouped_news<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "GroupedNewsSpec", econ::grouped_news)
}

#[doc = pydoc!("finstack_quant.econ._latent", "linear_states")]
#[pyfunction]
pub(super) fn linear_states<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "LinearStateSpec", econ::linear_states)
}

#[doc = pydoc!("finstack_quant.econ._latent", "markov_switching")]
#[pyfunction]
pub(super) fn markov_switching<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SwitchingSpec", econ::markov_switching)
}

#[doc = pydoc!("finstack_quant.econ._latent", "memory_test")]
#[pyfunction]
pub(super) fn memory_test<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MemoryTestSpec", econ::memory_test)
}

#[doc = pydoc!("finstack_quant.econ._latent", "mixed_var")]
#[pyfunction]
pub(super) fn mixed_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MixedVarSpec", econ::mixed_var)
}

#[doc = pydoc!("finstack_quant.econ._latent", "quantile_factors")]
#[pyfunction]
pub(super) fn quantile_factors<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "QuantileFactorsSpec", econ::quantile_factors)
}

#[doc = pydoc!("finstack_quant.econ._latent", "riccati")]
#[pyfunction]
pub(super) fn riccati<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RiccatiSpec", econ::riccati)
}

#[doc = pydoc!("finstack_quant.econ._latent", "sarima")]
#[pyfunction]
pub(super) fn sarima<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SarimaSpec", econ::sarima)
}

#[doc = pydoc!("finstack_quant.econ._latent", "seasonal_adjustment")]
#[pyfunction]
pub(super) fn seasonal_adjustment<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SeasonalSpec", econ::seasonal_adjustment)
}

#[doc = pydoc!("finstack_quant.econ._latent", "seasonal_reconstruction")]
#[pyfunction]
pub(super) fn seasonal_reconstruction<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "SeasonalReconstructionSpec",
        econ::seasonal_reconstruction,
    )
}

#[doc = pydoc!("finstack_quant.econ._latent", "simulation_smoother")]
#[pyfunction]
pub(super) fn simulation_smoother<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "SimulationSmootherSpec",
        econ::simulation_smoother,
    )
}

#[doc = pydoc!("finstack_quant.econ._latent", "smooth_transition")]
#[pyfunction]
pub(super) fn smooth_transition<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SmoothTransitionSpec", econ::smooth_transition)
}

#[doc = pydoc!("finstack_quant.econ._latent", "static_factors")]
#[pyfunction]
pub(super) fn static_factors<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "StaticFactorSpec", econ::static_factors)
}

#[doc = pydoc!("finstack_quant.econ._latent", "stochastic_volatility")]
#[pyfunction]
pub(super) fn stochastic_volatility<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "StochasticVolatilitySpec",
        econ::stochastic_volatility,
    )
}

#[doc = pydoc!("finstack_quant.econ._latent", "threshold_test")]
#[pyfunction]
pub(super) fn threshold_test<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ThresholdTestSpec", econ::threshold_test)
}

#[doc = pydoc!("finstack_quant.econ._latent", "tvp_var")]
#[pyfunction]
pub(super) fn tvp_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "TvpVarSpec", econ::tvp_var)
}

#[doc = pydoc!("finstack_quant.econ._latent", "vintage_bridge")]
#[pyfunction]
pub(super) fn vintage_bridge<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "VintageBridgeSpec", econ::vintage_bridge)
}
