//! Typed Python wrappers for scenario specifications and template metadata.

use crate::bindings::date_utils::date_to_py;
use crate::bindings::extract::parse_label;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::scenarios_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;

use super::operation_spec::PyOperationSpec;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec")]
#[pyclass(
    name = "ScenarioSpec",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyScenarioSpec {
    pub(crate) inner: finstack_quant_scenarios::ScenarioSpec,
}

impl PyScenarioSpec {
    pub(crate) fn from_inner(inner: finstack_quant_scenarios::ScenarioSpec) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyScenarioSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.specification_id")]
    fn specification_id(&self) -> PyResult<String> {
        self.inner.specification_id().map_err(scenarios_to_py)
    }

    #[new]
    #[pyo3(signature = (
        id,
        operations,
        name=None,
        description=None,
        priority=None,
        resolution_mode=None
    ))]
    fn new(
        id: &str,
        operations: Vec<PyOperationSpec>,
        name: Option<&str>,
        description: Option<&str>,
        #[pyo3(from_py_with = crate::bindings::dataframe_utils::optional_integer)] priority: Option<
            i32,
        >,
        resolution_mode: Option<&str>,
    ) -> PyResult<Self> {
        let defaults = finstack_quant_scenarios::ScenarioSpec::default();
        let inner = finstack_quant_scenarios::ScenarioSpec {
            id: id.to_string(),
            name: name.map(str::to_string),
            description: description.map(str::to_string),
            operations: operations
                .into_iter()
                .map(|operation| operation.inner)
                .collect(),
            priority: priority.unwrap_or(defaults.priority),
            template_lineage: Vec::new(),
            resolution_mode: resolution_mode
                .map(|label| {
                    parse_label::<finstack_quant_core::market_data::hierarchy::ResolutionMode>(
                        label,
                        "resolution_mode",
                    )
                })
                .transpose()?
                .unwrap_or(defaults.resolution_mode),
        };
        inner.validate().map_err(scenarios_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.requires_instruments")]
    fn requires_instruments(&self) -> bool {
        self.inner.requires_instruments()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.mutates_instruments")]
    fn mutates_instruments(&self) -> bool {
        self.inner.mutates_instruments()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.retarget")]
    fn retarget(&self, bindings: indexmap::IndexMap<String, String>) -> PyResult<Self> {
        self.inner
            .retarget(&bindings)
            .map(Self::from_inner)
            .map_err(scenarios_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "ScenarioSpec.to_operations_table")]
    fn to_operations_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self
            .inner
            .to_operations_table()
            .map_err(crate::errors::core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyScenarioSpec("ScenarioSpec", module = "finstack_quant.scenarios._spec") |s| {
    id -> &str = &s.inner.id;
    name -> Option<&str> = s.inner.name.as_deref();
    description -> Option<&str> = s.inner.description.as_deref();
    operations -> Vec<PyOperationSpec> = s
        .inner
        .operations
        .iter()
        .cloned()
        .map(|inner| PyOperationSpec { inner })
        .collect();
    priority -> i32 = s.inner.priority;
    resolution_mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.resolution_mode);
});
serde_getters!(
    PyScenarioSpec("ScenarioSpec", module = "finstack_quant.scenarios._spec") | s | {
        template_lineage = &s.inner.template_lineage;
    }
);
serde_repr!(PyScenarioSpec, "ScenarioSpec");

impl PyScenarioSpec {
    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| finstack_quant_scenarios::ScenarioSpec::from_json(json))
            .map(Self::from_inner)
            .map_err(scenarios_to_py)
    }
}

wire_methods!(
    PyScenarioSpec,
    "ScenarioSpec",
    module = "finstack_quant.scenarios._spec",
    decode = decode_json
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._spec", "TemplateMetadata")]
#[pyclass(
    name = "TemplateMetadata",
    module = "finstack_quant.scenarios",
    eq,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyTemplateMetadata {
    pub(crate) inner: finstack_quant_scenarios::TemplateMetadata,
}

impl PyTemplateMetadata {
    pub(crate) fn from_inner(inner: finstack_quant_scenarios::TemplateMetadata) -> Self {
        Self { inner }
    }
}

py_getters!(PyTemplateMetadata("TemplateMetadata", module = "finstack_quant.scenarios._spec") |s| {
    id -> &str = &s.inner.id;
    name -> &str = &s.inner.name;
    description -> &str = &s.inner.description;
    asset_classes -> PyResult<Vec<String>> = s
        .inner
        .asset_classes
        .iter()
        .map(crate::bindings::extract::label)
        .collect();
    tags -> Vec<String> = s.inner.tags.clone();
    classification -> PyResult<String> = crate::bindings::extract::label(&s.inner.classification);
    severity -> PyResult<String> = crate::bindings::extract::label(&s.inner.severity);
    components -> Vec<String> = s.inner.components.clone();
});
py_py_getters!(PyTemplateMetadata("TemplateMetadata", module = "finstack_quant.scenarios._spec") |s, py, 'py| {
    event_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.event_date);
});
serde_repr!(PyTemplateMetadata, "TemplateMetadata");
wire_methods!(
    PyTemplateMetadata,
    finstack_quant_scenarios::TemplateMetadata,
    "TemplateMetadata",
    module = "finstack_quant.scenarios._spec"
);

#[doc = pydoc!("finstack_quant.scenarios._spec", "ScenarioValidationReport")]
#[pyclass(
    name = "ScenarioValidationReport",
    module = "finstack_quant.scenarios",
    eq,
    frozen
)]
#[derive(PartialEq)]
pub(crate) struct PyScenarioValidationReport {
    inner: finstack_quant_scenarios::ScenarioValidationReport,
}

serde_repr!(PyScenarioValidationReport, "ScenarioValidationReport");

impl PyScenarioValidationReport {
    pub(super) fn from_inner(inner: finstack_quant_scenarios::ScenarioValidationReport) -> Self {
        Self { inner }
    }
}

py_getters!(PyScenarioValidationReport("ScenarioValidationReport", module = "finstack_quant.scenarios._spec") |s| {
    valid -> bool = s.inner.valid;
    errors -> Vec<String> = s.inner.errors.clone();
    requires_instruments -> bool = s.inner.requires_instruments;
    mutates_instruments -> bool = s.inner.mutates_instruments;
    operation_count -> usize = s.inner.operation_count;
});
wire_methods!(
    PyScenarioValidationReport,
    finstack_quant_scenarios::ScenarioValidationReport,
    "ScenarioValidationReport",
    module = "finstack_quant.scenarios._spec"
);
