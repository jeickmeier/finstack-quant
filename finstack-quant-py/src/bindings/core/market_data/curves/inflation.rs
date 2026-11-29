//! Inflation curve bindings.

use std::sync::Arc;

use finstack_quant_core::market_data::term_structures::InflationCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, columns_to_arrow_table, extract_knots,
    extract_time_point,
};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve")]
#[pyclass(
    name = "InflationCurve",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyInflationCurve {
    pub(crate) inner: Arc<InflationCurve>,
}

impl PyInflationCurve {
    pub(crate) fn from_inner(inner: Arc<InflationCurve>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyInflationCurve {
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.from_dates")]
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
        InflationCurve::from_dates(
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

    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.__init__")]
    #[new]
    #[pyo3(
        signature = (id, base_date, knots, **options),
        text_signature = "(id, base_date, knots, *, day_count, interp, extrapolation, calendar_id=None)"
    )]
    fn new(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("InflationCurve", options)?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        options.finish()?;
        InflationCurve::builder(id)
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

    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.cpi")]
    fn cpi(&self, t: &Bound<'_, PyAny>) -> PyResult<f64> {
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.cpi(t).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.cpi_on_date(d).map_err(core_to_py),
        }
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.inflation_rate")]
    fn inflation_rate(&self, t1: f64, t2: f64) -> PyResult<f64> {
        self.inner.inflation_rate(t1, t2).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.base_date")]
    #[getter]
    fn base_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.base_date())
    }

    fn __repr__(&self) -> String {
        format!(
            "InflationCurve(id='{}', base_date='{}', base_cpi={}, knots={})",
            self.inner.id().as_str(),
            self.inner.base_date(),
            self.inner.base_cpi(),
            self.inner.knots().len(),
        )
    }
}

crate::bindings::macros::py_getters!(PyInflationCurve |s| {
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.day_count")]
    day_count -> String = s.inner.day_count().to_string();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.calendar_id")]
    calendar_id -> Option<&str> = s.inner.calendar_id();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.base_cpi")]
    base_cpi -> f64 = s.inner.base_cpi();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.knots")]
    knots -> Vec<f64> = s.inner.knots().to_vec();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.cpi_levels")]
    cpi_levels -> Vec<f64> = s.inner.cpi_levels().to_vec();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.interp_style")]
    interp_style -> String = s.inner.interp_style().to_string();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.extrapolation")]
    extrapolation -> String = s.inner.extrapolation().to_string();
});

impl PyInflationCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        columns_to_arrow_table([
            ("t", self.inner.knots().to_vec()),
            ("cpi", self.inner.cpi_levels().to_vec()),
        ])
    }
}

tabular_methods!(
    PyInflationCurve,
    "InflationCurve",
    module = "finstack_quant.core.market_data._curves.inflation"
);
wire_methods!(
    PyInflationCurve,
    InflationCurve,
    "InflationCurve",
    module = "finstack_quant.core.market_data._curves.inflation",
    arc
);
