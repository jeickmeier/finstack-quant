//! Portfolio historical VaR / expected shortfall by full revaluation.
//!
//! Binds `finstack_quant_valuations::pricer::calculate_var`
//! and its typed `VarResult`. The per-instrument `hvar` metric reprices one
//! instrument; this entry point reprices a whole list under every scenario and
//! takes the quantile of the summed P&L, so diversification is preserved.

use super::instruments::pricing::PyMarketHistory;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{InstrumentArg, extract_instrument};
use crate::bindings::json_bridge::{extract_typed_or_serde, py_to_serde};
use crate::errors::core_to_py;
use finstack_quant_valuations::metrics::risk::VarConfig;
use finstack_quant_valuations::metrics::risk::var_calculator::VarResult;
use finstack_quant_valuations::pricer::calculate_var as rust_calculate_var;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._var", "calculate_var")]
#[pyfunction]
#[pyo3(signature = (instruments, market, history, as_of, config, model=None))]
#[pyo3(text_signature = "(instruments, market, history, as_of, config, model=None)")]
fn calculate_var(
    py: Python<'_>,
    instruments: Vec<Bound<'_, PyAny>>,
    market: PyRef<'_, PyMarketContext>,
    history: &Bound<'_, PyAny>,
    as_of: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
    model: Option<&str>,
) -> PyResult<PyVarResult> {
    let instruments = instruments
        .iter()
        .map(extract_instrument)
        .collect::<PyResult<Vec<InstrumentArg>>>()?;
    let history = extract_typed_or_serde(history, "MarketHistory", |history: &PyMarketHistory| {
        history.inner.clone()
    })?;
    let config: VarConfig = py_to_serde(py, config, "VarConfig")?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    py.detach(|| {
        let parsed = instruments
            .into_iter()
            .map(|instrument| instrument.into_parsed(None, None))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let refs: Vec<_> = parsed.iter().map(|p| p.as_instrument()).collect();
        rust_calculate_var(
            &refs,
            market,
            &history,
            as_of,
            &config,
            model,
            finstack_quant_calibration::recalibration::pricing_options().recalibration_provider,
        )
    })
    .map(|inner| PyVarResult { inner })
    .map_err(core_to_py)
}

impl PyVarResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyVarResult,
    "VarResult",
    module = "finstack_quant.valuations._var"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._var", "VarResult")]
#[pyclass(name = "VarResult", module = "finstack_quant.valuations", frozen, eq)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyVarResult {
    pub(crate) inner: VarResult,
}

crate::bindings::macros::plot_accessor!(
    PyVarResult,
    "VarResult",
    module = "finstack_quant.valuations._var"
);

crate::bindings::macros::wire_methods!(
    PyVarResult,
    VarResult,
    "VarResult",
    module = "finstack_quant.valuations._var"
);

#[pymethods]
impl PyVarResult {
    fn __repr__(&self) -> String {
        format!(
            "VarResult(var={:?}, expected_shortfall={:?}, num_scenarios={}, confidence_level={}, tail_mass={})",
            self.inner.var,
            self.inner.expected_shortfall,
            self.inner.num_scenarios,
            self.inner.confidence_level,
            self.inner.tail_mass
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._var", "VarResult.scenario_pnls")]
    #[getter]
    fn scenario_pnls<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.scenario_pnls)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations._var", "VarResult.provenance")]
    #[getter]
    fn provenance<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::json_bridge::opt_serde_to_py(py, self.inner.provenance.as_ref())
    }
}

crate::bindings::macros::py_getters!(PyVarResult("VarResult", module = "finstack_quant.valuations._var") |s| {
    var -> Option<f64> = s.inner.var;

    expected_shortfall -> Option<f64> = s.inner.expected_shortfall;

    pnl_distribution -> Vec<f64> = s.inner.pnl_distribution.clone();

    num_scenarios -> usize = s.inner.num_scenarios;

    confidence_level -> f64 = s.inner.confidence_level;

    tail_mass -> f64 = s.inner.tail_mass;
});

/// Register the historical VaR entry point and result type.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyVarResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(calculate_var, m)?)?;
    Ok(())
}
