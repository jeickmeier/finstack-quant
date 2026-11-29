//! Base-correlation curve and credit index data bindings.

use std::collections::BTreeMap;
use std::sync::Arc;

use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, CreditIndexData};
use pyo3::prelude::*;

use super::hazard::PyHazardCurve;
use super::helpers::columns_to_arrow_table;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve")]
#[pyclass(
    name = "BaseCorrelationCurve",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyBaseCorrelationCurve {
    /// Shared Rust curve.
    pub(crate) inner: Arc<BaseCorrelationCurve>,
}

impl PyBaseCorrelationCurve {
    /// Build from an existing shared Rust curve.
    pub(crate) fn from_inner(inner: Arc<BaseCorrelationCurve>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyBaseCorrelationCurve {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.__init__")]
    #[new]
    #[pyo3(signature = (id, knots))]
    fn new(id: &str, knots: Vec<(f64, f64)>) -> PyResult<Self> {
        let curve = BaseCorrelationCurve::builder(id)
            .knots(knots)
            .build()
            .map_err(core_to_py)?;
        Ok(Self {
            inner: Arc::new(curve),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.get_correlation")]
    #[pyo3(text_signature = "($self, detachment_pct)")]
    fn get_correlation(&self, detachment_pct: f64) -> PyResult<f64> {
        self.inner
            .get_correlation(detachment_pct)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "BaseCorrelationCurve(id='{}', knots={})",
            self.inner.id().as_str(),
            self.inner.detachment_points().len()
        )
    }
}

crate::bindings::macros::py_getters!(PyBaseCorrelationCurve |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.detachment_points")]
    detachment_points -> Vec<f64> = s.inner.detachment_points().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.correlations")]
    correlations -> Vec<f64> = s.inner.correlations().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.interp_style")]
    interp_style -> String = s.inner.interp_style().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "BaseCorrelationCurve.extrapolation")]
    extrapolation -> String = s.inner.extrapolation().to_string();
});

impl PyBaseCorrelationCurve {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        columns_to_arrow_table([
            ("detachment_pct", self.inner.detachment_points().to_vec()),
            ("correlation", self.inner.correlations().to_vec()),
        ])
    }
}

tabular_methods!(
    PyBaseCorrelationCurve,
    "BaseCorrelationCurve",
    module = "finstack_quant.core.market_data._curves.credit"
);
wire_methods!(
    PyBaseCorrelationCurve,
    BaseCorrelationCurve,
    "BaseCorrelationCurve",
    module = "finstack_quant.core.market_data._curves.credit",
    arc
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData")]
#[pyclass(
    name = "CreditIndexData",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCreditIndexData {
    /// Rust credit index bundle (shared, so `MarketContext` getters hand out
    /// `Arc` clones instead of deep copies).
    pub(crate) inner: Arc<CreditIndexData>,
}

impl PyCreditIndexData {
    /// Build from an existing Rust credit-index bundle.
    pub(crate) fn from_inner(inner: Arc<CreditIndexData>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCreditIndexData {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.__init__")]
    #[new]
    #[pyo3(signature = (num_constituents, recovery_rate, index_credit_curve, base_correlation_curve, *, issuer_curves=None, issuer_recovery_rates=None, issuer_weights=None))]
    fn new(
        num_constituents: u16,
        recovery_rate: f64,
        index_credit_curve: &PyHazardCurve,
        base_correlation_curve: &PyBaseCorrelationCurve,
        issuer_curves: Option<BTreeMap<String, PyRef<'_, PyHazardCurve>>>,
        issuer_recovery_rates: Option<BTreeMap<String, f64>>,
        issuer_weights: Option<BTreeMap<String, f64>>,
    ) -> PyResult<Self> {
        let mut builder = CreditIndexData::builder()
            .num_constituents(num_constituents)
            .recovery_rate(recovery_rate)
            .index_credit_curve(Arc::clone(&index_credit_curve.inner))
            .base_correlation_curve(Arc::clone(&base_correlation_curve.inner));
        if let Some(curves) = issuer_curves {
            builder = builder.issuer_curves(
                curves
                    .into_iter()
                    .map(|(issuer, curve)| (issuer, Arc::clone(&curve.inner))),
            );
        }
        if let Some(rates) = issuer_recovery_rates {
            builder = builder.issuer_recovery_rates(rates);
        }
        if let Some(weights) = issuer_weights {
            builder = builder.issuer_weights(weights);
        }
        let data = builder.build().map_err(core_to_py)?;
        Ok(Self {
            inner: Arc::new(data),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.get_issuer_curve")]
    #[pyo3(text_signature = "($self, issuer_id)")]
    fn get_issuer_curve(&self, issuer_id: &str) -> PyResult<PyHazardCurve> {
        Ok(PyHazardCurve::from_inner(Arc::new(
            self.inner
                .get_issuer_curve(issuer_id)
                .map_err(core_to_py)?
                .clone(),
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.has_issuer_curves")]
    #[pyo3(text_signature = "($self)")]
    fn has_issuer_curves(&self) -> bool {
        self.inner.has_issuer_curves()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.issuer_ids")]
    #[pyo3(text_signature = "($self)")]
    fn issuer_ids(&self) -> Vec<String> {
        self.inner.issuer_ids()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.get_issuer_recovery")]
    #[pyo3(text_signature = "($self, issuer_id)")]
    fn get_issuer_recovery(&self, issuer_id: &str) -> PyResult<f64> {
        self.inner
            .get_issuer_recovery(issuer_id)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.get_issuer_weight")]
    #[pyo3(text_signature = "($self, issuer_id)")]
    fn get_issuer_weight(&self, issuer_id: &str) -> PyResult<f64> {
        self.inner.get_issuer_weight(issuer_id).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "CreditIndexData(num_constituents={}, recovery_rate={}, index_credit_curve='{}', base_correlation_curve='{}')",
            self.inner.num_constituents(),
            self.inner.recovery_rate(),
            self.inner.index_credit_curve().id().as_str(),
            self.inner.base_correlation_curve().id().as_str()
        )
    }
}

crate::bindings::macros::py_getters!(PyCreditIndexData |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.num_constituents")]
    num_constituents -> u16 = s.inner.num_constituents();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.recovery_rate")]
    recovery_rate -> f64 = s.inner.recovery_rate();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.index_credit_curve")]
    index_credit_curve -> PyHazardCurve = PyHazardCurve::from_inner(Arc::clone(s.inner.index_credit_curve()));
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.credit", "CreditIndexData.base_correlation_curve")]
    base_correlation_curve -> PyBaseCorrelationCurve = PyBaseCorrelationCurve::from_inner(Arc::clone(s.inner.base_correlation_curve()));
});
