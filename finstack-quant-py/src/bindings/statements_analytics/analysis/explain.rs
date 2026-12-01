//! Dependency tracing and formula explanation Python bindings.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::parse_period_id;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{
    DependencyTracer, DependencyTree, Explanation, ExplanationStep,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer")]
#[pyclass(
    name = "DependencyTracer",
    module = "finstack_quant.statements_analytics",
    skip_from_py_object
)]
pub(super) struct PyDependencyTracer {
    model: finstack_quant_statements::types::FinancialModelSpec,
    graph: finstack_quant_statements::evaluator::DependencyGraph,
}

impl PyDependencyTracer {
    fn tracer(&self) -> DependencyTracer<'_> {
        DependencyTracer::new(&self.model, &self.graph)
    }
}

#[pymethods]
impl PyDependencyTracer {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.__init__")]
    #[new]
    fn new(py: Python<'_>, model: PyRef<'_, PyFinancialModelSpec>) -> PyResult<Self> {
        let model = &model.inner;
        py.detach(|| {
            let graph = finstack_quant_statements::evaluator::DependencyGraph::from_model(model)?;
            Ok(Self {
                model: model.clone(),
                graph,
            })
        })
        .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.dependency_tree")]
    fn dependency_tree(&self, py: Python<'_>, node_id: &str) -> PyResult<PyDependencyTree> {
        py.detach(|| self.tracer().dependency_tree(node_id))
            .map(|inner| PyDependencyTree { inner })
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.dependency_tree_text")]
    fn dependency_tree_text(&self, py: Python<'_>, node_id: &str) -> PyResult<String> {
        py.detach(|| self.tracer().dependency_tree_text(node_id))
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.dependency_tree_detailed")]
    fn dependency_tree_detailed(
        &self,
        py: Python<'_>,
        results: PyRef<'_, PyStatementResult>,
        node_id: &str,
        period: &str,
    ) -> PyResult<String> {
        let results = &results.inner;
        let pid = parse_period_id(period)?;
        py.detach(|| {
            self.tracer()
                .dependency_tree_detailed(results, node_id, &pid)
        })
        .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.direct_dependencies")]
    fn direct_dependencies(&self, py: Python<'_>, node_id: &str) -> PyResult<Vec<String>> {
        py.detach(|| {
            self.tracer()
                .direct_dependencies(node_id)
                .map(|deps| deps.into_iter().map(String::from).collect())
        })
        .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.all_dependencies")]
    fn all_dependencies(&self, py: Python<'_>, node_id: &str) -> PyResult<Vec<String>> {
        py.detach(|| self.tracer().all_dependencies(node_id))
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTracer.dependents")]
    fn dependents(&self, py: Python<'_>, node_id: &str) -> PyResult<Vec<String>> {
        py.detach(|| {
            self.tracer()
                .dependents(node_id)
                .map(|deps| deps.into_iter().map(String::from).collect())
        })
        .map_err(statements_to_py)
    }

    fn __repr__(&self) -> String {
        format!("DependencyTracer(nodes={})", self.model.nodes.len())
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTree")]
#[pyclass(
    name = "DependencyTree",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyDependencyTree {
    pub(crate) inner: DependencyTree,
}

#[pymethods]
impl PyDependencyTree {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTree.node_id")]
    #[getter]
    fn node_id(&self) -> &str {
        &self.inner.node_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTree.formula")]
    #[getter]
    fn formula(&self) -> Option<&str> {
        self.inner.formula.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "DependencyTree.children")]
    #[getter]
    fn children(&self) -> Vec<PyDependencyTree> {
        self.inner
            .children
            .iter()
            .cloned()
            .map(|inner| PyDependencyTree { inner })
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "DependencyTree(node_id={:?}, children={})",
            self.inner.node_id,
            self.inner.children.len()
        )
    }
}

wire_methods!(
    PyDependencyTree,
    DependencyTree,
    "DependencyTree",
    module = "finstack_quant.statements_analytics._analysis.explain"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "ExplanationStep")]
#[pyclass(
    name = "ExplanationStep",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyExplanationStep {
    pub(crate) inner: ExplanationStep,
}

crate::bindings::macros::serde_repr!(PyExplanationStep, "ExplanationStep");
crate::bindings::macros::wire_methods!(
    PyExplanationStep,
    ExplanationStep,
    "ExplanationStep",
    module = "finstack_quant.statements_analytics._analysis.explain"
);

#[pymethods]
impl PyExplanationStep {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "ExplanationStep.component")]
    #[getter]
    fn component(&self) -> &str {
        &self.inner.component
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "ExplanationStep.value")]
    #[getter]
    fn value(&self) -> f64 {
        self.inner.value
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "ExplanationStep.operation")]
    #[getter]
    fn operation(&self) -> Option<&str> {
        self.inner.operation.as_deref()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation")]
#[pyclass(
    name = "Explanation",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyExplanation {
    pub(crate) inner: Explanation,
}

crate::bindings::macros::serde_repr!(PyExplanation, "Explanation", field_order);

#[pymethods]
impl PyExplanation {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.node_id")]
    #[getter]
    fn node_id(&self) -> &str {
        &self.inner.node_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.period_id")]
    #[getter]
    fn period_id(&self) -> String {
        self.inner.period_id.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.final_value")]
    #[getter]
    fn final_value(&self) -> f64 {
        self.inner.final_value
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.node_type")]
    #[getter]
    fn node_type(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.node_type)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.source")]
    #[getter]
    fn source(&self) -> Option<&'static str> {
        self.inner.source.map(|source| source.as_str())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.forecast")]
    #[getter]
    fn forecast<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .forecast
            .as_ref()
            .map(|forecast| serde_to_py(py, forecast))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.formula_text")]
    #[getter]
    fn formula_text(&self) -> Option<&str> {
        self.inner.formula_text.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.breakdown")]
    #[getter]
    fn breakdown(&self) -> Vec<PyExplanationStep> {
        self.inner
            .breakdown
            .iter()
            .cloned()
            .map(|inner| PyExplanationStep { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "Explanation.to_text")]
    fn to_text(&self) -> String {
        self.inner.to_text()
    }
}

wire_methods!(
    PyExplanation,
    Explanation,
    "Explanation",
    module = "finstack_quant.statements_analytics._analysis.explain"
);

impl PyExplanation {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table())
    }
}

tabular_methods!(
    PyExplanation,
    "Explanation",
    module = "finstack_quant.statements_analytics._analysis.explain"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.explain", "explain_formula")]
#[pyfunction]
pub(super) fn explain_formula(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    results: PyRef<'_, PyStatementResult>,
    node_id: &str,
    period: &str,
) -> PyResult<PyExplanation> {
    let model = &model.inner;
    let results = &results.inner;
    let pid = parse_period_id(period)?;

    let inner = py
        .detach(|| {
            finstack_quant_statements_analytics::analysis::explain_formula(
                model, results, node_id, &pid,
            )
        })
        .map_err(statements_to_py)?;
    Ok(PyExplanation { inner })
}
