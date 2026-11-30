//! Native units and coordinates for valuation metrics and result fields.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::json_bridge::serde_to_py;
use crate::errors::core_to_py;
use finstack_quant_valuations::results;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._metadata", "metric_metadata")]
#[pyfunction]
#[pyo3(text_signature = "(keys)")]
fn metric_metadata<'py>(py: Python<'py>, keys: Vec<String>) -> PyResult<Bound<'py, PyAny>> {
    let metadata = finstack_quant_valuations::pricer::metric_metadata(&keys).map_err(core_to_py)?;
    serde_to_py(py, &metadata)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._metadata", "tranche_solve_field_units")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn tranche_solve_field_units(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    serde_to_py(py, &results::tranche_solve_field_units())
}

macro_rules! currency_field_units {
    ($($name:ident),+ $(,)?) => {
        $(
            #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._metadata", stringify!($name))]
            #[pyfunction]
            fn $name<'py>(py: Python<'py>, currency: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
                serde_to_py(py, &results::$name(extract_currency(currency)?))
            }
        )+

        pub(super) const EXPORTS: &[&str] = &[
            "metric_metadata",
            "tranche_solve_field_units",
            $(stringify!($name)),+
        ];

        pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
            module.add_function(wrap_pyfunction!(metric_metadata, module)?)?;
            module.add_function(wrap_pyfunction!(tranche_solve_field_units, module)?)?;
            $(module.add_function(wrap_pyfunction!($name, module)?)?;)+
            Ok(())
        }
    };
}

currency_field_units!(
    bond_quote_set_field_units,
    equity_metrics_field_units,
    pool_report_field_units,
    scenario_table_field_units,
    simulation_field_units,
    tranche_metric_field_units,
);
