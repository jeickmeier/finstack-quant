//! Python bindings for lightweight strategy allocation.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py};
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

wire_methods!(
    PyWeightAllocationResult,
    finstack_quant_portfolio::allocation::WeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation"
);
serde_getters!(
    PyWeightAllocationResult(
        "WeightAllocationResult",
        module = "finstack_quant.portfolio._allocation"
    ) | s
        | {
            scheme = &s.inner.scheme;
            allocations = &s.inner.allocations;
            diagnostics = &s.inner.diagnostics;
        }
);
serde_repr!(PyWeightAllocationResult, "WeightAllocationResult");

impl PyWeightAllocationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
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

wire_methods!(
    PyStrategyAllocationInput,
    StrategyAllocationInput,
    "StrategyAllocationInput",
    module = "finstack_quant.portfolio._allocation"
);

wire_methods!(
    PyWeightAllocationSpec,
    WeightAllocationSpec,
    "WeightAllocationSpec",
    module = "finstack_quant.portfolio._allocation"
);

py_getters!(PyStrategyAllocationInput("StrategyAllocationInput", module = "finstack_quant.portfolio._allocation") |s| {
    id -> String = s.inner.id.clone();
    fixed_weight -> Option<f64> = s.inner.fixed_weight;
    returns -> Vec<f64> = s.inner.returns.clone();
    risk_budget -> Option<f64> = s.inner.risk_budget;
});

py_getters!(PyWeightAllocationSpec("WeightAllocationSpec", module = "finstack_quant.portfolio._allocation") |s| {
    scheme -> PyResult<String> = crate::bindings::extract::label(&s.inner.scheme);
    total_capital -> f64 = s.inner.total_capital;
    strategies -> Vec<PyStrategyAllocationInput> = s
        .inner
        .strategies
        .iter()
        .cloned()
        .map(|inner| PyStrategyAllocationInput { inner })
        .collect();
    covariance -> Option<Vec<Vec<f64>>> = s.inner.covariance.clone();
    money_decimal_places -> u32 = s.inner.money_decimal_places;
});
