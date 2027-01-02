//! Built-in scenario templates, composition, validation, and parallel shift helpers.

use super::operation_spec;
use super::spec::{PyScenarioSpec, PyScenarioValidationReport, PyTemplateMetadata};
use crate::bindings::pydoc::pydoc;
use crate::errors::scenarios_to_py;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._templates", "parallel_bp_many")]
#[pyfunction]
#[pyo3(signature = (curve_kind, curve_ids, bp, discount_curve_id=None))]
pub(super) fn parallel_bp_many(
    curve_kind: &Bound<'_, PyAny>,
    curve_ids: Vec<String>,
    #[pyo3(from_py_with = crate::bindings::dataframe_utils::real)] bp: f64,
    discount_curve_id: Option<String>,
) -> PyResult<Vec<operation_spec::PyOperationSpec>> {
    let kind = operation_spec::extract_curve_kind(curve_kind)?;
    Ok(finstack_quant_scenarios::parallel_bp_many(
        kind,
        curve_ids,
        bp,
        discount_curve_id.map(Into::into),
    )
    .map_err(scenarios_to_py)?
    .into_iter()
    .map(operation_spec::PyOperationSpec::from_inner)
    .collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._templates", "compose_scenarios")]
#[pyfunction]
pub(super) fn compose_scenarios(
    result_id: &str,
    specs: Vec<PyScenarioSpec>,
) -> PyResult<PyScenarioSpec> {
    let specs = specs.into_iter().map(|spec| spec.inner).collect();
    let composed =
        finstack_quant_scenarios::compose_scenarios(result_id, specs).map_err(scenarios_to_py)?;
    Ok(PyScenarioSpec::from_inner(composed))
}

#[doc = pydoc!("finstack_quant.scenarios._templates", "validate_scenario_spec_json")]
#[pyfunction]
pub(super) fn validate_scenario_spec_json(json: &str) -> PyResult<PyScenarioValidationReport> {
    finstack_quant_scenarios::validate_scenario_spec_json(json)
        .map(PyScenarioValidationReport::from_inner)
        .map_err(crate::errors::scenarios_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._templates", "list_builtin_template_metadata")]
#[pyfunction]
pub(super) fn list_builtin_template_metadata() -> PyResult<Vec<PyTemplateMetadata>> {
    Ok(finstack_quant_scenarios::list_builtin_template_metadata()
        .map_err(scenarios_to_py)?
        .into_iter()
        .cloned()
        .map(PyTemplateMetadata::from_inner)
        .collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._templates", "builtin_template_table")]
#[pyfunction]
pub(super) fn builtin_template_table() -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let table = finstack_quant_scenarios::builtin_template_table().map_err(scenarios_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._templates", "build_from_template")]
#[pyfunction]
pub(super) fn build_from_template(template_id: &str) -> PyResult<PyScenarioSpec> {
    let spec =
        finstack_quant_scenarios::build_from_template(template_id).map_err(scenarios_to_py)?;
    Ok(PyScenarioSpec::from_inner(spec))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._templates", "build_template_component")]
#[pyfunction]
pub(super) fn build_template_component(
    template_id: &str,
    component_id: &str,
) -> PyResult<PyScenarioSpec> {
    let spec = finstack_quant_scenarios::build_template_component(template_id, component_id)
        .map_err(scenarios_to_py)?;
    Ok(PyScenarioSpec::from_inner(spec))
}
