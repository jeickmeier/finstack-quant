//! Cashflow schedule construction from a build spec.

use super::builder::schedule::PyCashFlowSchedule;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::date_utils::opt_py_to_date;
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::CashflowScheduleBuildSpec;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.cashflows._schedule_json", "build_cashflow_schedule")]
#[pyfunction]
#[pyo3(
    signature = (spec, market=None, as_of=None),
    text_signature = "(spec, market=None, as_of=None)"
)]
pub(super) fn build_cashflow_schedule(
    py: Python<'_>,
    spec: &Bound<'_, PyAny>,
    market: Option<PyRef<'_, PyMarketContext>>,
    as_of: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyCashFlowSchedule> {
    let spec: CashflowScheduleBuildSpec =
        crate::bindings::json_bridge::py_to_serde(py, spec, "CashflowScheduleBuildSpec")?;
    let market = market.map(|market| market.inner.clone());
    let as_of = opt_py_to_date(as_of)?;
    py.detach(move || spec.build_as_of(market.as_ref(), as_of))
        .map(PyCashFlowSchedule::from_inner)
        .map_err(crate::errors::core_to_py)
}
