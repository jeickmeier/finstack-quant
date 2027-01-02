//! Discount curve bindings.

use crate::bindings::dataframe_utils::real;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;

use std::sync::Arc;

use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::math::interp::InterpStyle;
use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, extract_knots, extract_time_point,
};
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::math::compounding::extract_compounding;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::extract_real_f64;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve")]
#[pyclass(
    name = "DiscountCurve",
    module = "finstack_quant.core.market_data",
    frozen
)]
#[derive(Clone)]
pub struct PyDiscountCurve {
    /// Shared Rust curve.
    pub(crate) inner: Arc<DiscountCurve>,
}

impl PyDiscountCurve {
    /// Build from an existing `Arc<DiscountCurve>`.
    pub(crate) fn from_inner(inner: Arc<DiscountCurve>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyDiscountCurve {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.__init__")]
    #[new]
    #[pyo3(
        signature = (id, base_date, knots, **options),
        text_signature = "(id, base_date, knots, *, interp, extrapolation, day_count, calendar_id=None)"
    )]
    fn new(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("DiscountCurve", options)?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        options.finish()?;
        DiscountCurve::builder(id)
            .base_date(py_to_date(base_date)?)
            .knots(extract_knots(knots)?)
            .day_count(source.day_count)
            .calendar_id_opt(source.calendar_id)
            .interp(source.interp)
            .extrapolation(source.extrapolation)
            .build()
            .map(|curve| Self::from_inner(Arc::new(curve)))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.flat")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_date, continuous_rate, day_count)")]
    fn flat(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        continuous_rate: &Bound<'_, PyAny>,
        day_count: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        DiscountCurve::flat(
            id,
            py_to_date(base_date)?,
            extract_real_f64(continuous_rate, "continuous_rate")?,
            extract_day_count(day_count)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.from_zero_rates")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, base_date, points, compounding, day_count, interp, extrapolation)"
    )]
    fn from_zero_rates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        compounding: &Bound<'_, PyAny>,
        day_count: &Bound<'_, PyAny>,
        interp: &str,
        extrapolation: &str,
    ) -> PyResult<Self> {
        let points = extract_knots(points)?;
        DiscountCurve::from_zero_rates(
            id,
            py_to_date(base_date)?,
            &points,
            extract_compounding(compounding)?,
            extract_day_count(day_count)?,
            interp.parse::<InterpStyle>().map_err(core_to_py)?,
            extrapolation
                .parse::<ExtrapolationPolicy>()
                .map_err(core_to_py)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.from_dates")]
    #[staticmethod]
    #[pyo3(signature = (id, base_date, points, *, day_count, interp, extrapolation, calendar_id=None))]
    fn from_dates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        day_count: &Bound<'_, PyAny>,
        interp: &str,
        extrapolation: &str,
        calendar_id: Option<&str>,
    ) -> PyResult<Self> {
        let points = dated_values_from_py(&points)?;
        DiscountCurve::from_dates(
            id,
            py_to_date(base_date)?,
            &points,
            extract_day_count(day_count)?,
            interp.parse::<InterpStyle>().map_err(core_to_py)?,
            extrapolation
                .parse::<ExtrapolationPolicy>()
                .map_err(core_to_py)?,
            calendar_id,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.df")]
    #[pyo3(text_signature = "($self, t)")]
    fn df(&self, t: &Bound<'_, PyAny>) -> PyResult<f64> {
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.df(t).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.df_on_date(d).map_err(core_to_py),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.zero_rate")]
    #[pyo3(text_signature = "($self, t, compounding)")]
    fn zero_rate(&self, t: &Bound<'_, PyAny>, compounding: &Bound<'_, PyAny>) -> PyResult<f64> {
        let comp = extract_compounding(compounding)?;
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.zero_rate(t, comp).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.zero_rate_on_date(d, comp).map_err(core_to_py),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.df_between_dates")]
    #[pyo3(text_signature = "($self, from_date, to_date)")]
    fn df_between_dates(
        &self,
        from_date: &Bound<'_, PyAny>,
        to_date: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        self.inner
            .df_between_dates(py_to_date(from_date)?, py_to_date(to_date)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.forward")]
    #[pyo3(text_signature = "($self, t1, t2)")]
    fn forward(
        &self,
        #[pyo3(from_py_with = real)] t1: f64,
        #[pyo3(from_py_with = real)] t2: f64,
    ) -> PyResult<f64> {
        self.inner.forward(t1, t2).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.rate_table")]
    #[pyo3(text_signature = "($self, times, compounding)")]
    fn rate_table(
        &self,
        times: Vec<Bound<'_, PyAny>>,
        compounding: &Bound<'_, PyAny>,
    ) -> PyResult<PyArrowTable> {
        let times = times
            .iter()
            .map(|t| extract_real_f64(t, "times"))
            .collect::<PyResult<Vec<_>>>()?;
        let table = self
            .inner
            .rate_table(&times, extract_compounding(compounding)?)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.rate_change_table")]
    #[pyo3(text_signature = "($self, moved, times, compounding)")]
    fn rate_change_table(
        &self,
        moved: PyRef<'_, PyDiscountCurve>,
        times: Vec<Bound<'_, PyAny>>,
        compounding: &Bound<'_, PyAny>,
    ) -> PyResult<PyArrowTable> {
        let times = times
            .iter()
            .map(|t| extract_real_f64(t, "times"))
            .collect::<PyResult<Vec<_>>>()?;
        let table = self
            .inner
            .rate_change_table(&moved.inner, &times, extract_compounding(compounding)?)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

serde_repr!(PyDiscountCurve, "DiscountCurve", arc);

py_getters!(PyDiscountCurve("DiscountCurve", module = "finstack_quant.core.market_data._curves.discount") |s| {
    id -> &str = s.inner.id().as_str();
    knots -> Vec<f64> = s.inner.knots().to_vec();
    bucket_times -> PyResult<Vec<f64>> = s.inner.bucket_times().map_err(core_to_py);
    dfs -> Vec<f64> = s.inner.dfs().to_vec();
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count());
    calendar_id -> Option<&str> = s.inner.calendar_id();
    interp_style -> String = s.inner.interp_style().to_string();
    extrapolation -> String = s.inner.extrapolation().to_string();
});

py_py_getters!(PyDiscountCurve("DiscountCurve", module = "finstack_quant.core.market_data._curves.discount") |s, py, 'py| {
    base_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.base_date());
    rate_calibration -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .rate_calibration());
});

impl PyDiscountCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyDiscountCurve,
    "DiscountCurve",
    module = "finstack_quant.core.market_data._curves.discount"
);
plot_accessor!(
    PyDiscountCurve,
    "DiscountCurve",
    module = "finstack_quant.core.market_data._curves.discount"
);
wire_methods!(
    PyDiscountCurve,
    DiscountCurve,
    "DiscountCurve",
    module = "finstack_quant.core.market_data._curves.discount",
    arc
);
