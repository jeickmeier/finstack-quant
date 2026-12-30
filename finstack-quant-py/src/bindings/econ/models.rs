//! Principal component, time-series, input-output and equilibrium model adapters.

use super::input::{estimate, matrix, model_rows, opt_vector, py_to_serde, vector};
use crate::bindings::dataframe_utils::{
    NumericSequence, extract_2d_f64, extract_numeric_sequence, integer, materialize_arrow_input,
    table_axis_labels,
};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::matrix_input::{check_axis_labels, flatten_rectangular_rows};
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._models", "pca")]
#[pyfunction]
pub(super) fn pca<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyPcaFit> {
    let spec: econ::PcaSpec = py_to_serde(py, spec, "PcaSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    let fit = py.detach(|| econ::pca(&x, &spec)).map_err(core_to_py)?;
    Ok(super::results::PyPcaFit { inner: fit })
}

#[doc = pydoc!("finstack_quant.econ._models", "project_pca")]
#[pyfunction]
pub(super) fn project_pca<'py>(
    py: Python<'py>,
    fit: &super::results::PyPcaFit,
    x: &Bound<'py, PyAny>,
    names: Vec<String>,
) -> PyResult<Vec<Vec<f64>>> {
    let x = model_rows(x, "x", names.len())?;
    py.detach(|| econ::project_pca(&fit.inner, &x, &names))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._models", "reconstruct_pca")]
#[pyfunction]
pub(super) fn reconstruct_pca<'py>(
    py: Python<'py>,
    fit: &super::results::PyPcaFit,
    scores: &Bound<'py, PyAny>,
) -> PyResult<Vec<Vec<f64>>> {
    let (scores, _, width) = matrix(scores, "scores")?;
    if width != fit.inner.components {
        return Err(value_error(
            "scores must have one column per retained component",
        ));
    }
    py.detach(|| econ::reconstruct_pca(&fit.inner, &scores))
        .map_err(core_to_py)
}

// Materialize a one-shot Arrow stream once, before inspecting labels and values.
// Observation dates remain positional. A named series axis must match the model.
fn var_panel<'py>(
    values: &Bound<'py, PyAny>,
    field: &str,
    names: &[String],
) -> PyResult<Bound<'py, PyAny>> {
    let panel = materialize_arrow_input(values)?;
    if let Some((_, columns)) = table_axis_labels(&panel)? {
        check_axis_labels(columns, names, field, "frame.loc[:, names] in pandas")?;
    }
    Ok(panel)
}

// Wire specs use flat arrays. Check each row before dropping the matrix shape,
// including when a ragged input happens to have the right total cell count.
pub(super) fn var_record<'py>(
    data: &Bound<'py, PyDict>,
    model: &Bound<'py, PyAny>,
    fields: &[&str],
) -> PyResult<Bound<'py, PyDict>> {
    let model: econ::VarSpec = py_to_serde(data.py(), model, "VarSpec")?;
    let record = data.copy()?;
    for &field in fields {
        let Some(values) = data.get_item(field)?.filter(|x| !x.is_none()) else {
            continue;
        };
        let panel = var_panel(&values, field, &model.names)?;
        let (flat, _, width) = match extract_2d_f64(&panel, field)? {
            Some(matrix) => matrix,
            None => match extract_numeric_sequence(&panel, field)? {
                NumericSequence::Flat(flat) => {
                    record.set_item(field, flat)?;
                    continue;
                }
                NumericSequence::Rows(rows) => flatten_rectangular_rows(rows, field)?,
            },
        };
        if width != model.names.len() {
            return Err(value_error(format!(
                "{field} needs one column per variable name"
            )));
        }
        record.set_item(field, flat)?;
    }
    Ok(record)
}

fn var_inputs(
    x: &Bound<'_, PyAny>,
    spec: &Bound<'_, PyDict>,
) -> PyResult<(Vec<f64>, econ::VarSpec)> {
    let spec: econ::VarSpec = py_to_serde(spec.py(), spec, "VarSpec")?;
    let x = model_rows(&var_panel(x, "x", &spec.names)?, "x", spec.names.len())?;
    Ok((x, spec))
}

