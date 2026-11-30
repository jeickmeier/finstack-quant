use pyo3::prelude::*;
use pyo3::types::PyType;

use finstack_quant_portfolio::optimization::{OptimizationStatus, TradeSpec};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::core_to_py;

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
}

wire_methods!(
    PyOptimizationStatus,
    OptimizationStatus,
    "OptimizationStatus",
    module = "finstack_quant.portfolio._optimization.status_trade"
);
py_getters!(PyOptimizationStatus("OptimizationStatus", module = "finstack_quant.portfolio._optimization.status_trade") |s| {
    kind -> PyResult<String> = crate::bindings::extract::tag(&s.inner);
    message -> Option<String> = match &s.inner {
        OptimizationStatus::Error { message } => Some(message.clone()),
        _ => None,
    };
    is_feasible -> bool = s.inner.is_feasible();
});
serde_repr!(PyOptimizationStatus, "OptimizationStatus", variant);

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

wire_methods!(
    PyTradeSpec,
    TradeSpec,
    "TradeSpec",
    module = "finstack_quant.portfolio._optimization.status_trade"
);
py_getters!(PyTradeSpec("TradeSpec", module = "finstack_quant.portfolio._optimization.status_trade") |s| {
    trade_type -> PyTradeType = PyTradeType {
        inner: s.inner.trade_type,
    };
    direction -> PyTradeDirection = PyTradeDirection {
        inner: s.inner.direction,
    };
    position_id -> String = s.inner.position_id.as_str().to_owned();
    instrument_id -> String = s.inner.instrument_id.clone();
    current_quantity -> f64 = s.inner.current_quantity;
    target_quantity -> f64 = s.inner.target_quantity;
    delta_quantity -> f64 = s.inner.delta_quantity;
    current_weight -> f64 = s.inner.current_weight;
    target_weight -> f64 = s.inner.target_weight;
});
serde_repr!(PyTradeSpec, "TradeSpec");

impl PyTradeSpec {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyTradeSpec,
    "TradeSpec",
    module = "finstack_quant.portfolio._optimization.status_trade"
);
