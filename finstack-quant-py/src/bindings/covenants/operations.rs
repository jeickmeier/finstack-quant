//! Covenant JSON validator Python entry points.

use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._operations", "validate_covenant_spec_json")]
#[pyfunction]
#[pyo3(text_signature = "(spec_json)")]
pub(super) fn validate_covenant_spec_json(py: Python<'_>, spec_json: &str) -> PyResult<String> {
    py.detach(|| {
        finstack_quant_covenants::validate_covenant_spec_json(spec_json)
            .map_err(crate::errors::core_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._operations", "validate_covenant_report_json")]
#[pyfunction]
#[pyo3(text_signature = "(report_json)")]
pub(super) fn validate_covenant_report_json(py: Python<'_>, report_json: &str) -> PyResult<String> {
    py.detach(|| {
        finstack_quant_covenants::validate_covenant_report_json(report_json)
            .map_err(crate::errors::core_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._operations", "validate_covenant_engine_json")]
#[pyfunction]
#[pyo3(text_signature = "(engine_json)")]
pub(super) fn validate_covenant_engine_json(py: Python<'_>, engine_json: &str) -> PyResult<String> {
    py.detach(|| {
        finstack_quant_covenants::validate_covenant_engine_json(engine_json)
            .map_err(crate::errors::core_to_py)
    })
}
