//! Time-series analysis, identification, projections and forecast evaluation.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._time_series", "ar_spectrum")]
#[pyfunction]
pub(super) fn ar_spectrum<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ArSpectrumSpec", econ::ar_spectrum)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "ardl_bounds")]
#[pyfunction]
pub(super) fn ardl_bounds<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ArdlBoundsSpec", econ::ardl_bounds)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "baxter_king")]
#[pyfunction]
pub(super) fn baxter_king<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BaxterKingSpec", econ::baxter_king)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "beveridge_nelson")]
#[pyfunction]
pub(super) fn beveridge_nelson<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BeveridgeNelsonSpec", econ::beveridge_nelson)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "boosted_hp")]
#[pyfunction]
pub(super) fn boosted_hp<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BoostedHpSpec", econ::boosted_hp)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "bubble_scan")]
#[pyfunction]
pub(super) fn bubble_scan<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BubbleSpec", econ::bubble_scan)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "burg_spectrum")]
#[pyfunction]
pub(super) fn burg_spectrum<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BurgSpectrumSpec", econ::burg_spectrum)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "calendar_sample")]
#[pyfunction]
pub(super) fn calendar_sample<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CalendarSpec", econ::calendar_sample)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "cointegrating_regression")]
#[pyfunction]
pub(super) fn cointegrating_regression<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "CointegratingSpec",
        econ::cointegrating_regression,
    )
}

#[doc = pydoc!("finstack_quant.econ._time_series", "correlated_components")]
#[pyfunction]
pub(super) fn correlated_components<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "CorrelatedComponentsSpec",
        econ::correlated_components,
    )
}

#[doc = pydoc!("finstack_quant.econ._time_series", "filter_response")]
#[pyfunction]
pub(super) fn filter_response<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FilterResponseSpec", econ::filter_response)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "forecast_accuracy")]
#[pyfunction]
pub(super) fn forecast_accuracy<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "AccuracySpec", econ::forecast_accuracy)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "fourier_filter")]
#[pyfunction]
pub(super) fn fourier_filter<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FourierFilterSpec", econ::fourier_filter)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "fundamentalness")]
#[pyfunction]
pub(super) fn fundamentalness<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FundamentalnessSpec", econ::fundamentalness)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "hamilton")]
#[pyfunction]
pub(super) fn hamilton<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "HamiltonSpec", econ::hamilton)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "identify")]
#[pyfunction]
pub(super) fn identify<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "IdentificationSpec", econ::identify)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "long_run_covariance")]
#[pyfunction]
pub(super) fn long_run_covariance<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "LongRunSpec", econ::long_run_covariance)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "midas")]
#[pyfunction]
pub(super) fn midas<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MidasSpec", econ::midas)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "panel_causality")]
#[pyfunction]
pub(super) fn panel_causality<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelCausalitySpec", econ::panel_causality)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "panel_cointegration")]
#[pyfunction]
pub(super) fn panel_cointegration<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelCointSpec", econ::panel_cointegration)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "panel_roots")]
#[pyfunction]
pub(super) fn panel_roots<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelRootSpec", econ::panel_roots)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "panel_var")]
#[pyfunction]
pub(super) fn panel_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelVarSpec", econ::panel_var)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "periodogram_test")]
#[pyfunction]
pub(super) fn periodogram_test<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PeriodogramTestSpec", econ::periodogram_test)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "projections")]
#[pyfunction]
pub(super) fn projections<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ProjectionStudySpec", econ::projections)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "quantile_var")]
#[pyfunction]
pub(super) fn quantile_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "QuantileVarSpec", econ::quantile_var)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "residual_cointegration")]
#[pyfunction]
pub(super) fn residual_cointegration<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ResidualCointSpec", econ::residual_cointegration)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "separate")]
#[pyfunction]
pub(super) fn separate<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SeparationSpec", econ::separate)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "shock_tests")]
#[pyfunction]
pub(super) fn shock_tests<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ShockTestsSpec", econ::shock_tests)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "shocks")]
#[pyfunction]
pub(super) fn shocks<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    // Only estimated sources contain an observation panel. Copy the two
    // enclosing mappings so the caller can reuse the original specification.
    if let Some(source) = spec.get_item("source")?
        && let Some(data) = source.cast::<PyDict>()?.get_item("estimated")?
    {
        let model = spec
            .get_item("spec")?
            .ok_or_else(|| crate::errors::value_error("ShockSpec requires spec"))?;
        let data = super::models::var_record(data.cast::<PyDict>()?, &model, &["values"])?;
        let source = source.cast::<PyDict>()?.copy()?;
        source.set_item("estimated", data)?;
        let input = spec.copy()?;
        input.set_item("source", source)?;
        return estimate(py, &input, "ShockSpec", econ::shocks);
    }
    estimate(py, spec, "ShockSpec", econ::shocks)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "stability")]
#[pyfunction]
pub(super) fn stability<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "StabilitySpec", econ::stability)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "structural_projection")]
#[pyfunction]
pub(super) fn structural_projection<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(
        py,
        spec,
        "StructuralProjectionSpec",
        econ::structural_projection,
    )
}

#[doc = pydoc!("finstack_quant.econ._time_series", "summarize_shocks")]
#[pyfunction]
pub(super) fn summarize_shocks<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ShockSummarySpec", econ::summarize_shocks)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "svarma")]
#[pyfunction]
pub(super) fn svarma<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SvarmaSpec", econ::svarma)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "svec")]
#[pyfunction]
pub(super) fn svec<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SvecSpec", econ::svec)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "transfer")]
#[pyfunction]
pub(super) fn transfer<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "TransferSpec", econ::transfer)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "unit_root")]
#[pyfunction]
pub(super) fn unit_root<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RootSpec", econ::unit_root)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "var_analysis")]
#[pyfunction]
pub(super) fn var_analysis<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let model = spec
        .get_item("model")?
        .ok_or_else(|| crate::errors::value_error("VarAnalysisSpec requires model"))?;
    let input = super::models::var_record(spec, &model, &["x"])?;
    estimate(py, &input, "VarAnalysisSpec", econ::var_analysis)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "variance_shifts")]
#[pyfunction]
pub(super) fn variance_shifts<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "VarianceShiftSpec", econ::variance_shifts)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "variance_tests")]
#[pyfunction]
pub(super) fn variance_tests<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "VarianceTestsSpec", econ::variance_tests)
}

#[doc = pydoc!("finstack_quant.econ._time_series", "vecm_system")]
#[pyfunction]
pub(super) fn vecm_system<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "VecmSystemSpec", econ::vecm_system)
}
