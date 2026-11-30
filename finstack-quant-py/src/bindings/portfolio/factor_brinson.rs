//! Python bindings for Factor-Brinson unified attribution (Jeet & Partani 2023).
//!
//! Binds `finstack_quant_portfolio::factor_brinson::factor_brinson_attribution`. The
//! entry point returns a typed `FactorBrinsonResult` wrapper. `factor_returns` is a plain numeric list
//! rather than embedded in the JSON payload because it is typically produced
//! by `finstack_quant.analytics.constrained_least_squares`.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult")]
#[pyclass(
    name = "FactorBrinsonResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyFactorBrinsonResult {
    pub(crate) inner: finstack_quant_portfolio::factor_brinson::FactorBrinsonResult,
}

wire_methods!(
    PyFactorBrinsonResult,
    finstack_quant_portfolio::factor_brinson::FactorBrinsonResult,
    "FactorBrinsonResult",
    module = "finstack_quant.portfolio._factor_brinson"
);
py_getters!(PyFactorBrinsonResult("FactorBrinsonResult", module = "finstack_quant.portfolio._factor_brinson") |s| {
    portfolio_return -> f64 = s.inner.portfolio_return;
    benchmark_return -> f64 = s.inner.benchmark_return;
    active_return -> f64 = s.inner.active_return;
    allocation -> f64 = s.inner.allocation;
    selection -> f64 = s.inner.selection;
});
serde_getters!(
    PyFactorBrinsonResult(
        "FactorBrinsonResult",
        module = "finstack_quant.portfolio._factor_brinson"
    ) | s
        | {
            factor_contributions = &s.inner.factor_contributions;
            asset_contributions = &s.inner.asset_contributions;
        }
);
serde_repr!(PyFactorBrinsonResult, "FactorBrinsonResult");

#[pymethods]
impl PyFactorBrinsonResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.to_asset_contributions_table")]
    fn to_asset_contributions_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_asset_contributions_table()
                .map_err(core_to_py)?,
        )
    }
}

impl PyFactorBrinsonResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyFactorBrinsonResult,
    "FactorBrinsonResult",
    module = "finstack_quant.portfolio._factor_brinson"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "factor_brinson_attribution")]
#[pyfunction]
#[pyo3(text_signature = "(input, factor_returns)")]
fn factor_brinson_attribution(
    py: Python<'_>,
    input: &Bound<'_, PyAny>,
    factor_returns: &Bound<'_, PyAny>,
) -> PyResult<PyFactorBrinsonResult> {
    let input = extract_records(py, input, "input")?;
    let factor_returns =
        crate::bindings::dataframe_utils::extract_f64_vec(factor_returns, "factor_returns")?;
    Ok(PyFactorBrinsonResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::factor_brinson::factor_brinson_attribution(
                &input,
                &factor_returns,
            )
            .map_err(portfolio_to_py)
        })?,
    })
}
/// Register factor-Brinson attribution functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyFactorBrinsonResult>()?;
    m.add_function(wrap_pyfunction!(factor_brinson_attribution, m)?)?;
    Ok(())
}
