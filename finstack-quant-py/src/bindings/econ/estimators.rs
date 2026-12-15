//! Regression, instrument, policy adoption and cutoff study adapters.

use crate::bindings::dataframe_utils::{extract_f64_vec, real};
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::matrix_input::extract_rectangular_matrix;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_econ as econ;
use pyo3::prelude::*;

// Check both axes before passing a flat buffer to Rust. A transpose can
// have the right element count while pairing each outcome with the wrong row.
fn design(
    x: &Bound<'_, PyAny>,
    label: &str,
    observations: usize,
    columns: usize,
) -> PyResult<Vec<f64>> {
    let (values, rows, width) = extract_rectangular_matrix(x, label)?;
    if width != columns || (rows != observations && !(columns == 0 && rows == 0)) {
        return Err(value_error(format!(
            "{label} must have {observations} rows and {columns} columns, got {rows} by {width}"
        )));
    }
    Ok(values)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "linear")]
#[pyfunction]
pub(super) fn linear<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::LinearSpec = py_to_serde(py, spec, "LinearSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let fit = py
        .detach(|| econ::linear(&x, &y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "logit")]
#[pyfunction]
pub(super) fn logit<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::LogitSpec = py_to_serde(py, spec, "LogitSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let fit = py
        .detach(|| econ::logit(&x, &y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "quantile")]
#[pyfunction]
pub(super) fn quantile<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::QuantileSpec = py_to_serde(py, spec, "QuantileSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let fit = py
        .detach(|| econ::quantile(&x, &y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "robust")]
#[pyfunction]
pub(super) fn robust<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::RobustSpec = py_to_serde(py, spec, "RobustSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let fit = py
        .detach(|| econ::robust(&x, &y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

fn prediction_design(x: &Bound<'_, PyAny>, columns: usize) -> PyResult<Vec<f64>> {
    let (x, rows, width) = extract_rectangular_matrix(x, "x")?;
    if width != columns {
        return Err(value_error("x needs one column per slope name"));
    }
    if width == 0 && rows > 1 {
        return Err(value_error("Use [] for one intercept-only prediction"));
    }
    Ok(x)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "predict")]
#[pyfunction]
pub(super) fn predict<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
    x: &Bound<'py, PyAny>,
    names: Vec<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::LinearFit = py_to_serde(py, fit, "LinearFit")?;
    let x = prediction_design(x, names.len())?;
    let prediction = py
        .detach(|| econ::predict(&fit, &x, &names))
        .map_err(core_to_py)?;
    serde_to_py(py, &prediction)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "predict_logit")]
#[pyfunction]
pub(super) fn predict_logit<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
    x: &Bound<'py, PyAny>,
    names: Vec<String>,
) -> PyResult<Vec<f64>> {
    let fit: econ::LogitFit = py_to_serde(py, fit, "LogitFit")?;
    let x = prediction_design(x, names.len())?;
    py.detach(|| econ::predict_logit(&fit, &x, &names))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "predict_quantile")]
#[pyfunction]
pub(super) fn predict_quantile<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
    x: &Bound<'py, PyAny>,
    names: Vec<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::QuantileFit = py_to_serde(py, fit, "QuantileFit")?;
    let x = prediction_design(x, names.len())?;
    let prediction = py
        .detach(|| econ::predict_quantile(&fit, &x, &names))
        .map_err(core_to_py)?;
    serde_to_py(py, &prediction)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "predict_robust")]
#[pyfunction]
pub(super) fn predict_robust<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
    x: &Bound<'py, PyAny>,
    names: Vec<String>,
) -> PyResult<Vec<f64>> {
    let fit: econ::RobustFit = py_to_serde(py, fit, "RobustFit")?;
    let x = prediction_design(x, names.len())?;
    py.detach(|| econ::predict_robust(&fit, &x, &names))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "coefficient_table")]
#[pyfunction]
pub(super) fn coefficient_table<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::LinearFit = py_to_serde(py, fit, "LinearFit")?;
    let table = py
        .detach(|| econ::coefficient_table(&fit))
        .map_err(core_to_py)?;
    serde_to_py(py, &table)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "fixed_effects")]
