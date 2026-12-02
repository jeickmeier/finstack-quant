//! Typed collateral-pool statistics (`PoolStats`).

use pyo3::prelude::*;

use crate::bindings::core::table::PyArrowTable;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::PoolStats;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_stats", "PoolStats")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "PoolStats",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPoolStats {
    /// Inner canonical Rust pool statistics.
    pub(crate) inner: PoolStats,
}

crate::bindings::macros::wire_methods!(
    PyPoolStats,
    PoolStats,
    "PoolStats",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_stats"
);

crate::bindings::macros::serde_repr!(PyPoolStats, "PoolStats");

impl PyPoolStats {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyPoolStats,
    "PoolStats",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_stats"
);

crate::bindings::macros::py_getters!(PyPoolStats("PoolStats", module = "finstack_quant.valuations.instruments._structured_credit.pool_stats") |s| {
    wac -> Option<f64> = s.inner.wac;

    weighted_avg_spread_bp -> Option<f64> = s.inner.weighted_avg_spread_bp;

    weighted_avg_maturity -> Option<f64> = s.inner.weighted_avg_maturity;

    diversity_score -> Option<f64> = s.inner.diversity_score;

    num_obligors -> usize = s.inner.num_obligors;

    num_industries -> usize = s.inner.num_industries;

    defaulted_balance_pct -> f64 = s.inner.defaulted_balance_pct;

    undrawn_commitment -> f64 = s.inner.undrawn_commitment;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_stats", "calculate_pool_stats")]
#[pyfunction]
#[pyo3(text_signature = "(pool, as_of)")]
pub(crate) fn calculate_pool_stats(
    pool: PyRef<'_, super::PyAssetPool>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<PyPoolStats> {
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    finstack_quant_valuations::instruments::fixed_income::structured_credit::calculate_pool_stats(
        &pool.inner,
        as_of,
    )
    .map(|inner| PyPoolStats { inner })
    .map_err(crate::errors::core_to_py)
}
