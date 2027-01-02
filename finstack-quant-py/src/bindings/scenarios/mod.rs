//! Python bindings for the `finstack-quant-scenarios` crate.
//!
//! Scenarios are spec-based (serde), so this module exposes typed specification
//! construction, validation, template registry discovery, and scenario engine
//! application. Every entry point takes the typed wrapper (JSON text is loaded
//! with its `from_json`); errors map through `crate::errors::scenarios_to_py`.

pub(crate) mod engine;
mod horizon;
pub(crate) mod operation_spec;
mod schema;
pub(crate) mod spec;
mod templates;

use pyo3::prelude::*;
use pyo3::types::PyList;
use spec::{PyScenarioSpec, PyScenarioValidationReport, PyTemplateMetadata};
use templates::{
    build_from_template, build_template_component, builtin_template_table, compose_scenarios,
    list_builtin_template_metadata, parallel_bp_many, validate_scenario_spec_json,
};

pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "scenarios")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.scenarios", "__module__"),
    )?;

    m.add_class::<PyScenarioSpec>()?;
    m.add_class::<PyScenarioValidationReport>()?;
    m.add_class::<PyTemplateMetadata>()?;
    m.add_function(wrap_pyfunction!(compose_scenarios, &m)?)?;
    m.add_function(wrap_pyfunction!(parallel_bp_many, &m)?)?;
    m.add_function(wrap_pyfunction!(validate_scenario_spec_json, &m)?)?;
    m.add_function(wrap_pyfunction!(list_builtin_template_metadata, &m)?)?;
    m.add_function(wrap_pyfunction!(builtin_template_table, &m)?)?;
    m.add_function(wrap_pyfunction!(build_from_template, &m)?)?;
    m.add_function(wrap_pyfunction!(build_template_component, &m)?)?;
    engine::register(py, &m)?;
    horizon::register(py, &m)?;
    operation_spec::register(py, &m)?;

    schema::register(py, &m)?;
    // Sorted; must agree with the `.pyi` stub.
    let all = PyList::new(
        py,
        [
            "ApplicationReport",
            "ApplicationResult",
            "CurveKind",
            "HierarchyTarget",
            "HorizonBreakeven",
            "HorizonResult",
            "OperationSpec",
            "RateBindingSpec",
            "ScenarioSpec",
            "ScenarioValidationReport",
            "TemplateMetadata",
            "TenorMatchMode",
            "TimeRollMode",
            "apply_scenario",
            "build_from_template",
            "build_template_component",
            "builtin_template_table",
            "compose_scenarios",
            "compute_horizon_return",
            "horizon_breakeven",
            "list_builtin_template_metadata",
            "normalize_horizon_return",
            "parallel_bp_many",
            "schema",
            "validate_scenario_spec_json",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
