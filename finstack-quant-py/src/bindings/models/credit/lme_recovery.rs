//! Python bindings for `finstack_quant_models::credit::lme_recovery`.

use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{serde_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::entity_recovery::RecoveryStructure;
use finstack_quant_models::credit::lme_recovery::{self as lme, LmeRecovery, LmeStep};
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = pydoc!("finstack_quant.models.credit.lme_recovery", "LmeRecovery")]
#[pyclass(
    name = "LmeRecovery",
    module = "finstack_quant.models.credit.lme_recovery",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLmeRecovery {
    inner: LmeRecovery,
}

serde_repr!(PyLmeRecovery, "LmeRecovery");

serde_getters!(
    PyLmeRecovery(
        "LmeRecovery",
        module = "finstack_quant.models.credit.lme_recovery"
    ) | s
        | {
            structure = &s.inner.structure;
            before = &s.inner.before;
            after = &s.inner.after;
            claims = &s.inner.claims;
        }
);

tabular_methods!(
    PyLmeRecovery,
    "LmeRecovery",
    module = "finstack_quant.models.credit.lme_recovery",
    table = to_table
);
wire_methods!(
    PyLmeRecovery,
    LmeRecovery,
    "LmeRecovery",
    module = "finstack_quant.models.credit.lme_recovery"
);

#[doc = pydoc!("finstack_quant.models.credit.lme_recovery", "lme_recovery")]
#[pyfunction]
#[pyo3(text_signature = "(structure, steps)")]
fn lme_recovery(structure: &Bound<'_, PyAny>, steps: &Bound<'_, PyAny>) -> PyResult<PyLmeRecovery> {
    let py = structure.py();
    let structure: RecoveryStructure = py_to_serde(py, structure, "RecoveryStructure")?;
    let steps: Vec<LmeStep> = py_to_serde(py, steps, "steps")?;
    py.detach(|| lme::lme_recovery(&structure, &steps))
        .map(|inner| PyLmeRecovery { inner })
        .map_err(core_to_py)
}

/// Build the `finstack_quant.models.credit.lme_recovery` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "lme_recovery",
        pydoc!("finstack_quant.models.credit.lme_recovery", "__module__"),
        &["LmeRecovery", "lme_recovery"],
        |m| {
            m.add_class::<PyLmeRecovery>()?;
            m.add_function(wrap_pyfunction!(lme_recovery, m)?)?;
            Ok(())
        },
    )
}
