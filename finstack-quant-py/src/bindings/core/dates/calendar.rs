//! Python bindings for holiday calendars and business-day adjustment.

use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{label_enum, py_getters, typed_or_label};
use crate::errors::core_to_py;
use finstack_quant_core::dates::{
    BusinessDayConvention, CalendarMetadata, CalendarPeriod, CalendarSource, CoverageBasis,
    HolidayCalendar, adjust, available_calendars, calendar_by_id_strict,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;
use std::collections::BTreeMap;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "BusinessDayConvention")]
#[pyclass(
    name = "BusinessDayConvention",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyBusinessDayConvention {
    /// Inner convention variant.
    pub(crate) inner: BusinessDayConvention,
}

impl PyBusinessDayConvention {
    /// Build from an existing Rust [`BusinessDayConvention`].
    pub(crate) const fn from_inner(inner: BusinessDayConvention) -> Self {
        Self { inner }
    }
}

label_enum!(PyBusinessDayConvention, BusinessDayConvention, "BusinessDayConvention", module = "finstack_quant.core.dates._calendar", from_name, {
    UNADJUSTED => Unadjusted,
    FOLLOWING => Following,
    MODIFIED_FOLLOWING => ModifiedFollowing,
    PRECEDING => Preceding,
    MODIFIED_PRECEDING => ModifiedPreceding,
    NEAREST => Nearest,
});

typed_or_label!(
    pub(crate) fn extract_business_day_convention -> BusinessDayConvention,
    PyBusinessDayConvention,
    "BusinessDayConvention or str",
    |label| label.parse().map_err(core_to_py)
);

/// Resolve a calendar from a ``HolidayCalendar`` wrapper or a registry id.
///
/// String ids may join several calendars with ``+`` (``"nyse+gblo"``), which
/// resolves to the union calendar. Unknown ids raise ``KeyError`` with the
/// core registry's "Did you mean …?" suggestions.
pub(crate) fn extract_calendar(obj: &Bound<'_, PyAny>) -> PyResult<&'static dyn HolidayCalendar> {
    if let Ok(cal) = obj.extract::<PyRef<'_, PyHolidayCalendar>>() {
        return Ok(cal.cal);
    }
    if let Ok(code) = obj.extract::<String>() {
        return calendar_by_id_strict(&code).map_err(core_to_py);
    }
    Err(crate::errors::type_error(
        "expected HolidayCalendar or str calendar code",
    ))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "CalendarMetadata")]
#[pyclass(
    name = "CalendarMetadata",
    module = "finstack_quant.core.dates",
    frozen,
    eq
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PyCalendarMetadata {
    /// Inner Rust metadata.
    pub(crate) inner: CalendarMetadata,
}

impl PyCalendarMetadata {
    /// Build from a Rust [`CalendarMetadata`].
    pub(crate) const fn from_inner(inner: CalendarMetadata) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCalendarMetadata {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "CalendarMetadata.__reduce__")]
    fn __reduce__<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<(Bound<'py, PyAny>, (PyHolidayCalendar, &'static str))> {
        let getattr = py.import("builtins")?.getattr("getattr")?;
        let calendar = PyHolidayCalendar::new(self.inner.id)?;
        Ok((getattr, (calendar, "metadata")))
    }

    fn __repr__(&self) -> String {
        format!(
            "CalendarMetadata(id='{}', name='{}')",
            self.inner.id, self.inner.name
        )
    }
}

/// Python view of one coverage period: ISO `from`, ISO `through` and basis label.
type PyPeriod = (Option<String>, Option<String>, Option<&'static str>);

fn iso_periods(periods: &[CalendarPeriod]) -> Vec<PyPeriod> {
    periods
        .iter()
        .map(|period| {
            (
                period.from.map(|date| date.to_string()),
                period.through.map(|date| date.to_string()),
                period.basis.map(CoverageBasis::as_str),
            )
        })
        .collect()
}

fn source_dicts(sources: &[CalendarSource]) -> Vec<BTreeMap<&'static str, &'static str>> {
    sources
        .iter()
        .map(|source| {
            BTreeMap::from([
                ("name", source.name),
                ("url", source.url),
                ("edition", source.edition),
                ("retrieved", source.retrieved),
                ("sha256", source.sha256),
            ])
        })
        .collect()
}

py_getters!(PyCalendarMetadata("CalendarMetadata", module = "finstack_quant.core.dates._calendar") |s| {
    id -> &'static str = s.inner.id;
    name -> &'static str = s.inner.name;
    purpose -> &'static str = s.inner.purpose.as_str();
    ignore_weekends -> bool = s.inner.ignore_weekends;
    supported_periods -> Vec<PyPeriod> = iso_periods(s.inner.supported_periods);
    sources -> Vec<BTreeMap<&'static str, &'static str>> = source_dicts(s.inner.sources);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "HolidayCalendar")]
#[pyclass(name = "HolidayCalendar", module = "finstack_quant.core.dates", frozen)]
#[derive(Clone)]
pub struct PyHolidayCalendar {
    /// Resolved registry calendar (built-in or interned union).
    cal: &'static dyn HolidayCalendar,
    /// Canonical id: the registry id for built-ins, the normalized
    /// ``a+b`` form for unions.
    code: String,
}

impl std::fmt::Debug for PyHolidayCalendar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PyHolidayCalendar")
            .field("code", &self.code)
            .finish()
    }
}

