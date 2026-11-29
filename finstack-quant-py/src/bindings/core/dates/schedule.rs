//! Python bindings for schedule generation from [`finstack_quant_core::dates`].

use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::tenor::extract_tenor;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{label_enum, tabular_methods, typed_or_label, wire_methods};
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;
use finstack_quant_core::dates::{GridMode, Schedule, ScheduleBuilder, ScheduleSpec, StubKind};
use pyo3::prelude::*;
use pyo3::types::{PyIterator, PyList, PyModule};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "StubKind")]
#[pyclass(
    name = "StubKind",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyStubKind {
    /// Inner stub-kind variant.
    pub(crate) inner: StubKind,
}

impl PyStubKind {
    /// Build from an existing Rust [`StubKind`].
    pub(crate) const fn from_inner(inner: StubKind) -> Self {
        Self { inner }
    }
}

label_enum!(PyStubKind, StubKind, "StubKind", module = "finstack_quant.core.dates._schedule", from_name, {
    NONE => None,
    SHORT_FRONT => ShortFront,
    SHORT_BACK => ShortBack,
    LONG_FRONT => LongFront,
    LONG_BACK => LongBack,
});

typed_or_label!(
    fn extract_stub_kind -> StubKind,
    PyStubKind,
    "StubKind or str",
    |label| label.parse().map_err(core_to_py)
);

/// Extract a stub rule, using the caller's fallback for Python `None`.
///
/// # Arguments
///
/// * `obj` - Python stub wrapper, convention name, or `None`.
/// * `default` - Rule applied only when the Python value is `None`.
pub(crate) fn extract_stub_kind_or(
    obj: &Bound<'_, PyAny>,
    default: StubKind,
) -> PyResult<StubKind> {
    if obj.is_none() {
        return Ok(default);
    }
    extract_stub_kind(obj)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "GridMode")]
#[pyclass(
    name = "GridMode",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyGridMode {
    /// Inner grid-mode variant.
    pub(crate) inner: GridMode,
}

label_enum!(PyGridMode, GridMode, "GridMode", module = "finstack_quant.core.dates._schedule", from_name, {
    NATURAL => Natural,
    END_OF_MONTH => EndOfMonth,
    QUARTERLY_IMM => QuarterlyImm,
});

typed_or_label!(
    fn extract_grid_mode -> GridMode,
    PyGridMode,
    "GridMode or str",
    |label| label.parse().map_err(core_to_py)
);

/// Convert a Python spec ``dict`` into a [`ScheduleSpec`].
fn extract_schedule_spec(obj: &Bound<'_, PyAny>) -> PyResult<ScheduleSpec> {
    crate::bindings::module_utils::py_to_serde(obj.py(), obj, "ScheduleSpec")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "Schedule")]
#[pyclass(
    name = "Schedule",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PySchedule {
    /// Inner Rust schedule.
    pub(crate) inner: Schedule,
}

impl PySchedule {
    /// Build from an existing Rust [`Schedule`].
    pub(crate) fn from_inner(inner: Schedule) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PySchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "Schedule.builder")]
    #[staticmethod]
    #[pyo3(text_signature = "(start, end)")]
    fn builder(start: &Bound<'_, PyAny>, end: &Bound<'_, PyAny>) -> PyResult<PyScheduleBuilder> {
        Ok(PyScheduleBuilder {
            inner: Schedule::builder(py_to_date(start)?, py_to_date(end)?).map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "Schedule.from_spec")]
    #[staticmethod]
    #[pyo3(text_signature = "(spec)")]
    fn from_spec(spec: &Bound<'_, PyAny>) -> PyResult<Self> {
        Schedule::from_spec(extract_schedule_spec(spec)?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "Schedule.dates")]
    #[getter]
    fn dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        crate::bindings::date_utils::dates_to_pylist(py, self.inner.get_dates())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "Schedule.payment_dates")]
    #[getter]
    fn payment_dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        crate::bindings::date_utils::dates_to_pylist(py, self.inner.get_payment_dates())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "Schedule.fixing_dates")]
    #[getter]
    fn fixing_dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        crate::bindings::date_utils::dates_to_pylist(py, self.inner.get_fixing_dates())
    }

    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        PyList::new(py, self.dates(py)?)?.into_any().try_iter()
    }

    fn __len__(&self) -> usize {
        self.inner.get_dates().len()
    }

    fn __repr__(&self) -> String {
        match (
            self.inner.get_dates().first(),
            self.inner.get_dates().last(),
        ) {
            (Some(first), Some(last)) => format!(
                "Schedule('{first}'..'{last}', periods={})",
                self.inner.get_dates().len().saturating_sub(1)
            ),
            _ => "Schedule(periods=0)".to_string(),
        }
    }
}

