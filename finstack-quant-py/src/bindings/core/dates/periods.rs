//! Python bindings for period types from [`finstack_quant_core::dates`].

use crate::bindings::dataframe_utils::integer;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::{
    label_enum, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::dates::{
    FiscalConfig, Period, PeriodCalendar, PeriodId, PeriodKind, PeriodPlan, build_fiscal_periods,
    build_periods,
};
use pyo3::prelude::*;
use pyo3::types::{PyIterator, PyList, PyModule, PyType};

#[doc = pydoc!("finstack_quant.core.dates._periods", "PeriodKind")]
#[pyclass(
    name = "PeriodKind",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyPeriodKind {
    /// Inner period kind variant.
    pub(crate) inner: PeriodKind,
}

impl PyPeriodKind {
    /// Build from an existing Rust [`PeriodKind`].
    pub(crate) const fn from_inner(inner: PeriodKind) -> Self {
        Self { inner }
    }
}

label_enum!(
    PyPeriodKind,
    PeriodKind,
    "PeriodKind",
    module = "finstack_quant.core.dates._periods",
    from_name,
    {
        DAILY => Daily,
        WEEKLY => Weekly,
        MONTHLY => Monthly,
        QUARTERLY => Quarterly,
        SEMI_ANNUAL => SemiAnnual,
        ANNUAL => Annual,
    }
);

py_getters!(PyPeriodKind("PeriodKind", module = "finstack_quant.core.dates._periods") |s| {
    annualization_factor -> u16 = s.inner.annualization_factor();
    slots_per_year -> Option<u16> = s.inner.slots_per_year();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId")]
#[pyclass(
    name = "PeriodId",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    ord,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PyPeriodId {
    /// Inner Rust period identifier.
    pub(crate) inner: PeriodId,
}

impl PyPeriodId {
    /// Build from an existing Rust [`PeriodId`].
    pub(crate) const fn from_inner(inner: PeriodId) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPeriodId {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.parse")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, code)")]
    fn parse(_cls: &Bound<'_, PyType>, code: &str) -> PyResult<Self> {
        code.parse::<PeriodId>()
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.month")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, year, month)")]
    fn month(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] year: i32,
        #[pyo3(from_py_with = integer)] month: u8,
    ) -> PyResult<Self> {
        PeriodId::month(year, month)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.quarter")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, year, quarter)")]
    fn quarter(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] year: i32,
        #[pyo3(from_py_with = integer)] quarter: u8,
    ) -> PyResult<Self> {
        PeriodId::quarter(year, quarter)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.annual")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, year)")]
    fn annual(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] year: i32,
    ) -> PyResult<Self> {
        PeriodId::annual(year)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.half")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, year, half)")]
    fn half(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] year: i32,
        #[pyo3(from_py_with = integer)] half: u8,
    ) -> PyResult<Self> {
        PeriodId::half(year, half)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.week")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, year, week)")]
    fn week(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] year: i32,
        #[pyo3(from_py_with = integer)] week: u8,
    ) -> PyResult<Self> {
        PeriodId::week(year, week)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.day")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, year, ordinal)")]
    fn day(
        _cls: &Bound<'_, PyType>,
        #[pyo3(from_py_with = integer)] year: i32,
        #[pyo3(from_py_with = integer)] ordinal: u16,
    ) -> PyResult<Self> {
        PeriodId::day(year, ordinal)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.shift")]
    #[pyo3(text_signature = "($self, periods, calendar)")]
    fn shift(
        &self,
        py: Python<'_>,
        #[pyo3(from_py_with = integer)] periods: i32,
        calendar: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let calendar = if let Ok(config) = calendar.cast::<PyFiscalConfig>() {
            PeriodCalendar::Fiscal(config.get().inner)
        } else {
            crate::bindings::json_bridge::py_to_serde(py, calendar, "calendar")?
        };
        self.inner
            .shift(periods, calendar)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodId.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (String,))> {
        let parse = py.get_type::<Self>().getattr("parse")?;
        Ok((parse, (self.inner.to_string(),)))
    }

    fn __repr__(&self) -> String {
        format!("PeriodId('{}')", self.inner)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

py_getters!(PyPeriodId("PeriodId", module = "finstack_quant.core.dates._periods") |s| {
    year -> i32 = s.inner.year();
    index -> u16 = s.inner.index();
    kind -> PyPeriodKind = PyPeriodKind::from_inner(s.inner.kind());
    is_fiscal -> bool = s.inner.is_fiscal();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "Period")]
#[pyclass(
    name = "Period",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyPeriod {
    /// Inner Rust period.
    pub(crate) inner: Period,
}

impl PyPeriod {
    /// Build from an existing Rust [`Period`].
    pub(crate) fn from_inner(inner: Period) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPeriod {
    fn __str__(&self) -> String {
        self.inner.id.to_string()
    }
}

serde_repr!(PyPeriod, "Period");

py_getters!(PyPeriod("Period", module = "finstack_quant.core.dates._periods") |s| {
    id -> PyPeriodId = PyPeriodId::from_inner(s.inner.id);
    is_actual -> bool = s.inner.is_actual;
});

py_py_getters!(PyPeriod("Period", module = "finstack_quant.core.dates._periods") |s, py, 'py| {
    start -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start);
    end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end);
});

