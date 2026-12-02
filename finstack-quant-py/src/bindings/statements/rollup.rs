//! Python wrapper for the statement-result rollup specification.
//!
//! The rollup itself is ``StatementResult.rollup`` (see `evaluator.rs`),
//! mirroring Rust's `StatementResult::rollup`.

use crate::bindings::macros::{py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::core_to_py;
use finstack_quant_core::dates::PeriodKind;
use finstack_quant_statements::evaluator::RollupSpec as RustRollupSpec;
use finstack_quant_statements::types::RollupMethod;
use indexmap::IndexMap;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements._rollup", "RollupSpec")]
#[pyclass(
    name = "RollupSpec",
    module = "finstack_quant.statements",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyRollupSpec {
    pub(crate) inner: RustRollupSpec,
}

wire_methods!(
    PyRollupSpec,
    RustRollupSpec,
    "RollupSpec",
    module = "finstack_quant.statements._rollup"
);

#[pymethods]
impl PyRollupSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._rollup", "RollupSpec.__init__")]
    #[new]
    #[pyo3(signature = (frequency, methods=None))]
    fn new(frequency: &str, methods: Option<IndexMap<String, String>>) -> PyResult<Self> {
        let frequency: PeriodKind = frequency.parse().map_err(core_to_py)?;
        let methods = methods
            .unwrap_or_default()
            .into_iter()
            .map(|(node_id, method)| {
                let method: RollupMethod =
                    crate::bindings::extract::parse_label(&method, "method")?;
                Ok((node_id, method))
            })
            .collect::<PyResult<_>>()?;
        Ok(Self {
            inner: RustRollupSpec { frequency, methods },
        })
    }

    #[doc = pydoc!("finstack_quant.statements._rollup", "RollupSpec.declared_methods")]
    #[staticmethod]
    fn declared_methods(model: PyRef<'_, PyFinancialModelSpec>, frequency: &str) -> PyResult<Self> {
        let model = &model.inner;
        let frequency: PeriodKind = frequency.parse().map_err(core_to_py)?;
        Ok(Self {
            inner: RustRollupSpec::declared_methods(model, frequency),
        })
    }
}

py_getters!(PyRollupSpec("RollupSpec", module = "finstack_quant.statements._rollup") |s| {
    frequency -> String = s.inner.frequency.to_string();
    methods -> PyResult<IndexMap<String, String>> = s
        .inner
        .methods
        .iter()
        .map(|(node_id, method)| {
            let label = crate::bindings::extract::label(method)?;
            Ok((node_id.clone(), label))
        })
        .collect();
});

serde_repr!(PyRollupSpec, "RollupSpec", field_order);

pub fn register(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyRollupSpec>()?;
    Ok(())
}
