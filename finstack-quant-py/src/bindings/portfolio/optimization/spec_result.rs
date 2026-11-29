use indexmap::{IndexMap, IndexSet};
use pyo3::prelude::*;

use pyo3::types::{PyDict, PyType};

use finstack_quant_portfolio::optimization::{
    CandidatePosition, PortfolioOptimizationResult, PortfolioOptimizationSpec, TradeUniverse,
};
use finstack_quant_portfolio::types::PositionId;

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::{TableBuilder, serde_rows_to_arrow_table};

use super::enums::{PyMissingMetricPolicy, PyWeightingScheme};
use super::expressions::{PyConstraint, PyObjective, PyPositionFilter};
use super::status_trade::{PyOptimizationStatus, PyTradeSpec};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition")]
#[pyclass(
    name = "CandidatePosition",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyCandidatePosition {
    pub(crate) inner: CandidatePosition,
}

impl PyCandidatePosition {
    pub(crate) fn from_inner(inner: CandidatePosition) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCandidatePosition {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.__init__")]
    #[new]
    #[pyo3(
        signature = (id, entity_id, instrument, unit=None, max_weight=CandidatePosition::DEFAULT_MAX_WEIGHT, min_weight=CandidatePosition::DEFAULT_MIN_WEIGHT, attributes=None),
        text_signature = "(id, entity_id, instrument, unit=None, max_weight=1.0, min_weight=0.0, attributes=None)"
    )]
    fn new(
        id: &str,
        entity_id: &str,
        instrument: &Bound<'_, PyAny>,
        unit: Option<&Bound<'_, PyAny>>,
        max_weight: f64,
        min_weight: f64,
        attributes: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let py = instrument.py();
        let boxed = crate::bindings::extract::extract_boxed_instrument(instrument)?;
        let unit = crate::bindings::portfolio::container::extract_position_unit(py, unit)?;
        let mut inner = CandidatePosition::new(id, entity_id, std::sync::Arc::from(boxed), unit)
            .with_max_weight(max_weight)
            .with_min_weight(min_weight);
        if let Some(attributes) = attributes {
            inner.attributes =
                crate::bindings::module_utils::py_to_serde(py, attributes.as_any(), "attributes")?;
        }
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.attributes")]
    #[getter]
    fn attributes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.attributes)
    }

    fn __repr__(&self) -> String {
        format!(
            "CandidatePosition(id={:?}, entity_id={:?}, instrument_id={:?})",
            self.inner.id.as_str(),
            self.inner.entity_id.as_str(),
            self.inner.instrument.id(),
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse")]
#[pyclass(
    name = "TradeUniverse",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyTradeUniverse {
    pub(crate) inner: TradeUniverse,
}

impl PyTradeUniverse {
    pub(crate) fn from_inner(inner: TradeUniverse) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTradeUniverse {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.all_positions")]
    #[classmethod]
    fn all_positions(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(TradeUniverse::default())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.filtered")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, filter)")]
    fn filtered(_cls: &Bound<'_, PyType>, filter: PyPositionFilter) -> Self {
        Self::from_inner(TradeUniverse::filtered(filter.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.with_candidate")]
    #[pyo3(text_signature = "($self, candidate)")]
    fn with_candidate(&self, candidate: PyCandidatePosition) -> Self {
        Self::from_inner(self.inner.clone().with_candidate(candidate.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.allow_shorting_candidates")]
    #[pyo3(text_signature = "($self)")]
    fn allow_shorting_candidates(&self) -> Self {
        Self::from_inner(self.inner.clone().allow_shorting_candidates())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.tradeable_filter")]
    #[getter]
    fn tradeable_filter(&self) -> PyPositionFilter {
        PyPositionFilter::from_inner(self.inner.tradeable_filter.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.held_filter")]
    #[getter]
    fn held_filter(&self) -> Option<PyPositionFilter> {
        self.inner
            .held_filter
            .clone()
            .map(PyPositionFilter::from_inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.candidates")]
    #[getter]
    fn candidates(&self) -> Vec<PyCandidatePosition> {
        self.inner
            .candidates
            .iter()
            .cloned()
            .map(PyCandidatePosition::from_inner)
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "TradeUniverse(candidates={}, allow_short_candidates={})",
            self.inner.candidates.len(),
            if self.inner.allow_short_candidates {
                "True"
            } else {
                "False"
            },
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec")]
#[pyclass(
    name = "PortfolioOptimizationSpec",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPortfolioOptimizationSpec {
    pub(crate) inner: PortfolioOptimizationSpec,
}

impl PyPortfolioOptimizationSpec {
    pub(crate) fn from_inner(inner: PortfolioOptimizationSpec) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPortfolioOptimizationSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.__init__")]
    #[new]
    fn new(
        portfolio: PyRef<'_, crate::bindings::portfolio::container::PyPortfolio>,
        objective: PyObjective,
    ) -> Self {
        Self::from_inner(PortfolioOptimizationSpec::new(
            portfolio.inner.to_spec(),
            objective.inner,
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.with_trade_universe")]
    #[pyo3(text_signature = "($self, universe)")]
    fn with_trade_universe(&self, universe: PyTradeUniverse) -> Self {
        Self::from_inner(self.inner.clone().with_trade_universe(universe.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.with_constraint")]
    #[pyo3(text_signature = "($self, constraint)")]
    fn with_constraint(&self, constraint: PyConstraint) -> Self {
        Self::from_inner(self.inner.clone().with_constraint(constraint.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.with_objective")]
    #[pyo3(text_signature = "($self, objective)")]
    fn with_objective(&self, objective: PyObjective) -> Self {
        Self::from_inner(self.inner.clone().with_objective(objective.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.with_weighting")]
    #[pyo3(text_signature = "($self, weighting)")]
    fn with_weighting(&self, weighting: PyWeightingScheme) -> Self {
        Self::from_inner(self.inner.clone().with_weighting(weighting.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.with_missing_metric_policy")]
    #[pyo3(text_signature = "($self, policy)")]
    fn with_missing_metric_policy(&self, policy: PyMissingMetricPolicy) -> Self {
        Self::from_inner(self.inner.clone().with_missing_metric_policy(policy.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.with_label")]
    #[pyo3(text_signature = "($self, label)")]
    fn with_label(&self, label: String) -> Self {
        Self::from_inner(self.inner.clone().with_label(label))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.objective")]
    #[getter]
    fn objective(&self) -> PyObjective {
        PyObjective::from_inner(self.inner.objective.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.constraints")]
    #[getter]
    fn constraints(&self) -> Vec<PyConstraint> {
        self.inner
            .constraints
            .iter()
            .cloned()
            .map(PyConstraint::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.weighting")]
    #[getter]
    fn weighting(&self) -> PyWeightingScheme {
        PyWeightingScheme {
            inner: self.inner.weighting,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.missing_metric_policy")]
    #[getter]
    fn missing_metric_policy(&self) -> PyMissingMetricPolicy {
        PyMissingMetricPolicy {
            inner: self.inner.missing_metric_policy,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.trade_universe")]
    #[getter]
    fn trade_universe(&self) -> Option<PyTradeUniverse> {
        self.inner
            .trade_universe
            .clone()
            .map(PyTradeUniverse::from_inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.portfolio_spec")]
    #[getter]
    fn portfolio_spec<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.portfolio)
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioOptimizationSpec(constraints={}, label={:?})",
            self.inner.constraints.len(),
            self.inner.label,
        )
    }
}

/// Column schema for the trade-list DataFrame, in `TradeSpec` field order.
///
/// Pinned so a solution with no trades still yields a frame carrying every
/// documented column instead of a schema-less empty frame.
const TRADE_COLUMNS: &[(&str, &str)] = &[
    ("position_id", "str"),
    ("instrument_id", "str"),
    ("trade_type", "str"),
    ("current_quantity", "float64"),
    ("target_quantity", "float64"),
    ("delta_quantity", "float64"),
    ("direction", "str"),
    ("current_weight", "float64"),
    ("target_weight", "float64"),
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult")]
#[pyclass(
    name = "PortfolioOptimizationResult",
    module = "finstack_quant.portfolio",
    frozen
)]
pub(super) struct PyPortfolioOptimizationResult {
    pub(crate) inner: PortfolioOptimizationResult,
}

impl PyPortfolioOptimizationResult {
    pub(crate) fn from_inner(inner: PortfolioOptimizationResult) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPortfolioOptimizationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.meta)
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.status")]
    #[getter]
    fn status(&self) -> PyOptimizationStatus {
        PyOptimizationStatus::from_inner(self.inner.status.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.current_weights")]
    #[getter]
    fn current_weights(&self) -> IndexMap<String, f64> {
        self.inner
            .current_weights
            .iter()
            .map(|(k, v)| (k.as_str().to_owned(), *v))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.optimal_weights")]
    #[getter]
    fn optimal_weights(&self) -> IndexMap<String, f64> {
        self.inner
            .optimal_weights
            .iter()
            .map(|(k, v)| (k.as_str().to_owned(), *v))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.weight_deltas")]
    #[getter]
    fn weight_deltas(&self) -> IndexMap<String, f64> {
        self.inner
            .weight_deltas
            .iter()
            .map(|(k, v)| (k.as_str().to_owned(), *v))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.implied_quantities")]
    #[getter]
    fn implied_quantities(&self) -> IndexMap<String, f64> {
        self.inner
            .implied_quantities
            .iter()
            .map(|(k, v)| (k.as_str().to_owned(), *v))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.constraint_slacks")]
    #[getter]
    fn constraint_slacks(&self) -> IndexMap<String, f64> {
        self.inner
            .constraint_slacks
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.to_trade_list")]
    #[pyo3(text_signature = "($self)")]
    fn to_trade_list(&self) -> Vec<PyTradeSpec> {
        self.inner
            .trades
            .iter()
            .cloned()
            .map(PyTradeSpec::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.new_position_trades")]
    #[pyo3(text_signature = "($self)")]
    fn new_position_trades(&self) -> Vec<PyTradeSpec> {
        self.inner
            .new_position_trades()
            .into_iter()
            .map(PyTradeSpec::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.to_trade_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_trade_table(&self) -> PyResult<PyArrowTable> {
        let trades = self.inner.trades.clone();
        serde_rows_to_arrow_table(&trades, TRADE_COLUMNS)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.binding_constraints")]
    #[pyo3(text_signature = "($self)")]
    fn binding_constraints(&self) -> Vec<(String, f64)> {
        self.inner
            .binding_constraints()
            .into_iter()
            .map(|(name, slack)| (name.to_owned(), slack))
            .collect()
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "PortfolioOptimizationResult(status={:?}, objective_value={}, turnover={})",
            crate::bindings::extract::tag(&self.inner.status)?,
            self.inner.objective_value,
            self.inner.turnover,
        ))
    }
}

impl PyPortfolioOptimizationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let mut positions: IndexSet<&PositionId> = IndexSet::new();
        for map in [
            &self.inner.current_weights,
            &self.inner.optimal_weights,
            &self.inner.weight_deltas,
            &self.inner.implied_quantities,
        ] {
            positions.extend(map.keys());
        }
        let column = |source: &indexmap::IndexMap<PositionId, f64>| -> Vec<Option<f64>> {
            positions
                .iter()
                .map(|id| source.get(*id).copied())
                .collect()
        };
        let position_ids: Vec<String> = positions.iter().map(|id| id.as_str().to_owned()).collect();
        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .nullable_f64("current_weight", column(&self.inner.current_weights))?
            .nullable_f64("optimal_weight", column(&self.inner.optimal_weights))?
            .nullable_f64("weight_delta", column(&self.inner.weight_deltas))?
            .nullable_f64("implied_quantity", column(&self.inner.implied_quantities))?
            .build()
    }
}

tabular_methods!(
    PyPortfolioOptimizationResult,
    "PortfolioOptimizationResult",
    module = "finstack_quant.portfolio._optimization.spec_result",
    index = "position_id"
);

crate::bindings::macros::wire_methods!(
    PyCandidatePosition,
    CandidatePosition,
    "CandidatePosition",
    module = "finstack_quant.portfolio._optimization.spec_result"
);

crate::bindings::macros::wire_methods!(
    PyTradeUniverse,
    TradeUniverse,
    "TradeUniverse",
    module = "finstack_quant.portfolio._optimization.spec_result"
);

crate::bindings::macros::wire_methods!(
    PyPortfolioOptimizationSpec,
    PortfolioOptimizationSpec,
    "PortfolioOptimizationSpec",
    module = "finstack_quant.portfolio._optimization.spec_result"
);

crate::bindings::macros::wire_methods!(
    PyPortfolioOptimizationResult,
    PortfolioOptimizationResult,
    "PortfolioOptimizationResult",
    module = "finstack_quant.portfolio._optimization.spec_result"
);

crate::bindings::macros::py_getters!(PyCandidatePosition |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.id")]
    id -> String = item.inner.id.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.entity_id")]
    entity_id -> String = item.inner.entity_id.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.max_weight")]
    max_weight -> f64 = item.inner.max_weight;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.min_weight")]
    min_weight -> f64 = item.inner.min_weight;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "CandidatePosition.instrument_id")]
    instrument_id -> String = item.inner.instrument.id().to_owned();
});

crate::bindings::macros::py_getters!(PyTradeUniverse |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "TradeUniverse.allow_short_candidates")]
    allow_short_candidates -> bool = item.inner.allow_short_candidates;
});

crate::bindings::macros::py_getters!(PyPortfolioOptimizationSpec |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationSpec.label")]
    label -> Option<String> = item.inner.label.clone();
});

crate::bindings::macros::py_getters!(PyPortfolioOptimizationResult |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.is_feasible")]
    is_feasible -> bool = item.inner.is_feasible();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.objective_value")]
    objective_value -> f64 = item.inner.objective_value;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.spec_result", "PortfolioOptimizationResult.turnover")]
    turnover -> f64 = item.inner.turnover;
});
