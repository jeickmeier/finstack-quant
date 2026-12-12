//! Python bindings for `finstack_quant_models::volatility::arbitrage`.
//!
//! `check_surface` runs the selected probes on a core `VolSurface` with
//! the Rust `ArbitrageCheckConfig` wire form and returns an `ArbitrageReport`.

use crate::bindings::core::market_data::curves::PyVolSurface;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::volatility::arbitrage::{
    self as model_arbitrage, ArbitrageCheckConfig, ArbitrageReport,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = pydoc!("finstack_quant.models.volatility._volatility_arbitrage", "ArbitrageReport")]
#[pyclass(
    name = "ArbitrageReport",
    module = "finstack_quant.models.volatility",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyArbitrageReport {
    pub(crate) inner: ArbitrageReport,
}

serde_repr!(PyArbitrageReport, "ArbitrageReport");

py_getters!(PyArbitrageReport("ArbitrageReport", module = "finstack_quant.models.volatility._volatility_arbitrage") |s| {
    vol_surface_id -> &str = &s.inner.vol_surface_id;
    calendar_coverage_gaps -> Vec<String> = s.inner.calendar_coverage_gaps.clone();
    total_violations -> usize = s.inner.violations.len();
});

serde_getters!(
    PyArbitrageReport(
        "ArbitrageReport",
        module = "finstack_quant.models.volatility._volatility_arbitrage"
    ) | s
        | {
            violations = &s.inner.violations;
            status = &s.inner.status;
            coverage = &s.inner.coverage;
            counts_by_type = &s.inner.counts_by_type;
        }
);

impl PyArbitrageReport {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyArbitrageReport,
    "ArbitrageReport",
    module = "finstack_quant.models.volatility._volatility_arbitrage"
);
wire_methods!(
    PyArbitrageReport,
    ArbitrageReport,
    "ArbitrageReport",
    module = "finstack_quant.models.volatility._volatility_arbitrage"
);

#[doc = pydoc!("finstack_quant.models.volatility._volatility_arbitrage", "check_surface")]
#[pyfunction]
#[pyo3(text_signature = "(surface, config)")]
fn check_surface(
    py: Python<'_>,
    surface: PyRef<'_, PyVolSurface>,
    config: &Bound<'_, PyAny>,
) -> PyResult<PyArbitrageReport> {
    let config: ArbitrageCheckConfig = py_to_serde(py, config, "ArbitrageCheckConfig")?;
    let surface = &surface.inner;
    py.detach(|| model_arbitrage::check_surface(surface, &config))
        .map(|inner| PyArbitrageReport { inner })
        .map_err(core_to_py)
}

/// Register volatility arbitrage functions on `finstack_quant.models.volatility`.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_class::<PyArbitrageReport>()?;
    parent.add_function(wrap_pyfunction!(check_surface, parent)?)?;

    Ok(())
}
