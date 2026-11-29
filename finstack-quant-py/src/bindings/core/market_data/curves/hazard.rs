//! Hazard curve bindings.

use finstack_quant_core::market_data::term_structures::HazardCurve;

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, TimePoint, columns_to_arrow_table, extract_knots, extract_time_point,
    parse_option,
};
use crate::bindings::core::currency::{PyCurrency, extract_currency};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::extract_real_f64;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, dates_from_py, py_to_date};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve")]
#[pyclass(
    name = "HazardCurve",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyHazardCurve {
    /// Shared Rust curve.
    pub(crate) inner: Arc<HazardCurve>,
}

impl PyHazardCurve {
    /// Build from an existing `Arc<HazardCurve>`.
    pub(crate) fn from_inner(inner: Arc<HazardCurve>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyHazardCurve {
    #[doc = pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.from_dates")]
    #[staticmethod]
    #[pyo3(signature = (id, base_date, points, *, day_count, recovery_rate, calendar_id=None))]
    fn from_dates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        day_count: &Bound<'_, PyAny>,
        recovery_rate: f64,
        calendar_id: Option<&str>,
    ) -> PyResult<Self> {
        let points = dated_values_from_py(&points)?;
        HazardCurve::from_dates(
            id,
            py_to_date(base_date)?,
            &points,
            extract_day_count(day_count)?,
            recovery_rate,
            calendar_id,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.__init__")]
    #[new]
    #[pyo3(
        signature = (id, base_date, knots, **options),
        text_signature = "(id, base_date, knots, *, recovery_rate, day_count, calendar_id=None, issuer=None, seniority=None, currency=None)"
    )]
    fn new(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("HazardCurve", options)?;
        let mut builder = HazardCurve::builder(id)
            .base_date(py_to_date(base_date)?)
            .day_count(options.required("day_count", extract_day_count)?)
            .calendar_id_opt(options.optional("calendar_id", |obj| obj.extract())?)
            .knots(extract_knots(knots)?)
            .recovery_rate(options.required("recovery_rate", |obj| {
                extract_real_f64(obj, "recovery_rate")
            })?);
        if let Some(issuer) = options.optional("issuer", |obj| obj.extract::<String>())? {
            builder = builder.issuer(issuer);
        }
        if let Some(seniority) = options.optional("seniority", parse_option)? {
            builder = builder.seniority(seniority);
        }
        if let Some(currency) = options.optional("currency", extract_currency)? {
            builder = builder.currency(currency);
        }
        options.finish()?;
        builder
            .build()
            .map(|curve| Self::from_inner(Arc::new(curve)))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.flat")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_date, hazard_rate, recovery_rate, day_count)")]
    fn flat(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        hazard_rate: f64,
        recovery_rate: f64,
        day_count: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        HazardCurve::flat(
            id,
            py_to_date(base_date)?,
            hazard_rate,
            recovery_rate,
            extract_day_count(day_count)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.from_survival_probs")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_date, points, recovery_rate, day_count)")]
    fn from_survival_probs(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(f64, f64)>,
        recovery_rate: f64,
        day_count: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        HazardCurve::from_survival_probs(
            id,
            py_to_date(base_date)?,
            &points,
            recovery_rate,
            extract_day_count(day_count)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.sp")]
    #[pyo3(text_signature = "($self, t)")]
    fn sp(&self, t: &Bound<'_, PyAny>) -> PyResult<f64> {
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.sp(t).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.sp_on_date(d).map_err(core_to_py),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.hazard_rate")]
    #[pyo3(text_signature = "($self, t)")]
    fn hazard_rate(&self, t: &Bound<'_, PyAny>) -> PyResult<f64> {
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.hazard_rate(t).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.hazard_rate_on_date(d).map_err(core_to_py),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.survival_at_dates")]
    #[pyo3(text_signature = "($self, dates)")]
    fn survival_at_dates(&self, dates: Vec<Bound<'_, PyAny>>) -> PyResult<Vec<f64>> {
        let dates = dates_from_py(&dates)?;
        self.inner.survival_at_dates(&dates).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.default_prob")]
    #[pyo3(text_signature = "($self, t1, t2)")]
    fn default_prob(&self, t1: f64, t2: f64) -> PyResult<f64> {
        self.inner.default_prob(t1, t2).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!(
        "finstack_quant.core.market_data._curves.hazard",
        "HazardCurve.conditional_default_prob"
    )]
    #[pyo3(text_signature = "($self, start, end)")]
    fn conditional_default_prob(
        &self,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        self.inner
            .conditional_default_prob(py_to_date(start)?, py_to_date(end)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.with_recovery_rate")]
    #[pyo3(text_signature = "($self, recovery_rate)")]
    fn with_recovery_rate(&self, recovery_rate: f64) -> PyResult<Self> {
        self.inner
            .with_recovery_rate(recovery_rate)
            .map(|curve| Self::from_inner(Arc::new(curve)))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.base_date")]
    #[getter]
    fn base_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.base_date())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.hazard_calibration")]
    #[getter]
    fn hazard_calibration<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .hazard_calibration()
            .map(|recipe| crate::bindings::json_bridge::serde_to_py(py, recipe))
            .transpose()
    }

    fn __repr__(&self) -> String {
        format!(
            "HazardCurve(id='{}', base_date='{}', knots={}, recovery_rate={})",
            self.inner.id().as_str(),
            self.inner.base_date(),
            self.inner.knots().len(),
            self.inner.recovery_rate()
        )
    }
}

crate::bindings::macros::py_getters!(PyHazardCurve |wrapper| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.id")]
    id -> &str = wrapper.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.recovery_rate")]
    recovery_rate -> f64 = wrapper.inner.recovery_rate();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.knots")]
    knots -> Vec<f64> = wrapper.inner.knots().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.hazard_rates")]
    hazard_rates -> Vec<f64> = wrapper.inner.hazard_rates().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.day_count")]
    day_count -> String = wrapper.inner.day_count().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.calendar_id")]
    calendar_id -> Option<String> = wrapper.inner.calendar_id().map(str::to_owned);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.currency")]
    currency -> Option<PyCurrency> = wrapper.inner.currency().map(PyCurrency::from_inner);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.issuer")]
    issuer -> Option<String> = wrapper.inner.issuer().map(str::to_owned);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.hazard", "HazardCurve.seniority")]
    seniority -> Option<String> = wrapper.inner.seniority().map(|s| s.to_string());
});

impl PyHazardCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        columns_to_arrow_table([
            ("t", self.inner.knots().to_vec()),
            ("hazard_rate", self.inner.hazard_rates().to_vec()),
        ])
    }
}

tabular_methods!(
    PyHazardCurve,
    "HazardCurve",
    module = "finstack_quant.core.market_data._curves.hazard"
);
wire_methods!(
    PyHazardCurve,
    HazardCurve,
    "HazardCurve",
    module = "finstack_quant.core.market_data._curves.hazard",
    arc
);