#[pyfunction]
pub(super) fn fixed_effects<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::FeSpec = py_to_serde(py, spec, "FeSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let fit = py
        .detach(|| econ::fixed_effects(&x, &y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "panel_dependence")]
#[pyfunction]
pub(super) fn panel_dependence<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyAny>,
    panel: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::FeFit = py_to_serde(py, fit, "FeFit")?;
    let panel: econ::PanelIndex = py_to_serde(py, panel, "PanelIndex")?;
    let result = py
        .detach(|| econ::panel_dependence(&fit, &panel))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "gmm")]
#[pyfunction]
pub(super) fn gmm<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    instruments: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::GmmSpec = py_to_serde(py, spec, "GmmSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let instruments = design(instruments, "instruments", y.len(), spec.instruments.len())?;
    let fit = py
        .detach(|| econ::gmm(&x, &y, &instruments, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

struct IvInputs {
    controls: Vec<f64>,
    y: Vec<f64>,
    treatment: Vec<f64>,
    instruments: Vec<f64>,
    spec: econ::IvSpec,
}

fn iv_inputs(
    controls: &Bound<'_, PyAny>,
    y: &Bound<'_, PyAny>,
    treatment: &Bound<'_, PyAny>,
    instruments: &Bound<'_, PyAny>,
    spec: &Bound<'_, PyAny>,
) -> PyResult<IvInputs> {
    let spec: econ::IvSpec = py_to_serde(spec.py(), spec, "IvSpec")?;
    let y = extract_f64_vec(y, "y")?;
    Ok(IvInputs {
        controls: design(controls, "controls", y.len(), spec.controls.len())?,
        instruments: design(instruments, "instruments", y.len(), spec.instruments.len())?,
        treatment: extract_f64_vec(treatment, "treatment")?,
        y,
        spec,
    })
}

#[doc = pydoc!("finstack_quant.econ._estimators", "iv")]
#[pyfunction]
pub(super) fn iv<'py>(
    py: Python<'py>,
    controls: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    treatment: &Bound<'py, PyAny>,
    instruments: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let data = iv_inputs(controls, y, treatment, instruments, spec)?;
    let fit = py
        .detach(|| {
            econ::iv(
                &data.controls,
                &data.y,
                &data.treatment,
                &data.instruments,
                &data.spec,
            )
        })
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "panel_iv")]
#[pyfunction]
pub(super) fn panel_iv<'py>(
    py: Python<'py>,
    controls: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    treatment: &Bound<'py, PyAny>,
    instruments: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let data = iv_inputs(controls, y, treatment, instruments, spec)?;
    let fit = py
        .detach(|| {
            econ::panel_iv(
                &data.controls,
                &data.y,
                &data.treatment,
                &data.instruments,
                &data.spec,
            )
        })
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "anderson_rubin")]
#[pyfunction]
pub(super) fn anderson_rubin<'py>(
    py: Python<'py>,
    controls: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    treatment: &Bound<'py, PyAny>,
    instruments: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = real)] null: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let data = iv_inputs(controls, y, treatment, instruments, spec)?;
    let fit = py
        .detach(|| {
            econ::anderson_rubin(
                &data.controls,
                &data.y,
                &data.treatment,
                &data.instruments,
                &data.spec,
                null,
            )
        })
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "did")]
#[pyfunction]
pub(super) fn did<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    treated: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::DidSpec = py_to_serde(py, spec, "DidSpec")?;
    let y = extract_f64_vec(y, "y")?;
    let treated: Vec<bool> = py_to_serde(py, treated, "treated")?;
    let fit = py
        .detach(|| econ::did(&y, &treated, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._estimators", "rd")]
#[pyfunction]
#[pyo3(signature = (score, y, treatment, spec))]
pub(super) fn rd<'py>(
    py: Python<'py>,
    score: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    treatment: Option<&Bound<'py, PyAny>>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::RdSpec = py_to_serde(py, spec, "RdSpec")?;
    let score = extract_f64_vec(score, "score")?;
    let y = extract_f64_vec(y, "y")?;
    let treatment = treatment
        .map(|d| extract_f64_vec(d, "treatment"))
        .transpose()?;
    let fit = py
        .detach(|| econ::rd(&score, &y, treatment.as_deref(), &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}