#[doc = pydoc!("finstack_quant.econ._models", "var")]
#[pyfunction]
pub(super) fn var<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyVarFit> {
    let (x, spec) = var_inputs(x, spec)?;
    let fit = py.detach(|| econ::var(&x, &spec)).map_err(core_to_py)?;
    Ok(super::results::PyVarFit { inner: fit })
}

#[doc = pydoc!("finstack_quant.econ._models", "select_lags")]
#[pyfunction]
pub(super) fn select_lags<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let (x, spec) = var_inputs(x, spec)?;
    let fit = py
        .detach(|| econ::select_lags(&x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "arima")]
#[pyfunction]
pub(super) fn arima<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyArimaFit> {
    let spec: econ::ArimaSpec = py_to_serde(py, spec, "ArimaSpec")?;
    let y = vector(y, "y")?;
    let fit = py.detach(|| econ::arima(&y, &spec)).map_err(core_to_py)?;
    Ok(super::results::PyArimaFit { inner: fit })
}

#[doc = pydoc!("finstack_quant.econ._models", "balance")]
#[pyfunction]
pub(super) fn balance<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BalanceSpec", econ::balance)
}

#[doc = pydoc!("finstack_quant.econ._models", "bellman")]
#[pyfunction]
pub(super) fn bellman<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BellmanSpec", econ::bellman)
}

#[doc = pydoc!("finstack_quant.econ._models", "correlogram")]
#[pyfunction]
pub(super) fn correlogram<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyCorrelogramFit> {
    let spec: econ::CorrelogramSpec = py_to_serde(py, spec, "CorrelogramSpec")?;
    let y = vector(y, "y")?;
    let fit = py
        .detach(|| econ::correlogram(&y, &spec))
        .map_err(core_to_py)?;
    Ok(super::results::PyCorrelogramFit { inner: fit })
}

#[doc = pydoc!("finstack_quant.econ._models", "decompose")]
#[pyfunction]
pub(super) fn decompose<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyDecompositionFit> {
    let spec = super::input::py_to_serde(py, spec, "DecompositionSpec")?;
    let inner = py
        .detach(move || econ::decompose(&spec))
        .map_err(crate::errors::core_to_py)?;
    Ok(super::results::PyDecompositionFit { inner })
}

#[doc = pydoc!("finstack_quant.econ._models", "kalman")]
#[pyfunction]
pub(super) fn kalman<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyKalmanFit> {
    let spec: econ::KalmanSpec = py_to_serde(py, spec, "KalmanSpec")?;
    let y = opt_vector(y, "y")?;
    let fit = py.detach(|| econ::kalman(&y, &spec)).map_err(core_to_py)?;
    Ok(super::results::PyKalmanFit { inner: fit })
}

#[doc = pydoc!("finstack_quant.econ._models", "leontief")]
#[pyfunction]
pub(super) fn leontief<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "IoSpec", econ::leontief)
}

#[doc = pydoc!("finstack_quant.econ._models", "equilibrium")]
#[pyfunction]
pub(super) fn equilibrium<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EconomySpec", econ::equilibrium)
}

#[doc = pydoc!("finstack_quant.econ._models", "transform")]
#[pyfunction]
pub(super) fn transform(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = integer)] code: u8,
) -> PyResult<Vec<f64>> {
    let values = vector(values, "values")?;
    py.detach(|| econ::transform(&values, code))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._models", "inverse_transform")]
#[pyfunction]
pub(super) fn inverse_transform(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = integer)] code: u8,
    anchors: &Bound<'_, PyAny>,
) -> PyResult<Vec<f64>> {
    let values = vector(values, "values")?;
    let anchors = vector(anchors, "anchors")?;
    py.detach(|| econ::inverse_transform(&values, code, &anchors))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._models", "equilibrium_table")]
#[pyfunction]
pub(super) fn equilibrium_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "EquilibriumFit", econ::EquilibriumFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._models", "balance_table")]
#[pyfunction]
pub(super) fn balance_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "BalanceFit", econ::BalanceFit::to_table)
}
