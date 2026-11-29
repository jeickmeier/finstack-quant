//! Typed residual-class analytics (`EquityMetrics`).

use crate::bindings::repr_support::opt_repr;
use pyo3::prelude::*;

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::EquityMetrics;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "EquityMetrics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyEquityMetrics {
    /// Inner canonical Rust metrics.
    pub(crate) inner: EquityMetrics,
}

crate::bindings::macros::wire_methods!(
    PyEquityMetrics,
    EquityMetrics,
    "EquityMetrics",
    module = "finstack_quant.valuations.instruments._structured_credit.equity_metrics",
    to_dict
);

#[pymethods]
impl PyEquityMetrics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.cash_on_cash")]
    #[getter]
    fn cash_on_cash<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, Option<f64>)>> {
        self.inner
            .cash_on_cash
            .iter()
            .map(|(date, value)| Ok((date_to_py(py, *date)?, *value)))
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "EquityMetrics(tranche_id={:?}, irr={}, moic={:?}, nav_pct={})",
            self.inner.tranche_id,
            opt_repr(self.inner.irr),
            self.inner.moic,
            self.inner.nav_pct
        )
    }
}

impl PyEquityMetrics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table())
    }
}

crate::bindings::macros::tabular_methods!(
    PyEquityMetrics,
    "EquityMetrics",
    module = "finstack_quant.valuations.instruments._structured_credit.equity_metrics"
);

crate::bindings::macros::py_getters!(PyEquityMetrics |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.tranche_id")]
    tranche_id -> String = s.inner.tranche_id.clone();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.currency")]
    currency -> String = s.inner.currency.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.invested")]
    invested -> f64 = s.inner.invested;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.irr")]
    irr -> Option<f64> = s.inner.irr;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.moic")]
    moic -> Option<f64> = s.inner.moic;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics.nav_pct")]
    nav_pct -> f64 = s.inner.nav_pct;
});
