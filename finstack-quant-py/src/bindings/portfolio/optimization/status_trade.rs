use pyo3::prelude::*;
use pyo3::types::PyType;

use finstack_quant_portfolio::optimization::{OptimizationStatus, TradeSpec};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_object_to_single_row_arrow_table;

use super::enums::{PyTradeDirection, PyTradeType};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus")]
#[pyclass(
    name = "OptimizationStatus",
    module = "finstack_quant.portfolio",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct PyOptimizationStatus {
    pub(crate) inner: OptimizationStatus,
}

impl PyOptimizationStatus {
    pub(crate) fn from_inner(inner: OptimizationStatus) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyOptimizationStatus {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.optimal")]
    #[classmethod]
    fn optimal(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(OptimizationStatus::Optimal)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.unbounded")]
    #[classmethod]
    fn unbounded(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(OptimizationStatus::Unbounded)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.infeasible")]
    #[classmethod]
    fn infeasible(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(OptimizationStatus::Infeasible)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.error")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, message)")]
    fn error(_cls: &Bound<'_, PyType>, message: String) -> Self {
        Self::from_inner(OptimizationStatus::Error { message })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::tag(&self.inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.message")]
    #[getter]
    fn message(&self) -> Option<String> {
        match &self.inner {
            OptimizationStatus::Error { message } => Some(message.clone()),
            _ => None,
        }
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!("OptimizationStatus.{}(...)", self.kind()?))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec")]
#[pyclass(
    name = "TradeSpec",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyTradeSpec {
    pub(crate) inner: TradeSpec,
}

impl PyTradeSpec {
    pub(crate) fn from_inner(inner: TradeSpec) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTradeSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.trade_type")]
    #[getter]
    fn trade_type(&self) -> PyTradeType {
        PyTradeType {
            inner: self.inner.trade_type,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.direction")]
    #[getter]
    fn direction(&self) -> PyTradeDirection {
        PyTradeDirection {
            inner: self.inner.direction,
        }
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "TradeSpec(position_id={:?}, instrument_id={:?}, direction={:?}, delta_quantity={})",
            self.inner.position_id.as_str(),
            self.inner.instrument_id,
            crate::bindings::extract::label(&self.inner.direction)?,
            self.inner.delta_quantity,
        ))
    }
}

impl PyTradeSpec {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_object_to_single_row_arrow_table(
            &self.inner,
            &[
                ("position_id", "str"),
                ("instrument_id", "str"),
                ("trade_type", "str"),
                ("current_quantity", "float64"),
                ("target_quantity", "float64"),
                ("delta_quantity", "float64"),
                ("direction", "str"),
                ("current_weight", "float64"),
                ("target_weight", "float64"),
            ],
        )
    }
}

tabular_methods!(
    PyTradeSpec,
    "TradeSpec",
    module = "finstack_quant.portfolio._optimization.status_trade"
);

crate::bindings::macros::wire_methods!(
    PyOptimizationStatus,
    OptimizationStatus,
    "OptimizationStatus",
    module = "finstack_quant.portfolio._optimization.status_trade"
);

crate::bindings::macros::wire_methods!(
    PyTradeSpec,
    TradeSpec,
    "TradeSpec",
    module = "finstack_quant.portfolio._optimization.status_trade"
);

crate::bindings::macros::py_getters!(PyOptimizationStatus |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "OptimizationStatus.is_feasible")]
    is_feasible -> bool = item.inner.is_feasible();
});

crate::bindings::macros::py_getters!(PyTradeSpec |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.position_id")]
    position_id -> String = item.inner.position_id.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.instrument_id")]
    instrument_id -> String = item.inner.instrument_id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.current_quantity")]
    current_quantity -> f64 = item.inner.current_quantity;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.target_quantity")]
    target_quantity -> f64 = item.inner.target_quantity;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.delta_quantity")]
    delta_quantity -> f64 = item.inner.delta_quantity;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.current_weight")]
    current_weight -> f64 = item.inner.current_weight;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.status_trade", "TradeSpec.target_weight")]
    target_weight -> f64 = item.inner.target_weight;
});
