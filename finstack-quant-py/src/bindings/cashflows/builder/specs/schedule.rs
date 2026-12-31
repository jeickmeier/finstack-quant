//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::macros::{label_enum, py_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::{PrincipalExchange, ScheduleParams};
use pyo3::prelude::*;

use crate::bindings::core::dates::calendar::PyBusinessDayConvention;
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::schedule::{PyGridMode, PyStubKind};
use crate::bindings::core::dates::tenor::PyTenor;
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.schedule", "PrincipalExchange")]
#[pyclass(
    name = "PrincipalExchange",
    module = "finstack_quant.cashflows.builder",
    frozen,
    eq,
    hash
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyPrincipalExchange {
    /// Inner principal-exchange policy.
    pub(crate) inner: PrincipalExchange,
}

label_enum!(
    PyPrincipalExchange,
    PrincipalExchange,
    "PrincipalExchange",
    module = "finstack_quant.cashflows.builder._specs.schedule",
    serde_label,
    {
        NONE => None,
        INITIAL_AND_FINAL => InitialAndFinal,
    }
);

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.schedule", "ScheduleParams")]
#[pyclass(
    name = "ScheduleParams",
    module = "finstack_quant.cashflows.builder",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyScheduleParams {
    /// Inner schedule-generation parameters.
    pub(crate) inner: ScheduleParams,
}

impl PyScheduleParams {
    /// Build from an existing Rust [`ScheduleParams`].
    pub(crate) fn from_inner(inner: ScheduleParams) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyScheduleParams,
    ScheduleParams,
    "ScheduleParams",
    module = "finstack_quant.cashflows.builder._specs.schedule",
    validate
);

#[pymethods]
impl PyScheduleParams {
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.schedule", "ScheduleParams.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, frequency, day_count, business_day_convention, stub, grid, adjust_accrual_dates, calendar_id=None, payment_lag_days=0)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: ScheduleParams =
            crate::bindings::json_bridge::fields_from_py(py, fields, "ScheduleParams")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.schedule", "ScheduleParams.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }
}

crate::bindings::macros::serde_repr!(PyScheduleParams, "ScheduleParams");

py_getters!(PyScheduleParams("ScheduleParams", module = "finstack_quant.cashflows.builder._specs.schedule") |s| {
    frequency -> PyTenor = PyTenor::from_inner(s.inner.get_frequency());

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.get_day_count());

    business_day_convention -> PyBusinessDayConvention = PyBusinessDayConvention::from_inner(s.inner.get_business_day_convention());

    calendar_id -> Option<String> = s.inner.get_calendar_id().map(ToString::to_string);

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.get_stub());

    payment_lag_days -> i32 = s.inner.get_payment_lag_days();

    grid -> PyGridMode = PyGridMode { inner: s.inner.get_grid() };

    adjust_accrual_dates -> bool = s.inner.get_adjust_accrual_dates();
});