impl PySchedule {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let dates = self.inner.get_dates();
        let n = dates.len().saturating_sub(1);
        let starts = &dates[..n];
        let ends = &dates[1..];
        let fixing_dates: Vec<Option<finstack_quant_core::dates::Date>> =
            if self.inner.get_fixing_dates().is_empty() {
                vec![None; n]
            } else {
                self.inner
                    .get_fixing_dates()
                    .iter()
                    .copied()
                    .map(Some)
                    .collect()
            };
        TableBuilder::new()
            .date("period_start", starts)?
            .date("period_end", ends)?
            .date("payment_date", self.inner.get_payment_dates())?
            .nullable_date("fixing_date", &fixing_dates)?
            .build()
    }
}

tabular_methods!(
    PySchedule,
    "Schedule",
    module = "finstack_quant.core.dates._schedule"
);
wire_methods!(
    PySchedule,
    Schedule,
    "Schedule",
    module = "finstack_quant.core.dates._schedule"
);

/// Registry id for a ``HolidayCalendar`` wrapper or calendar-id string.
///
/// Wrappers contribute their canonical code. Strings are stored as given and
/// resolved strictly by the Rust build.
fn calendar_code(obj: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(cal) =
        obj.extract::<PyRef<'_, crate::bindings::core::dates::calendar::PyHolidayCalendar>>()
    {
        return Ok(cal.canonical_code().to_string());
    }
    if let Ok(code) = obj.extract::<String>() {
        return Ok(code);
    }
    Err(crate::errors::type_error(
        "expected HolidayCalendar or str calendar code",
    ))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder")]
#[pyclass(
    name = "ScheduleBuilder",
    module = "finstack_quant.core.dates",
    skip_from_py_object
)]
pub struct PyScheduleBuilder {
    /// Canonical Rust builder accumulating the choices.
    inner: ScheduleBuilder,
}

#[pymethods]
impl PyScheduleBuilder {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.frequency")]
    fn frequency<'py>(
        mut slf: PyRefMut<'py, Self>,
        frequency: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = slf.inner.clone().frequency(extract_tenor(frequency)?);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.stub_rule")]
    fn stub_rule<'py>(
        mut slf: PyRefMut<'py, Self>,
        stub: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = slf.inner.clone().stub_rule(extract_stub_kind(stub)?);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.grid")]
    fn grid<'py>(
        mut slf: PyRefMut<'py, Self>,
        grid: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = slf.inner.clone().grid(extract_grid_mode(grid)?);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.unadjusted")]
    fn unadjusted(mut slf: PyRefMut<'_, Self>) -> PyRefMut<'_, Self> {
        slf.inner = slf.inner.clone().unadjusted();
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.adjust_with")]
    fn adjust_with<'py>(
        mut slf: PyRefMut<'py, Self>,
        convention: &Bound<'_, PyAny>,
        calendar: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let convention = extract_business_day_convention(convention)?;
        let calendar = calendar_code(calendar)?;
        slf.inner = slf.inner.clone().adjust_with(convention, &calendar);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.payment_lag_days")]
    fn payment_lag_days(mut slf: PyRefMut<'_, Self>, lag: i32) -> PyRefMut<'_, Self> {
        slf.inner = slf.inner.clone().payment_lag_days(lag);
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.fixing_lag_business_days")]
    fn fixing_lag_business_days(mut slf: PyRefMut<'_, Self>, lag: i32) -> PyRefMut<'_, Self> {
        slf.inner = slf.inner.clone().fixing_lag_business_days(lag);
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.to_spec")]
    #[pyo3(text_signature = "($self)")]
    fn to_spec<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let spec = self.inner.to_spec().map_err(core_to_py)?;
        crate::bindings::json_bridge::serde_to_py(py, &spec)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._schedule", "ScheduleBuilder.build")]
    fn build(&self) -> PyResult<PySchedule> {
        self.inner
            .clone()
            .build()
            .map(PySchedule::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        match self.inner.to_spec() {
            Ok(spec) => format!(
                "ScheduleBuilder(start='{}', end='{}', frequency='{}', grid='{}')",
                spec.start, spec.end, spec.frequency, spec.grid,
            ),
            Err(_) => "ScheduleBuilder(incomplete)".to_string(),
        }
    }
}

/// Register schedule types on the `finstack_quant.core.dates` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyStubKind>()?;
    m.add_class::<PyGridMode>()?;
    m.add_class::<PySchedule>()?;
    m.add_class::<PyScheduleBuilder>()?;
    Ok(())
}

/// Names exported from this submodule.
pub const EXPORTS: &[&str] = &["StubKind", "GridMode", "Schedule", "ScheduleBuilder"];
