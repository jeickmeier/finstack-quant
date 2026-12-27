//! Price curve bindings.

use crate::bindings::dataframe_utils::real;
use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveConventions};

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, extract_knots, extract_time_point,
    parse_option,
};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve")]
#[pyclass(
    name = "PriceCurve",
    module = "finstack_quant.core.market_data",
    frozen
)]
#[derive(Clone)]
pub struct PyPriceCurve {
    /// Shared Rust curve.
    pub(crate) inner: Arc<PriceCurve>,
}

impl PyPriceCurve {
    /// Build from an existing `Arc<PriceCurve>`.
    pub(crate) fn from_inner(inner: Arc<PriceCurve>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPriceCurve {
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.from_dates")]
    #[staticmethod]
    #[pyo3(
        signature = (id, base_date, points, **options),
        text_signature = "(id, base_date, points, *, kind, day_count, interp, extrapolation, calendar_id=None)"
    )]
    fn from_dates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("PriceCurve.from_dates", options)?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        let kind = options.required("kind", parse_option)?;
        options.finish()?;
        let points = dated_values_from_py(&points)?;
        PriceCurve::from_dates(
            id,
            py_to_date(base_date)?,
            &points,
            PriceCurveConventions {
                kind,
                day_count: source.day_count,
                calendar_id: source.calendar_id,
                interp: source.interp,
                extrapolation: source.extrapolation,
            },
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.flat")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_date, level, kind, day_count)")]
    fn flat(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        #[pyo3(from_py_with = real)] level: f64,
        kind: &str,
        day_count: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        PriceCurve::flat(
            id,
            py_to_date(base_date)?,
            level,
            kind.parse().map_err(core_to_py)?,
            crate::bindings::core::dates::daycount::extract_day_count(day_count)?,
        )
        .map(|curve| Self::from_inner(Arc::new(curve)))
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.__init__")]
    #[new]
    #[pyo3(
        signature = (id, base_date, knots, **options),
        text_signature = "(id, base_date, knots, *, kind, interp, extrapolation, day_count, calendar_id=None)"
    )]
    fn new(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let options = CurveOptions::new("PriceCurve", options)?;
        let source = InterpolatedCurveOptions::extract(&options)?;
        let kind = options.required("kind", parse_option)?;
        options.finish()?;
        PriceCurve::builder(id)
            .base_date(py_to_date(base_date)?)
            .knots(extract_knots(knots)?)
            .kind(kind)
            .day_count(source.day_count)
            .calendar_id_opt(source.calendar_id)
            .interp(source.interp)
            .extrapolation(source.extrapolation)
            .build()
            .map(|curve| Self::from_inner(Arc::new(curve)))
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.net_convenience_yield")]
    #[pyo3(text_signature = "($self, discount, t)")]
    fn net_convenience_yield(
        &self,
        discount: PyRef<'_, super::discount::PyDiscountCurve>,
        #[pyo3(from_py_with = real)] t: f64,
    ) -> PyResult<f64> {
        self.inner
            .net_convenience_yield(&discount.inner, t)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.bump_parallel_pct")]
    fn bump_parallel_pct(&self, #[pyo3(from_py_with = real)] pct: f64) -> PyResult<Self> {
        self.inner
            .bump_parallel_pct(pct)
            .map(|curve| Self::from_inner(Arc::new(curve)))
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.price")]
    #[pyo3(text_signature = "($self, t)")]
    fn price(&self, t: &Bound<'_, PyAny>) -> PyResult<f64> {
        match extract_time_point(t)? {
            TimePoint::Years(t) => self.inner.price(t).map_err(core_to_py),
            TimePoint::Date(d) => self.inner.price_on_date(d).map_err(core_to_py),
        }
    }
}

serde_repr!(PyPriceCurve, "PriceCurve", arc);

py_getters!(PyPriceCurve("PriceCurve", module = "finstack_quant.core.market_data._curves.price") |s| {
    id -> &str = s.inner.id().as_str();
    kind -> &'static str = s.inner.kind().as_str();
    calendar_id -> Option<&str> = s.inner.calendar_id();
    knots -> Vec<f64> = s.inner.knots().to_vec();
    prices -> Vec<f64> = s.inner.prices().to_vec();
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count());
    interp_style -> String = s.inner.interp_style().to_string();
    extrapolation -> String = s.inner.extrapolation().to_string();
});

py_py_getters!(PyPriceCurve("PriceCurve", module = "finstack_quant.core.market_data._curves.price") |s, py, 'py| {
    base_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.base_date());
});

impl PyPriceCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyPriceCurve,
    "PriceCurve",
    module = "finstack_quant.core.market_data._curves.price"
);
plot_accessor!(
    PyPriceCurve,
    "PriceCurve",
    module = "finstack_quant.core.market_data._curves.price"
);
wire_methods!(
    PyPriceCurve,
    PriceCurve,
    "PriceCurve",
    module = "finstack_quant.core.market_data._curves.price",
    arc
);
