//! Typed residual-class analytics (`EquityMetrics`).

use crate::bindings::repr_support::opt_repr;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::EquityMetrics;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.equity_metrics", "EquityMetrics")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "EquityMetrics",
    frozen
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
    module = "finstack_quant.valuations.instruments._structured_credit.equity_metrics"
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
            "EquityMetrics(tranche_id={:?}, irr={}, moic={}, nav_pct={})",
            self.inner.tranche_id,
            opt_repr(self.inner.irr),
            opt_repr(self.inner.moic),
            opt_repr(self.inner.nav_pct)
        )
    }
}

impl PyEquityMetrics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyEquityMetrics,
    "EquityMetrics",
    module = "finstack_quant.valuations.instruments._structured_credit.equity_metrics"
);

crate::bindings::macros::py_getters!(PyEquityMetrics("EquityMetrics", module = "finstack_quant.valuations.instruments._structured_credit.equity_metrics") |s| {
    tranche_id -> String = s.inner.tranche_id.clone();

    currency -> String = s.inner.currency.to_string();

    invested -> f64 = s.inner.invested;

    irr -> Option<f64> = s.inner.irr;

    moic -> Option<f64> = s.inner.moic;

    nav -> PyMoney = PyMoney::from_inner(s.inner.nav);

    nav_pct -> Option<f64> = s.inner.nav_pct;
});
