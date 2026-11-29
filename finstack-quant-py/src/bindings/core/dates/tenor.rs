//! Python bindings for [`finstack_quant_core::dates::Tenor`] and [`finstack_quant_core::dates::TenorUnit`].

use crate::bindings::core::dates::calendar::{extract_business_day_convention, extract_calendar};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{label_enum, typed_or_label};
use crate::errors::core_to_py;
use finstack_quant_core::dates::{HolidayCalendar, Tenor, TenorUnit};
use pyo3::prelude::*;
use pyo3::types::{PyModule, PyType};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "TenorUnit")]
#[pyclass(
    name = "TenorUnit",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyTenorUnit {
    /// Inner unit variant.
    pub(crate) inner: TenorUnit,
}

impl PyTenorUnit {
    /// Build from an existing Rust [`TenorUnit`].
    pub(crate) const fn from_inner(inner: TenorUnit) -> Self {
        Self { inner }
    }
}

label_enum!(
    PyTenorUnit, TenorUnit, "TenorUnit", module = "finstack_quant.core.dates._tenor", from_name,
    label = |unit| unit.designator().to_string(),
    {
    DAYS => Days,
    WEEKS => Weeks,
    MONTHS => Months,
    YEARS => Years,
    }
);

typed_or_label!(
    fn extract_tenor_unit -> TenorUnit,
    PyTenorUnit,
    "TenorUnit or a one-letter unit string (D, W, M, Y)",
    |label| label.parse().map_err(core_to_py)
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor")]
#[pyclass(
    name = "Tenor",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyTenor {
    /// Inner Rust tenor.
    pub(crate) inner: Tenor,
}

impl PyTenor {
    /// Build from an existing Rust [`Tenor`].
    pub(crate) const fn from_inner(inner: Tenor) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTenor {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.__init__")]
    #[new]
    #[pyo3(text_signature = "(count, unit)")]
    fn new(count: u32, unit: &Bound<'_, PyAny>) -> PyResult<Self> {
        Tenor::new(count, extract_tenor_unit(unit)?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.parse")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, s)")]
    fn parse(_cls: &Bound<'_, PyType>, s: &str) -> PyResult<Self> {
        Tenor::parse(s).map(Self::from_inner).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.daily")]
    #[classmethod]
    fn daily(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::daily())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.weekly")]
    #[classmethod]
    fn weekly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::weekly())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.biweekly")]
    #[classmethod]
    fn biweekly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::biweekly())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.monthly")]
    #[classmethod]
    fn monthly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::monthly())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.bimonthly")]
    #[classmethod]
    fn bimonthly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::bimonthly())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.quarterly")]
    #[classmethod]
    fn quarterly(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::quarterly())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.semi_annual")]
    #[classmethod]
    fn semi_annual(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::semi_annual())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.annual")]
    #[classmethod]
    fn annual(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(Tenor::annual())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.from_payments_per_year")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, payments)")]
    fn from_payments_per_year(_cls: &Bound<'_, PyType>, payments: u32) -> PyResult<Self> {
        Tenor::from_payments_per_year(payments)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.to_years_approx")]
    fn to_years_approx(&self) -> f64 {
        self.inner.to_years_approx()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.payments_per_year")]
    fn payments_per_year(&self) -> PyResult<f64> {
        self.inner.payments_per_year().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.to_days_approx")]
    fn to_days_approx(&self) -> i64 {
        self.inner.to_days_approx()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.add_to_date")]
    #[pyo3(signature = (date, calendar=None, *, business_day_convention))]
    fn add_to_date<'py>(
        &self,
        py: Python<'py>,
        date: &Bound<'py, PyAny>,
        calendar: Option<&Bound<'py, PyAny>>,
        business_day_convention: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let d = py_to_date(date)?;
        let cal: Option<&'static dyn HolidayCalendar> =
            calendar.map(extract_calendar).transpose()?;
        let conv = extract_business_day_convention(business_day_convention)?;
        let end = self.inner.add_to_date(d, cal, conv).map_err(core_to_py)?;
        date_to_py(py, end)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.to_years_with_context")]
    #[pyo3(signature = (as_of, *, day_count, calendar=None, business_day_convention, ctx=None))]
    fn to_years_with_context(
        &self,
        as_of: &Bound<'_, PyAny>,
        day_count: &Bound<'_, PyAny>,
        calendar: Option<&Bound<'_, PyAny>>,
        business_day_convention: &Bound<'_, PyAny>,
        ctx: Option<&crate::bindings::core::dates::daycount::PyDayCountContext>,
    ) -> PyResult<f64> {
        let d = py_to_date(as_of)?;
        let cal: Option<&'static dyn HolidayCalendar> =
            calendar.map(extract_calendar).transpose()?;
        let conv = extract_business_day_convention(business_day_convention)?;
        let day_count = crate::bindings::core::dates::daycount::extract_day_count(day_count)?;
        let context = crate::bindings::core::dates::daycount::resolve_context(ctx)?;
        self.inner
            .to_years_with_context(d, cal, conv, day_count, context)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (String,))> {
        let parse = py.get_type::<Self>().getattr("parse")?;
        Ok((parse, (self.inner.to_string(),)))
    }

    fn __repr__(&self) -> String {
        format!("Tenor.parse('{}')", self.inner)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

crate::bindings::macros::py_getters!(PyTenor |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.count")]
    count -> u32 = s.inner.count();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.unit")]
    unit -> PyTenorUnit = PyTenorUnit::from_inner(s.inner.unit());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.months")]
    months -> Option<u32> = s.inner.months();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._tenor", "Tenor.days")]
    days -> Option<u32> = s.inner.days();
});

typed_or_label!(
    pub(crate) fn extract_tenor -> Tenor,
    PyTenor,
    "Tenor or str",
    |label| Tenor::parse(label).map_err(core_to_py)
);

/// Register tenor types on the `finstack_quant.core.dates` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyTenorUnit>()?;
    m.add_class::<PyTenor>()?;
    Ok(())
}

/// Names exported from this submodule.
pub const EXPORTS: &[&str] = &["TenorUnit", "Tenor"];
