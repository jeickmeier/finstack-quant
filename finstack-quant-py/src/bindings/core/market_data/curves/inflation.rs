//! Inflation curve bindings.

use crate::bindings::dataframe_utils::real;
use std::sync::Arc;

use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::market_data::term_structures::InflationCurve;
use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, extract_knots, extract_time_point,
};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve")]
#[pyclass(
    name = "InflationCurve",
    module = "finstack_quant.core.market_data",
    frozen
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
    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.get_series")]
    fn get_series<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, self.inner.get_series())
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.from_dates")]
    #[staticmethod]
    #[pyo3(
        signature = (id, base_date, points, **options),
        text_signature = "(id, base_date, points, *, series, day_count, interp, extrapolation, calendar_id=None)"
    )]
    fn from_dates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("InflationCurve.from_dates", options)?;
        let series = options.required("series", |obj| py_to_serde(obj.py(), obj, "series"))?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        options.finish()?;
        let points = dated_values_from_py(&points)?;
        InflationCurve::from_dates(
            (id, series),
            py_to_date(base_date)?,
            &points,
            source.day_count,
            source.interp,
            source.extrapolation,
            source.calendar_id.as_deref(),
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.inflation", "InflationCurve.__init__")]
    #[new]
    #[pyo3(
        signature = (id, base_date, knots, **options),
        text_signature = "(id, base_date, knots, *, series, day_count, interp, extrapolation, calendar_id=None)"
    )]
    fn new(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("InflationCurve", options)?;
        let series = options.required("series", |obj| py_to_serde(obj.py(), obj, "series"))?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        options.finish()?;
        InflationCurve::builder(id)
            .series(series)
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
    fn inflation_rate(
        &self,
        #[pyo3(from_py_with = real)] t1: f64,
        #[pyo3(from_py_with = real)] t2: f64,
    ) -> PyResult<f64> {
        self.inner.inflation_rate(t1, t2).map_err(core_to_py)
    }
}

serde_repr!(PyInflationCurve, "InflationCurve", arc);

py_getters!(PyInflationCurve("InflationCurve", module = "finstack_quant.core.market_data._curves.inflation") |s| {
    id -> &str = s.inner.id().as_str();
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count());
    calendar_id -> Option<&str> = s.inner.calendar_id();
    base_cpi -> f64 = s.inner.base_cpi();
    knots -> Vec<f64> = s.inner.knots().to_vec();
    cpi_levels -> Vec<f64> = s.inner.cpi_levels().to_vec();
    interp_style -> String = s.inner.interp_style().to_string();
    extrapolation -> String = s.inner.extrapolation().to_string();
});

py_py_getters!(PyInflationCurve("InflationCurve", module = "finstack_quant.core.market_data._curves.inflation") |s, py, 'py| {
    base_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.base_date());
});

impl PyInflationCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyInflationCurve,
    "InflationCurve",
    module = "finstack_quant.core.market_data._curves.inflation"
);
plot_accessor!(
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
