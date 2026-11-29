//! Price curve bindings.

use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{
    CurveOptions, InterpolatedCurveOptions, TimePoint, columns_to_arrow_table, extract_knots,
    extract_time_point, parse_option,
};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dated_values_from_py, py_to_date};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

#[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve")]
#[pyclass(
    name = "PriceCurve",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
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
    fn from_dates(
        id: &str,
        base_date: &Bound<'_, PyAny>,
        points: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        kind: &str,
        day_count: &Bound<'_, PyAny>,
        interp: &str,
        extrapolation: &str,
    ) -> PyResult<Self> {
        let points = dated_values_from_py(&points)?;
        PriceCurve::from_dates(
            id,
            py_to_date(base_date)?,
            &points,
            kind.parse::<PriceCurveKind>().map_err(core_to_py)?,
            extract_day_count(day_count)?,
            interp.parse::<InterpStyle>().map_err(core_to_py)?,
            extrapolation
                .parse::<ExtrapolationPolicy>()
                .map_err(core_to_py)?,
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

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.bump_parallel_pct")]
    fn bump_parallel_pct(&self, pct: f64) -> PyResult<Self> {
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

    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.base_date")]
    #[getter]
    fn base_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.base_date())
    }

    fn __repr__(&self) -> String {
        format!(
            "PriceCurve(id='{}', kind='{}', base_date='{}', knots={})",
            self.inner.id().as_str(),
            self.inner.kind(),
            self.inner.base_date(),
            self.inner.knots().len()
        )
    }
}

crate::bindings::macros::py_getters!(PyPriceCurve |s| {
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.kind")]
    kind -> &'static str = s.inner.kind().as_str();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.calendar_id")]
    calendar_id -> Option<String> = s.inner.calendar_id().map(str::to_owned);
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.knots")]
    knots -> Vec<f64> = s.inner.knots().to_vec();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.prices")]
    prices -> Vec<f64> = s.inner.prices().to_vec();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.day_count")]
    day_count -> String = s.inner.day_count().to_string();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.interp_style")]
    interp_style -> String = s.inner.interp_style().to_string();
    #[doc = pydoc!("finstack_quant.core.market_data._curves.price", "PriceCurve.extrapolation")]
    extrapolation -> String = s.inner.extrapolation().to_string();
});

impl PyPriceCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        columns_to_arrow_table([
            ("t", self.inner.knots().to_vec()),
            ("price", self.inner.prices().to_vec()),
        ])
    }
}

tabular_methods!(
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
