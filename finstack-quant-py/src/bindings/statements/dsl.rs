//! Python wrappers for the statement DSL (parser + compiler).

use crate::errors::statements_to_py;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._dsl", "parse_formula")]
#[pyfunction]
#[pyo3(text_signature = "(formula)")]
fn parse_formula(formula: &str) -> PyResult<String> {
    let ast = finstack_quant_statements::dsl::parse_formula(formula).map_err(statements_to_py)?;
    Ok(ast.to_string())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._dsl", "parse_and_compile")]
#[pyfunction]
#[pyo3(text_signature = "(formula)")]
fn parse_and_compile(formula: &str) -> PyResult<()> {
    finstack_quant_statements::dsl::parse_and_compile(formula).map_err(statements_to_py)?;
    Ok(())
}

/// Register DSL functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(parse_formula, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(parse_and_compile, m)?)?;
    Ok(())
}
