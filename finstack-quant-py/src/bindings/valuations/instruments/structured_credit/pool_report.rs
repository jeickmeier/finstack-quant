//! Typed collateral-pool report (`PoolReport`, `PoolConcentrationEntry`).

use pyo3::prelude::*;

use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    PoolConcentrationEntry, PoolReport,
};

use super::pool_stats::PyPoolStats;
use crate::bindings::core::money::PyMoney;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_report", "PoolConcentrationEntry")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "PoolConcentrationEntry",
    frozen
)]
#[derive(Clone)]
pub struct PyPoolConcentrationEntry {
    /// Inner canonical Rust concentration row.
    pub(crate) inner: PoolConcentrationEntry,
}

crate::bindings::macros::wire_methods!(
    PyPoolConcentrationEntry,
    PoolConcentrationEntry,
    "PoolConcentrationEntry",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_report"
);

crate::bindings::macros::serde_repr!(PyPoolConcentrationEntry, "PoolConcentrationEntry");

crate::bindings::macros::py_getters!(PyPoolConcentrationEntry("PoolConcentrationEntry", module = "finstack_quant.valuations.instruments._structured_credit.pool_report") |s| {
    key -> Option<String> = s.inner.key.clone();

    balance -> PyMoney = PyMoney::from_inner(s.inner.balance);

    balance_pct -> f64 = s.inner.balance_pct;

    asset_count -> usize = s.inner.asset_count;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_report", "PoolReport")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "PoolReport",
    frozen
)]
#[derive(Clone)]
pub struct PyPoolReport {
    /// Inner canonical Rust pool report.
    pub(crate) inner: PoolReport,
}

crate::bindings::macros::plot_accessor!(
    PyPoolReport,
    "PoolReport",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_report"
);

crate::bindings::macros::wire_methods!(
    PyPoolReport,
    PoolReport,
    "PoolReport",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_report"
);

/// Wrap one concentration table for a getter.
fn entries(rows: &[PoolConcentrationEntry]) -> Vec<PyPoolConcentrationEntry> {
    rows.iter()
        .map(|inner| PyPoolConcentrationEntry {
            inner: inner.clone(),
        })
        .collect()
}

#[pymethods]
impl PyPoolReport {
    fn __repr__(&self) -> String {
        format!(
            "PoolReport(total_balance={}, warf={}, obligors={}, industries={}, ratings={})",
            self.inner.total_balance,
            crate::bindings::repr_support::opt_repr(self.inner.warf),
            self.inner.by_obligor.len(),
            self.inner.by_industry.len(),
            self.inner.by_rating.len()
        )
    }
}

impl PyPoolReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        crate::bindings::core::table::PyArrowTable::from_envelope(
            &self.inner.to_table().map_err(crate::errors::core_to_py)?,
        )
    }
}

crate::bindings::macros::tabular_methods!(
    PyPoolReport,
    "PoolReport",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_report"
);

crate::bindings::macros::py_getters!(PyPoolReport("PoolReport", module = "finstack_quant.valuations.instruments._structured_credit.pool_report") |s| {
    total_balance -> PyMoney = PyMoney::from_inner(s.inner.total_balance);

    stats -> PyPoolStats = PyPoolStats { inner: s.inner.stats.clone() };

    warf -> Option<f64> = s.inner.warf;

    by_obligor -> Vec<PyPoolConcentrationEntry> = entries(&s.inner.by_obligor);

    by_industry -> Vec<PyPoolConcentrationEntry> = entries(&s.inner.by_industry);

    by_rating -> Vec<PyPoolConcentrationEntry> = entries(&s.inner.by_rating);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_report", "pool_report")]
#[pyfunction]
#[pyo3(text_signature = "(pool, as_of)")]
pub(crate) fn pool_report(
    pool: PyRef<'_, super::PyAssetPool>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<PyPoolReport> {
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    finstack_quant_valuations::instruments::fixed_income::structured_credit::pool_report(
        &pool.inner,
        as_of,
    )
    .map(|inner| PyPoolReport { inner })
    .map_err(crate::errors::core_to_py)
}
