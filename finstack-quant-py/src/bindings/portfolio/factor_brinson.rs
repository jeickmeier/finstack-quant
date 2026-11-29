//! Python bindings for Factor-Brinson unified attribution (Jeet & Partani 2023).
//!
//! Binds `finstack_quant_portfolio::factor_brinson::factor_brinson_attribution`. The typed
//! entry point returns a `Py*` wrapper; the paired `*_json` function keeps
//! the exact JSON wire string. `factor_returns` is a plain numeric list
//! rather than embedded in the JSON payload because it is typically produced
//! by `finstack_quant.analytics.constrained_least_squares`.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::portfolio_to_py;

/// Column schema for [`PyFactorBrinsonResult::to_arrow_table`] (per-factor
/// contributions).
const FACTOR_CONTRIBUTION_COLUMNS: &[(&str, &str)] = &[
    ("factor", "str"),
    ("active_loading", "float64"),
    ("factor_return", "float64"),
    ("contribution", "float64"),
];

/// Column schema for
/// [`PyFactorBrinsonResult::to_asset_contributions_table`].
const ASSET_CONTRIBUTION_COLUMNS: &[(&str, &str)] = &[
    ("asset", "str"),
    ("specific_return", "float64"),
    ("active_weight", "float64"),
    ("contribution", "float64"),
];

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

crate::bindings::macros::wire_methods!(
    PyFactorBrinsonResult,
    finstack_quant_portfolio::factor_brinson::FactorBrinsonResult,
    "FactorBrinsonResult",
    module = "finstack_quant.portfolio._factor_brinson"
);

#[pymethods]
impl PyFactorBrinsonResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.portfolio_return")]
    #[getter]
    fn portfolio_return(&self) -> f64 {
        self.inner.portfolio_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.benchmark_return")]
    #[getter]
    fn benchmark_return(&self) -> f64 {
        self.inner.benchmark_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.active_return")]
    #[getter]
    fn active_return(&self) -> f64 {
        self.inner.active_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.allocation")]
    #[getter]
    fn allocation(&self) -> f64 {
        self.inner.allocation
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.selection")]
    #[getter]
    fn selection(&self) -> f64 {
        self.inner.selection
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.factor_contributions")]
    #[getter]
    fn factor_contributions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.factor_contributions)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.asset_contributions")]
    #[getter]
    fn asset_contributions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.asset_contributions)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_brinson", "FactorBrinsonResult.to_asset_contributions_table")]
    fn to_asset_contributions_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.asset_contributions, ASSET_CONTRIBUTION_COLUMNS)
    }

    fn __repr__(&self) -> String {
        format!(
            "FactorBrinsonResult(factors={}, assets={}, active_return={})",
            self.inner.factor_contributions.len(),
            self.inner.asset_contributions.len(),
            self.inner.active_return,
        )
    }
}

impl PyFactorBrinsonResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(
            &self.inner.factor_contributions,
            FACTOR_CONTRIBUTION_COLUMNS,
        )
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
