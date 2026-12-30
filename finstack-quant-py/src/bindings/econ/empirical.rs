//! Regression, panel, smoothing and inference estimators.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._empirical", "adoption")]
#[pyfunction]
pub(super) fn adoption<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AdoptionSpec", econ::adoption)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "anderson_rubin_set")]
#[pyfunction]
pub(super) fn anderson_rubin_set<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AndersonRubinSetSpec", econ::anderson_rubin_set)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "attention")]
#[pyfunction]
pub(super) fn attention<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AttentionSpec", econ::attention)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "attention_logit")]
#[pyfunction]
pub(super) fn attention_logit<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AttentionLogitSpec", econ::attention_logit)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "autocovariances")]
#[pyfunction]
pub(super) fn autocovariances<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AutocovarianceSpec", econ::autocovariances)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "bacon")]
#[pyfunction]
pub(super) fn bacon<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BaconSpec", econ::bacon)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "binscatter")]
#[pyfunction]
pub(super) fn binscatter<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BinscatterSpec", econ::binscatter)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "censored")]
#[pyfunction]
pub(super) fn censored<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CensoredSpec", econ::censored)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "choice")]
#[pyfunction]
pub(super) fn choice<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ChoiceSpec", econ::choice)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "compare_groups")]
#[pyfunction]
pub(super) fn compare_groups<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ComparisonSpec", econ::compare_groups)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "count_regression")]
#[pyfunction]
pub(super) fn count_regression<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CountSpec", econ::count_regression)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "density")]
#[pyfunction]
pub(super) fn density<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DensitySpec", econ::density)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "density_jump")]
#[pyfunction]
pub(super) fn density_jump<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DensityJumpSpec", econ::density_jump)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "discontinuity")]
#[pyfunction]
pub(super) fn discontinuity<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DiscontinuitySpec", econ::discontinuity)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "goodness_of_fit")]
#[pyfunction]
pub(super) fn goodness_of_fit<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "GoodnessSpec", econ::goodness_of_fit)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "heckman")]
#[pyfunction]
pub(super) fn heckman<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "HeckmanSpec", econ::heckman)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "k_class")]
#[pyfunction]
pub(super) fn k_class<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "KClassSpec", econ::k_class)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "local_smooth")]
#[pyfunction]
pub(super) fn local_smooth<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "LocalSmoothSpec", econ::local_smooth)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "model_search")]
#[pyfunction]
pub(super) fn model_search<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ModelSearchSpec", econ::model_search)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "normality")]
#[pyfunction]
pub(super) fn normality<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "NormalitySpec", econ::normality)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "panel_ardl")]
#[pyfunction]
pub(super) fn panel_ardl<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelArdlSpec", econ::panel_ardl)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "panel_choice")]
#[pyfunction]
pub(super) fn panel_choice<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelChoiceSpec", econ::panel_choice)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "panel_errors")]
#[pyfunction]
pub(super) fn panel_errors<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelErrorsSpec", econ::panel_errors)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "panel_iv")]
#[pyfunction]
pub(super) fn panel_iv<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelIvSpec", econ::panel_iv)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "panel_test")]
#[pyfunction]
pub(super) fn panel_test<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelTestSpec", econ::panel_test)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "penalty_path")]
#[pyfunction]
pub(super) fn penalty_path<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PenaltyPathSpec", econ::penalty_path)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "quantile_inference")]
#[pyfunction]
pub(super) fn quantile_inference<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "QuantileInferenceSpec", econ::quantile_inference)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "regression_diagnostic")]
#[pyfunction]
pub(super) fn regression_diagnostic<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DiagnosticSpec", econ::regression_diagnostic)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "resistant")]
#[pyfunction]
pub(super) fn resistant<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ResistantSpec", econ::resistant)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "sandwich")]
#[pyfunction]
pub(super) fn sandwich<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SandwichSpec", econ::sandwich)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "spline")]
#[pyfunction]
pub(super) fn spline<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SplineSpec", econ::spline)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "static_panel")]
#[pyfunction]
pub(super) fn static_panel<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "StaticPanelSpec", econ::static_panel)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "system_gmm")]
#[pyfunction]
pub(super) fn system_gmm<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SystemGmmSpec", econ::system_gmm)
}

#[doc = pydoc!("finstack_quant.econ._empirical", "systems")]
#[pyfunction]
pub(super) fn systems<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SystemSpec", econ::systems)
}