impl PyHolidayCalendar {
    /// Canonical registry (or normalized `a+b`) id.
    pub(crate) fn canonical_code(&self) -> &str {
        &self.code
    }
}

#[pymethods]
impl PyHolidayCalendar {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "HolidayCalendar.__init__")]
    #[new]
    #[pyo3(text_signature = "(code)")]
    fn new(code: &str) -> PyResult<Self> {
        let cal = calendar_by_id_strict(code).map_err(core_to_py)?;
        let code = cal.calendar_id().ok_or_else(|| {
            core_to_py(finstack_quant_core::Error::Internal(
                "registered calendar missing identifier".into(),
            ))
        })?;
        Ok(Self { cal, code })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "HolidayCalendar.is_holiday")]
    #[pyo3(text_signature = "($self, date)")]
    fn is_holiday(&self, date: &Bound<'_, PyAny>) -> PyResult<bool> {
        self.cal.is_holiday(py_to_date(date)?).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "HolidayCalendar.is_business_day")]
    #[pyo3(text_signature = "($self, date)")]
    fn is_business_day(&self, date: &Bound<'_, PyAny>) -> PyResult<bool> {
        self.cal
            .is_business_day(py_to_date(date)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "HolidayCalendar.count_business_days")]
    #[pyo3(text_signature = "($self, start, end)")]
    fn count_business_days(
        &self,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
    ) -> PyResult<i32> {
        self.cal
            .count_business_days(py_to_date(start)?, py_to_date(end)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "HolidayCalendar.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (String,))> {
        Ok((py.get_type::<Self>().into_any(), (self.code.clone(),)))
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyRef<'_, Self>>()
            .map(|o| o.code == self.code)
            .unwrap_or(false)
    }

    fn __hash__(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.code.hash(&mut hasher);
        hasher.finish()
    }

    fn __repr__(&self) -> String {
        format!("HolidayCalendar('{}')", self.code)
    }

    fn __str__(&self) -> String {
        self.code.clone()
    }
}

py_getters!(PyHolidayCalendar("HolidayCalendar", module = "finstack_quant.core.dates._calendar") |s| {
    metadata -> Option<PyCalendarMetadata> = s.cal.metadata().map(PyCalendarMetadata::from_inner);
    supported_periods -> Vec<PyPeriod> = iso_periods(s.cal.supported_periods());
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "adjust")]
#[pyfunction]
#[pyo3(name = "adjust", text_signature = "(date, convention, calendar)")]
fn py_adjust<'py>(
    py: Python<'py>,
    date: &Bound<'py, PyAny>,
    convention: &Bound<'py, PyAny>,
    calendar: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let d = py_to_date(date)?;
    let business_day_convention = extract_business_day_convention(convention)?;
    let cal_ref = extract_calendar(calendar)?;
    let adjusted = adjust(d, business_day_convention, cal_ref).map_err(core_to_py)?;
    date_to_py(py, adjusted)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._calendar", "available_calendars")]
#[pyfunction]
#[pyo3(name = "available_calendars")]
fn py_available_calendars() -> Vec<String> {
    available_calendars()
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Register calendar types on the `finstack_quant.core.dates` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBusinessDayConvention>()?;
    m.add_class::<PyCalendarMetadata>()?;
    m.add_class::<PyHolidayCalendar>()?;
    m.add_function(wrap_pyfunction!(py_adjust, m)?)?;
    m.add_function(wrap_pyfunction!(py_available_calendars, m)?)?;
    Ok(())
}

/// Names exported from this submodule.
pub const EXPORTS: &[&str] = &[
    "BusinessDayConvention",
    "CalendarMetadata",
    "HolidayCalendar",
    "adjust",
    "available_calendars",
];
