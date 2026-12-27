//! Python bindings for DSCR / target-coverage debt sculpting.

use super::builder::schedule::PyCashFlowSchedule;
use super::builder::specs::PyAmortizationSpec;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::tag;
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_cashflows::sculpting::{
    SculptedDebtResult, SculptingRequest, sculpt_debt as rust_sculpt_debt,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.cashflows._sculpting", "SculptedDebtResult")]
#[pyclass(
    name = "SculptedDebtResult",
    module = "finstack_quant.cashflows",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PySculptedDebtResult {
    /// Inner sculpted debt result.
    pub(crate) inner: SculptedDebtResult,
}

impl PySculptedDebtResult {
    /// Construct from a Rust [`SculptedDebtResult`].
    pub(crate) fn from_inner(inner: SculptedDebtResult) -> Self {
        Self { inner }
    }

    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

plot_accessor!(
    PySculptedDebtResult,
    "SculptedDebtResult",
    module = "finstack_quant.cashflows._sculpting"
);

wire_methods!(
    PySculptedDebtResult,
    SculptedDebtResult,
    "SculptedDebtResult",
    module = "finstack_quant.cashflows._sculpting"
);

serde_repr!(PySculptedDebtResult, "SculptedDebtResult");

tabular_methods!(
    PySculptedDebtResult,
    "SculptedDebtResult",
    module = "finstack_quant.cashflows._sculpting"
);

py_getters!(PySculptedDebtResult("SculptedDebtResult", module = "finstack_quant.cashflows._sculpting") |s| {
    sized_principal -> PyMoney = PyMoney::from_inner(s.inner.sized_principal);
    unconstrained_principal -> PyMoney = PyMoney::from_inner(s.inner.unconstrained_principal);
    binding_constraint -> PyResult<String> = tag(&s.inner.binding_constraint);
    dscr_uplift_factor -> f64 = s.inner.dscr_uplift_factor;
    min_dscr -> f64 = s.inner.min_dscr;
    average_dscr -> f64 = s.inner.average_dscr;
    llcr -> Option<f64> = s.inner.llcr;
    amortization -> PyAmortizationSpec = PyAmortizationSpec {
        inner: s.inner.amortization.clone(),
    };
    schedule -> PyCashFlowSchedule = PyCashFlowSchedule::from_inner(s.inner.schedule.clone());
});

py_py_getters!(PySculptedDebtResult("SculptedDebtResult", module = "finstack_quant.cashflows._sculpting") |s, py, 'py| {
    periods -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.periods);
});

#[doc = pydoc!("finstack_quant.cashflows._sculpting", "sculpt_debt")]
#[pyfunction]
#[pyo3(
    signature = (request, market=None),
    text_signature = "(request, market=None)"
)]
pub(super) fn sculpt_debt(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    market: Option<PyRef<'_, PyMarketContext>>,
) -> PyResult<PySculptedDebtResult> {
    let req: SculptingRequest = py_to_serde(py, request, "SculptingRequest")?;
    let market = market.map(|m| m.inner.clone());
    py.detach(move || rust_sculpt_debt(&req, market.as_ref()))
        .map(PySculptedDebtResult::from_inner)
        .map_err(core_to_py)
}
