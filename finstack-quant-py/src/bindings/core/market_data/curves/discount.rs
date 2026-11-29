//! Discount curve bindings.

use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;

use std::sync::Arc;

use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::math::interp::InterpStyle;
use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, columns_to_arrow_table, extract_knots,
    extract_time_point,
};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve")]
#[pyclass(
    name = "DiscountCurve",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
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
        continuous_rate: f64,
        day_count: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        DiscountCurve::flat(
            id,
            py_to_date(base_date)?,
            continuous_rate,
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
        points: Vec<(f64, f64)>,
        compounding: &str,
        day_count: &Bound<'_, PyAny>,
        interp: &str,
        extrapolation: &str,
    ) -> PyResult<Self> {
        DiscountCurve::from_zero_rates(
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.from_dates")]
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
        DiscountCurve::from_dates(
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
    fn zero_rate(&self, t: &Bound<'_, PyAny>, compounding: &str) -> PyResult<f64> {
        let comp = compounding.parse::<Compounding>().map_err(core_to_py)?;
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
    fn forward(&self, t1: f64, t2: f64) -> PyResult<f64> {
        self.inner.forward(t1, t2).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.base_date")]
    #[getter]
    fn base_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.base_date())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.rate_calibration")]
    #[getter]
    fn rate_calibration<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .rate_calibration()
            .map(|recipe| crate::bindings::json_bridge::serde_to_py(py, recipe))
            .transpose()
    }

    fn __repr__(&self) -> String {
        format!(
            "DiscountCurve(id='{}', base_date='{}', knots={}, day_count='{}')",
            self.inner.id().as_str(),
            self.inner.base_date(),
            self.inner.knots().len(),
            self.inner.day_count()
        )
    }
}

crate::bindings::macros::py_getters!(PyDiscountCurve |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.knots")]
    knots -> Vec<f64> = s.inner.knots().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.dfs")]
    dfs -> Vec<f64> = s.inner.dfs().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.day_count")]
    day_count -> String = s.inner.day_count().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.calendar_id")]
    calendar_id -> Option<String> = s.inner.calendar_id().map(str::to_owned);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.interp_style")]
    interp_style -> String = s.inner.interp_style().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.discount", "DiscountCurve.extrapolation")]
    extrapolation -> String = s.inner.extrapolation().to_string();
});

impl PyDiscountCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        columns_to_arrow_table([
            ("t", self.inner.knots().to_vec()),
            ("df", self.inner.dfs().to_vec()),
        ])
    }
}

tabular_methods!(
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