wire_methods!(
    PyPeriod,
    Period,
    "Period",
    module = "finstack_quant.core.dates._periods"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "PeriodPlan")]
#[pyclass(
    name = "PeriodPlan",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyPeriodPlan {
    /// Inner Rust [`PeriodPlan`].
    pub(crate) inner: PeriodPlan,
}

impl PyPeriodPlan {
    /// Build from an existing Rust [`PeriodPlan`].
    pub(crate) const fn from_inner(inner: PeriodPlan) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPeriodPlan {
    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        PyList::new(py, self.periods())?.into_any().try_iter()
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        match (self.inner.first(), self.inner.last()) {
            (Some(first), Some(last)) => format!(
                "PeriodPlan('{}'..'{}', len={})",
                first.id,
                last.id,
                self.inner.len()
            ),
            _ => "PeriodPlan(len=0)".to_string(),
        }
    }
}

py_getters!(PyPeriodPlan("PeriodPlan", module = "finstack_quant.core.dates._periods") |s| {
    periods -> Vec<PyPeriod> = s.inner.iter().map(|p| PyPeriod::from_inner(p.clone())).collect();
});

serde_getters!(
    PyPeriodPlan("PeriodPlan", module = "finstack_quant.core.dates._periods") | s | {
        calendar = &s.inner.get_calendar();
    }
);

impl PyPeriodPlan {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        crate::bindings::core::table::PyArrowTable::from_envelope(
            &self.inner.to_table().map_err(core_to_py)?,
        )
    }
}

tabular_methods!(
    PyPeriodPlan,
    "PeriodPlan",
    module = "finstack_quant.core.dates._periods"
);
wire_methods!(
    PyPeriodPlan,
    PeriodPlan,
    "PeriodPlan",
    module = "finstack_quant.core.dates._periods"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "FiscalConfig")]
#[pyclass(
    name = "FiscalConfig",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyFiscalConfig {
    /// Inner Rust fiscal configuration.
    pub(crate) inner: FiscalConfig,
}

impl PyFiscalConfig {
    /// Build from an existing Rust [`FiscalConfig`].
    pub(crate) const fn from_inner(inner: FiscalConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFiscalConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "FiscalConfig.__init__")]
    #[new]
    #[pyo3(text_signature = "(start_month, start_day)")]
    fn new(
        #[pyo3(from_py_with = integer)] start_month: u8,
        #[pyo3(from_py_with = integer)] start_day: u8,
    ) -> PyResult<Self> {
        FiscalConfig::new(start_month, start_day)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "FiscalConfig.calendar_year")]
    #[classmethod]
    fn calendar_year(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(FiscalConfig::calendar_year())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "FiscalConfig.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (u8, u8))> {
        Ok((
            py.get_type::<Self>().into_any(),
            (self.inner.start_month(), self.inner.start_day()),
        ))
    }

    fn __repr__(&self) -> String {
        format!(
            "FiscalConfig(start_month={}, start_day={})",
            self.inner.start_month(),
            self.inner.start_day(),
        )
    }
}

py_getters!(PyFiscalConfig("FiscalConfig", module = "finstack_quant.core.dates._periods") |s| {
    start_month -> u8 = s.inner.start_month();
    start_day -> u8 = s.inner.start_day();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "build_periods")]
#[pyfunction]
#[pyo3(
    name = "build_periods",
    signature = (spec, actuals_cutoff=None),
    text_signature = "(spec, actuals_cutoff=None)"
)]
fn py_build_periods(spec: &str, actuals_cutoff: Option<&str>) -> PyResult<PyPeriodPlan> {
    let plan = build_periods(spec, actuals_cutoff).map_err(core_to_py)?;
    Ok(PyPeriodPlan::from_inner(plan))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._periods", "build_fiscal_periods")]
#[pyfunction]
#[pyo3(
    name = "build_fiscal_periods",
    signature = (spec, fiscal_config, actuals_cutoff=None),
    text_signature = "(spec, fiscal_config, actuals_cutoff=None)"
)]
fn py_build_fiscal_periods(
    spec: &str,
    fiscal_config: &PyFiscalConfig,
    actuals_cutoff: Option<&str>,
) -> PyResult<PyPeriodPlan> {
    let plan =
        build_fiscal_periods(spec, fiscal_config.inner, actuals_cutoff).map_err(core_to_py)?;
    Ok(PyPeriodPlan::from_inner(plan))
}

/// Register period types on the `finstack_quant.core.dates` module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPeriodKind>()?;
    m.add_class::<PyPeriodId>()?;
    m.add_class::<PyPeriod>()?;
    m.add_class::<PyPeriodPlan>()?;
    m.add_class::<PyFiscalConfig>()?;
    m.add_function(wrap_pyfunction!(py_build_periods, m)?)?;
    m.add_function(wrap_pyfunction!(py_build_fiscal_periods, m)?)?;
    Ok(())
}

/// Names exported from this submodule.
pub const EXPORTS: &[&str] = &[
    "PeriodKind",
    "PeriodId",
    "Period",
    "PeriodPlan",
    "FiscalConfig",
    "build_periods",
    "build_fiscal_periods",
];
