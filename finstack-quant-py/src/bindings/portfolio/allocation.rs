//! Python bindings for lightweight strategy allocation.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;

use finstack_quant_portfolio::allocation::{
    StrategyAllocationInput, WeightAllocationSpec, default_money_decimal_places,
};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput")]
#[pyclass(
    name = "StrategyAllocationInput",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyStrategyAllocationInput {
    inner: StrategyAllocationInput,
}

crate::bindings::macros::serde_repr!(PyStrategyAllocationInput, "StrategyAllocationInput");

#[pymethods]
impl PyStrategyAllocationInput {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput.__init__")]
    #[new]
    #[pyo3(signature = (id, *, fixed_weight=None, returns=None, risk_budget=None))]
    fn new(
        id: String,
        fixed_weight: Option<f64>,
        returns: Option<Vec<f64>>,
        risk_budget: Option<f64>,
    ) -> Self {
        Self {
            inner: StrategyAllocationInput {
                id,
                fixed_weight,
                returns: returns.unwrap_or_default(),
                risk_budget,
            },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec")]
#[pyclass(
    name = "WeightAllocationSpec",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
struct PyWeightAllocationSpec {
    inner: WeightAllocationSpec,
}

crate::bindings::macros::serde_repr!(PyWeightAllocationSpec, "WeightAllocationSpec");

#[pymethods]
impl PyWeightAllocationSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.__init__")]
    #[new]
    #[pyo3(signature = (scheme, total_capital, strategies, *, covariance=None, money_decimal_places=None))]
    fn new(
        scheme: &str,
        total_capital: f64,
        strategies: Vec<PyRef<'_, PyStrategyAllocationInput>>,
        covariance: Option<&Bound<'_, PyAny>>,
        money_decimal_places: Option<u32>,
    ) -> PyResult<Self> {
        let covariance = match covariance.filter(|cov| !cov.is_none()) {
            Some(cov) => {
                if let Some((flat, nrows, ncols)) =
                    crate::bindings::dataframe_utils::extract_2d_f64(cov, "covariance")?
                {
                    if nrows != ncols {
                        return Err(crate::errors::value_error(format!(
                            "covariance must be square, got {nrows} x {ncols}"
                        )));
                    }
                    Some(if ncols == 0 {
                        Vec::new()
                    } else {
                        flat.chunks_exact(ncols).map(|row| row.to_vec()).collect()
                    })
                } else {
                    Some(crate::bindings::dataframe_utils::extract_numeric_rows(
                        cov,
                        "covariance",
                    )?)
                }
            }
            None => None,
        };
        Ok(Self {
            inner: WeightAllocationSpec {
                scheme: crate::bindings::extract::parse_label(scheme, "scheme")?,
                total_capital,
                strategies: strategies
                    .into_iter()
                    .map(|strategy| strategy.inner.clone())
                    .collect(),
                covariance,
                money_decimal_places: money_decimal_places
                    .unwrap_or_else(default_money_decimal_places),
            },
        })
    }
}

/// Column schema for [`PyWeightAllocationResult::to_arrow_table`].
const ALLOCATION_COLUMNS: &[(&str, &str)] = &[
    ("id", "str"),
    ("weight", "float64"),
    ("capital", "float64"),
    ("volatility", "float64"),
    ("risk_contribution", "float64"),
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationResult")]
#[pyclass(
    name = "WeightAllocationResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyWeightAllocationResult {
    pub(crate) inner: finstack_quant_portfolio::allocation::WeightAllocationResult,
}

crate::bindings::macros::wire_methods!(
    PyWeightAllocationResult,
    finstack_quant_portfolio::allocation::WeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation"
);

#[pymethods]
impl PyWeightAllocationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationResult.scheme")]
    #[getter]
    fn scheme<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.scheme)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationResult.allocations")]
    #[getter]
    fn allocations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.allocations)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationResult.diagnostics")]
    #[getter]
    fn diagnostics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.diagnostics)
    }

    fn __repr__(&self) -> String {
        format!(
            "WeightAllocationResult(allocations={}, weights_sum={})",
            self.inner.allocations.len(),
            self.inner.diagnostics.weights_sum,
        )
    }
}

impl PyWeightAllocationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.allocations, ALLOCATION_COLUMNS)
    }
}

tabular_methods!(
    PyWeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "allocate_weights")]
#[pyfunction]
#[pyo3(text_signature = "(spec)")]
fn allocate_weights(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<PyWeightAllocationResult> {
    let spec = if let Ok(typed) = spec.cast::<PyWeightAllocationSpec>() {
        typed.try_borrow()?.inner.clone()
    } else {
        extract_records(py, spec, "spec")?
    };
    let inner = py
        .detach(move || finstack_quant_portfolio::allocation::allocate_weights(&spec))
        .map_err(portfolio_to_py)?;
    Ok(PyWeightAllocationResult { inner })
}

/// Register strategy allocation functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyStrategyAllocationInput>()?;
    m.add_class::<PyWeightAllocationSpec>()?;
    m.add_class::<PyWeightAllocationResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(allocate_weights, m)?)?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyStrategyAllocationInput,
    StrategyAllocationInput,
    "StrategyAllocationInput",
    module = "finstack_quant.portfolio._allocation"
);

crate::bindings::macros::wire_methods!(
    PyWeightAllocationSpec,
    WeightAllocationSpec,
    "WeightAllocationSpec",
    module = "finstack_quant.portfolio._allocation"
);

crate::bindings::macros::py_getters!(PyStrategyAllocationInput |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput.id")]
    id -> String = item.inner.id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput.fixed_weight")]
    fixed_weight -> Option<f64> = item.inner.fixed_weight;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput.returns")]
    returns -> Vec<f64> = item.inner.returns.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput.risk_budget")]
    risk_budget -> Option<f64> = item.inner.risk_budget;
});

crate::bindings::macros::py_getters!(PyWeightAllocationSpec |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.scheme")]
    scheme -> PyResult<String> = crate::bindings::extract::label(&item.inner.scheme);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.total_capital")]
    total_capital -> f64 = item.inner.total_capital;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.strategies")]
    strategies -> Vec<PyStrategyAllocationInput> = item.inner.strategies.iter().cloned().map(|inner| PyStrategyAllocationInput { inner }).collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.covariance")]
    covariance -> Option<Vec<Vec<f64>>> = item.inner.covariance.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.money_decimal_places")]
    money_decimal_places -> u32 = item.inner.money_decimal_places;
});
