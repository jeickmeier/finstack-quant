//! Python bindings for day-count conventions from [`finstack_quant_core::dates`].

use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{label_enum, typed_or_label, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::dates::{
    DayCount, DayCountContext, DayCountContextState, VolatilityClock,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCount")]
#[pyclass(
    name = "DayCount",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyDayCount {
    /// Inner day-count convention.
    pub(crate) inner: DayCount,
}

impl PyDayCount {
    /// Build from an existing Rust [`DayCount`].
    pub(crate) const fn from_inner(inner: DayCount) -> Self {
        Self { inner }
    }
}

typed_or_label!(
    pub(crate) fn extract_day_count -> DayCount,
    PyDayCount,
    "DayCount or str",
    |label| label.parse().map_err(core_to_py)
);

/// Resolve the optional ``ctx`` argument of a year-fraction call.
pub(crate) fn resolve_context(
    ctx: Option<&PyDayCountContext>,
) -> PyResult<DayCountContext<'static>> {
    match ctx {
        Some(c) => c.to_rust_ctx(),
        None => Ok(DayCountContext::default()),
    }
}

label_enum!(PyDayCount, DayCount, "DayCount", module = "finstack_quant.core.dates._daycount", from_name, {
    ONE_ONE => OneOne,
    ACT_360 => Act360,
    ACT_365F => Act365F,
    ACT_365L => Act365L,
    NL_365 => Nl365,
    THIRTY_360 => Thirty360,
    THIRTY_360_ISDA => Thirty360Isda,
    THIRTY_E_360 => ThirtyE360,
    THIRTY_E_360_ISDA => ThirtyE360Isda,
    ACT_ACT => ActAct,
    ACT_ACT_ISMA => ActActIsma,
    ACT_ACT_AFB => ActActAfb,
    THIRTY_360_IT => Thirty360It,
    BUS_252 => Bus252,
});

#[pymethods]
impl PyDayCount {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCount.year_fraction")]
    #[pyo3(signature = (start, end, ctx=None))]
    fn year_fraction(
        &self,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        ctx: Option<&PyDayCountContext>,
    ) -> PyResult<f64> {
        let s = py_to_date(start)?;
        let e = py_to_date(end)?;
        let context = resolve_context(ctx)?;
        self.inner.year_fraction(s, e, context).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCount.signed_year_fraction")]
    #[pyo3(signature = (start, end, ctx=None))]
    fn signed_year_fraction(
        &self,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        ctx: Option<&PyDayCountContext>,
    ) -> PyResult<f64> {
        let s = py_to_date(start)?;
        let e = py_to_date(end)?;
        let context = resolve_context(ctx)?;
        self.inner
            .signed_year_fraction(s, e, context)
            .map_err(core_to_py)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext")]
#[pyclass(
    name = "DayCountContext",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyDayCountContext {
    /// Serializable state; the live calendar is resolved on each use.
    pub(crate) inner: DayCountContextState,
}

impl PyDayCountContext {
    /// Wrap an existing [`DayCountContextState`].
    pub(crate) const fn from_inner(inner: DayCountContextState) -> Self {
        Self { inner }
    }

    /// Resolve to a runtime [`DayCountContext`] using the global calendar registry.
    ///
    /// # Errors
    ///
    /// Raises ``KeyError`` when ``calendar_id`` is set but cannot be resolved
    /// in the global calendar registry.
    fn to_rust_ctx(&self) -> PyResult<DayCountContext<'static>> {
        // Routes through the core registry error so unknown codes surface
        // "Did you mean …?" suggestions instead of a bare message.
        self.inner.to_ctx().map_err(core_to_py)
    }
}

#[pymethods]
impl PyDayCountContext {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext.__init__")]
    #[new]
    #[pyo3(signature = (calendar_id=None, frequency=None, bus_basis=None, coupon_period=None, end_is_termination_date=None))]
    fn new(
        calendar_id: Option<String>,
        frequency: Option<&Bound<'_, PyAny>>,
        bus_basis: Option<u16>,
        coupon_period: Option<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        end_is_termination_date: Option<bool>,
    ) -> PyResult<Self> {
        let coupon_period = coupon_period
            .map(|(s, e)| Ok::<_, PyErr>((py_to_date(&s)?, py_to_date(&e)?)))
            .transpose()?;
        let frequency = frequency.map(extract_tenor).transpose()?;
        let inner = DayCountContextState::try_new(
            calendar_id,
            frequency,
            bus_basis,
            coupon_period,
            end_is_termination_date,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext.coupon_period")]
    #[getter]
    fn coupon_period<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
        self.inner
            .get_coupon_period()
            .map(|(s, e)| Ok((date_to_py(py, s)?, date_to_py(py, e)?)))
            .transpose()
    }

    fn __repr__(&self) -> String {
        let state = &self.inner;
        let calendar_id = match state.get_calendar_id() {
            Some(s) => format!("'{s}'"),
            None => "None".to_string(),
        };
        let frequency = match state.get_frequency() {
            Some(t) => format!("Tenor.parse('{t}')"),
            None => "None".to_string(),
        };
        let bus_basis = state
            .get_bus_basis()
            .map_or_else(|| "None".to_string(), |b| b.to_string());
        let coupon_period = match state.get_coupon_period() {
            Some((s, e)) => format!("('{s}', '{e}')"),
            None => "None".to_string(),
        };
        let flag = match state.get_end_is_termination_date() {
            Some(true) => "True",
            Some(false) => "False",
            None => "None",
        };
        format!(
            "DayCountContext(calendar_id={calendar_id}, frequency={frequency}, bus_basis={bus_basis}, coupon_period={coupon_period}, end_is_termination_date={flag})"
        )
    }
}

crate::bindings::macros::py_getters!(PyDayCountContext |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext.calendar_id")]
    calendar_id -> Option<&str> = s.inner.get_calendar_id();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext.frequency")]
    frequency -> Option<PyTenor> = s.inner.get_frequency().map(PyTenor::from_inner);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext.bus_basis")]
    bus_basis -> Option<u16> = s.inner.get_bus_basis();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._daycount", "DayCountContext.end_is_termination_date")]
    end_is_termination_date -> Option<bool> = s.inner.get_end_is_termination_date();
});

wire_methods!(
    PyDayCountContext,
    DayCountContextState,
    "DayCountContext",
    module = "finstack_quant.core.dates._daycount"
);

#[derive(Clone)]
#[pyclass(
    name = "VolatilityClock",
    module = "finstack_quant.core.dates",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.core.dates._daycount", "VolatilityClock")]
pub struct PyVolatilityClock {
    /// Inner volatility clock.
    pub(crate) inner: VolatilityClock,
}

impl PyVolatilityClock {
    /// Wrap an existing [`VolatilityClock`].
    pub(crate) const fn from_inner(inner: VolatilityClock) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyVolatilityClock {
    #[new]
    #[pyo3(signature = (reference_date, day_count, context=None))]
    #[doc = pydoc!("finstack_quant.core.dates._daycount", "VolatilityClock.__init__")]
    fn new(
        reference_date: &Bound<'_, PyAny>,
        day_count: &Bound<'_, PyAny>,
        context: Option<PyRef<'_, PyDayCountContext>>,
    ) -> PyResult<Self> {
        let reference = py_to_date(reference_date)?;
        let convention = extract_day_count(day_count)?;
        let ctx = context.map(|c| c.inner.clone()).unwrap_or_default();
        let inner = VolatilityClock::try_new(reference, convention, ctx).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[getter]
    #[doc = pydoc!("finstack_quant.core.dates._daycount", "VolatilityClock.reference_date")]
    fn reference_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_reference_date())
    }

    #[doc = pydoc!("finstack_quant.core.dates._daycount", "VolatilityClock.expiry_time")]
    fn expiry_time(&self, expiry_date: &Bound<'_, PyAny>) -> PyResult<f64> {
        let expiry = py_to_date(expiry_date)?;
        self.inner.expiry_time(expiry).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "VolatilityClock(reference_date={}, day_count='{}')",
            self.inner.get_reference_date(),
            self.inner.get_day_count()
        )
    }
}

crate::bindings::macros::py_getters!(PyVolatilityClock |s| {
    #[doc = pydoc!("finstack_quant.core.dates._daycount", "VolatilityClock.day_count")]
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.get_day_count());
    #[doc = pydoc!("finstack_quant.core.dates._daycount", "VolatilityClock.context")]
    context -> PyDayCountContext = PyDayCountContext::from_inner(s.inner.get_context().clone());
});

wire_methods!(
    PyVolatilityClock,
    VolatilityClock,
    "VolatilityClock",
    module = "finstack_quant.core.dates._daycount"
);

/// Register day-count types on the `finstack_quant.core.dates` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDayCount>()?;
    m.add_class::<PyDayCountContext>()?;
    m.add_class::<PyVolatilityClock>()?;
    Ok(())
}

/// Names exported from this submodule.
pub const EXPORTS: &[&str] = &["DayCount", "DayCountContext", "VolatilityClock"];
