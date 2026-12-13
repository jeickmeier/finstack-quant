//! Python bindings for `finstack_quant_core::math::special_functions`.

use crate::bindings::dataframe_utils::real;
use finstack_quant_core::math::special_functions;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "norm_cdf")]
#[pyfunction]
#[pyo3(text_signature = "(x)")]
fn norm_cdf(#[pyo3(from_py_with = real)] x: f64) -> PyResult<f64> {
    special_functions::norm_cdf(x).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "log_norm_cdf")]
#[pyfunction]
#[pyo3(text_signature = "(x)")]
fn log_norm_cdf(#[pyo3(from_py_with = real)] x: f64) -> PyResult<f64> {
    special_functions::log_norm_cdf(x).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "norm_pdf")]
#[pyfunction]
#[pyo3(text_signature = "(x)")]
fn norm_pdf(#[pyo3(from_py_with = real)] x: f64) -> PyResult<f64> {
    special_functions::norm_pdf(x).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "norm_cdf_with_params")]
#[pyfunction]
#[pyo3(text_signature = "(x, mean, std_dev)")]
fn norm_cdf_with_params(
    #[pyo3(from_py_with = real)] x: f64,
    #[pyo3(from_py_with = real)] mean: f64,
    #[pyo3(from_py_with = real)] std_dev: f64,
) -> PyResult<f64> {
    special_functions::norm_cdf_with_params(x, mean, std_dev).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "norm_pdf_with_params")]
#[pyfunction]
#[pyo3(text_signature = "(x, mean, std_dev)")]
fn norm_pdf_with_params(
    #[pyo3(from_py_with = real)] x: f64,
    #[pyo3(from_py_with = real)] mean: f64,
    #[pyo3(from_py_with = real)] std_dev: f64,
) -> PyResult<f64> {
    special_functions::norm_pdf_with_params(x, mean, std_dev).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "standard_normal_inv_cdf")]
#[pyfunction]
#[pyo3(text_signature = "(p)")]
fn standard_normal_inv_cdf(#[pyo3(from_py_with = real)] p: f64) -> PyResult<f64> {
    special_functions::standard_normal_inv_cdf(p).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "erf")]
#[pyfunction]
#[pyo3(text_signature = "(x)")]
fn erf(#[pyo3(from_py_with = real)] x: f64) -> PyResult<f64> {
    special_functions::erf(x).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "ln_gamma")]
#[pyfunction]
#[pyo3(text_signature = "(x)")]
fn ln_gamma(#[pyo3(from_py_with = real)] x: f64) -> PyResult<f64> {
    special_functions::ln_gamma(x).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "student_t_cdf")]
#[pyfunction]
#[pyo3(text_signature = "(x, df)")]
fn student_t_cdf(
    #[pyo3(from_py_with = real)] x: f64,
    #[pyo3(from_py_with = real)] df: f64,
) -> PyResult<f64> {
    special_functions::student_t_cdf(x, df).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "student_t_inv_cdf")]
#[pyfunction]
#[pyo3(text_signature = "(p, df)")]
fn student_t_inv_cdf(
    #[pyo3(from_py_with = real)] p: f64,
    #[pyo3(from_py_with = real)] df: f64,
) -> PyResult<f64> {
    special_functions::student_t_inv_cdf(p, df).map_err(core_to_py)
}

/// Build the `finstack_quant.core.math.special_functions` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "special_functions")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.math.special_functions", "__module__"),
    )?;

    m.add_function(wrap_pyfunction!(norm_cdf, &m)?)?;
    m.add_function(wrap_pyfunction!(log_norm_cdf, &m)?)?;
    m.add_function(wrap_pyfunction!(norm_pdf, &m)?)?;
    m.add_function(wrap_pyfunction!(norm_cdf_with_params, &m)?)?;
    m.add_function(wrap_pyfunction!(norm_pdf_with_params, &m)?)?;
    m.add_function(wrap_pyfunction!(standard_normal_inv_cdf, &m)?)?;
    m.add_function(wrap_pyfunction!(erf, &m)?)?;
    m.add_function(wrap_pyfunction!(ln_gamma, &m)?)?;
    m.add_function(wrap_pyfunction!(student_t_cdf, &m)?)?;
    m.add_function(wrap_pyfunction!(student_t_inv_cdf, &m)?)?;

    let all = PyList::new(
        py,
        [
            "erf",
            "ln_gamma",
            "log_norm_cdf",
            "norm_cdf",
            "norm_cdf_with_params",
            "norm_pdf",
            "norm_pdf_with_params",
            "standard_normal_inv_cdf",
            "student_t_cdf",
            "student_t_inv_cdf",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
