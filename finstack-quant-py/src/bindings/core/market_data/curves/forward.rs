//! Forward curve bindings.

use finstack_quant_core::market_data::term_structures::ForwardCurve;

use std::sync::Arc;

use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::math::interp::InterpStyle;
use pyo3::prelude::*;

use super::discount::PyDiscountCurve;
use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, columns_to_arrow_table, extract_knots,
    extract_time_point,
};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve")]
#[pyclass(
    name = "ForwardCurve",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyForwardCurve {
    /// Shared Rust curve.
    pub(crate) inner: Arc<ForwardCurve>,
}

impl PyForwardCurve {
    /// Build from an existing `Arc<ForwardCurve>`.
    pub(crate) fn from_inner(inner: Arc<ForwardCurve>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyForwardCurve {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.__init__")]
    #[new]
    #[pyo3(
        signature = (id, base_date, knots, **options),
        text_signature = "(id, base_date, knots, *, interp, extrapolation, day_count, calendar_id=None, index_tenor=None)"
    )]
    fn new(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("ForwardCurve", options)?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        let index_tenor = options.optional("index_tenor", extract_tenor)?;
        options.finish()?;
        ForwardCurve::builder(id)
            .base_date(py_to_date(base_date)?)
            .knots(extract_knots(knots)?)
            .index_tenor_opt(index_tenor)
            .day_count(source.day_count)
            .calendar_id_opt(source.calendar_id)
            .interp(source.interp)
            .extrapolation(source.extrapolation)
            .build()
            .map(|curve| Self::from_inner(Arc::new(curve)))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.flat")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_date, continuous_rate, day_count)")]
    fn flat(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        continuous_rate: f64,
        day_count: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        ForwardCurve::flat(
            id,
            py_to_date(base_date)?,
            continuous_rate,
            extract_day_count(day_count)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.from_discount_curve")]
    #[staticmethod]
    #[pyo3(signature = (id, discount, index_tenor=None))]
    fn from_discount_curve(
        id: &str,
        discount: &Bound<'_, PyDiscountCurve>,
        index_tenor: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let index_tenor = index_tenor.map(extract_tenor).transpose()?;
        Ok(Self::from_inner(Arc::new(
            ForwardCurve::from_discount_curve(id, &discount.get().inner, index_tenor),
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.from_zero_rates")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, base_date, points, compounding, day_count, interp, extrapolation)"
    )]
    fn from_zero_rates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(f64, f64)>,
        compounding: &str,
        day_count: &Bound<'_, PyAny>,
        interp: &str,
        extrapolation: &str,
    ) -> PyResult<Self> {
        ForwardCurve::from_zero_rates(
            id,
            py_to_date(base_date)?,
            &points,
            compounding.parse::<Compounding>().map_err(core_to_py)?,
            extract_day_count(day_count)?,
            interp.parse::<InterpStyle>().map_err(core_to_py)?,
            extrapolation
                .parse::<ExtrapolationPolicy>()
                .map_err(core_to_py)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.from_dates")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_date, points, day_count, interp, extrapolation)")]
    fn from_dates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        day_count: &Bound<'_, PyAny>,
        interp: &str,
        extrapolation: &str,
    ) -> PyResult<Self> {
        let points = dated_values_from_py(&points)?;
        ForwardCurve::from_dates(
            id,
            py_to_date(base_date)?,
            &points,
            extract_day_count(day_count)?,
            interp.parse::<InterpStyle>().map_err(core_to_py)?,
            extrapolation
                .parse::<ExtrapolationPolicy>()
                .map_err(core_to_py)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.df")]
    #[pyo3(text_signature = "($self, t)")]
    fn df(&self, t: &Bound<'_, PyAny>) -> PyResult<f64> {
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.df(t).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.df_on_date(d).map_err(core_to_py),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.df_between_dates")]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.rate_between")]
    #[pyo3(text_signature = "($self, t1, t2, accrual_year_fraction)")]
    fn rate_between(&self, t1: f64, t2: f64, accrual_year_fraction: f64) -> PyResult<f64> {
        self.inner
            .rate_between(t1, t2, accrual_year_fraction)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.rate_between_dates")]
    #[pyo3(text_signature = "($self, start, end, accrual_year_fraction)")]
    fn rate_between_dates(
        &self,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        accrual_year_fraction: f64,
    ) -> PyResult<f64> {
        self.inner
            .rate_between_dates(py_to_date(start)?, py_to_date(end)?, accrual_year_fraction)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.instantaneous_forward")]
    #[pyo3(text_signature = "($self, t)")]
    fn instantaneous_forward(&self, t: f64) -> PyResult<f64> {
        self.inner.instantaneous_forward(t).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.base_date")]
    #[getter]
    fn base_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.base_date())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.rate_calibration")]
    #[getter]
    fn rate_calibration<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .rate_calibration()
            .map(|recipe| crate::bindings::json_bridge::serde_to_py(py, recipe))
            .transpose()
    }

    fn __repr__(&self) -> String {
        let index_tenor = self
            .inner
            .index_tenor()
            .map_or_else(|| "None".to_string(), |tenor| format!("'{tenor}'"));
        format!(
            "ForwardCurve(id='{}', base_date='{}', knots={}, day_count='{}', index_tenor={})",
            self.inner.id().as_str(),
            self.inner.base_date(),
            self.inner.knots().len(),
            self.inner.day_count(),
            index_tenor
        )
    }
}

crate::bindings::macros::py_getters!(PyForwardCurve |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.index_tenor")]
    index_tenor -> Option<PyTenor> = s.inner.index_tenor().map(PyTenor::from_inner);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.knots")]
    knots -> Vec<f64> = s.inner.knots().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.factors")]
    factors -> Vec<f64> = s.inner.factors().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.day_count")]
    day_count -> String = s.inner.day_count().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.calendar_id")]
    calendar_id -> Option<String> = s.inner.calendar_id().map(str::to_owned);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.interp_style")]
    interp_style -> String = s.inner.interp_style().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.forward", "ForwardCurve.extrapolation")]
    extrapolation -> String = s.inner.extrapolation().to_string();
});

impl PyForwardCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        columns_to_arrow_table([
            ("t", self.inner.knots().to_vec()),
            ("factor", self.inner.factors().to_vec()),
        ])
    }
}

tabular_methods!(
    PyForwardCurve,
    "ForwardCurve",
    module = "finstack_quant.core.market_data._curves.forward"
);
wire_methods!(
    PyForwardCurve,
    ForwardCurve,
    "ForwardCurve",
    module = "finstack_quant.core.market_data._curves.forward",
    arc
);
