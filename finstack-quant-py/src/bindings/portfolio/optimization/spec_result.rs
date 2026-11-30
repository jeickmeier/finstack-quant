use indexmap::{IndexMap, IndexSet};
use pyo3::prelude::*;

use pyo3::types::{PyDict, PyType};

use finstack_quant_portfolio::optimization::{
    CandidatePosition, PortfolioOptimizationResult, PortfolioOptimizationSpec, TradeUniverse,
};
use finstack_quant_portfolio::types::PositionId;

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;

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
}

wire_methods!(
    PyCandidatePosition,
    CandidatePosition,
    "CandidatePosition",
    module = "finstack_quant.portfolio._optimization.spec_result"
);
py_getters!(PyCandidatePosition("CandidatePosition", module = "finstack_quant.portfolio._optimization.spec_result") |s| {
    id -> String = s.inner.id.as_str().to_owned();
    entity_id -> String = s.inner.entity_id.as_str().to_owned();
    max_weight -> f64 = s.inner.max_weight;
    min_weight -> f64 = s.inner.min_weight;
    instrument_id -> String = s.inner.instrument.id().to_owned();
});
serde_getters!(
    PyCandidatePosition(
        "CandidatePosition",
        module = "finstack_quant.portfolio._optimization.spec_result"
    ) | s
        | {
            attributes = &s.inner.attributes;
        }
);
serde_repr!(PyCandidatePosition, "CandidatePosition");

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
}

wire_methods!(
    PyTradeUniverse,
    TradeUniverse,
    "TradeUniverse",
    module = "finstack_quant.portfolio._optimization.spec_result"
);
py_getters!(PyTradeUniverse("TradeUniverse", module = "finstack_quant.portfolio._optimization.spec_result") |s| {
    tradeable_filter -> PyPositionFilter = PyPositionFilter::from_inner(s.inner.tradeable_filter.clone());
    held_filter -> Option<PyPositionFilter> = s.inner.held_filter.clone().map(PyPositionFilter::from_inner);
    candidates -> Vec<PyCandidatePosition> = s
        .inner
        .candidates
        .iter()
        .cloned()
        .map(PyCandidatePosition::from_inner)
        .collect();
    allow_short_candidates -> bool = s.inner.allow_short_candidates;
});
serde_repr!(PyTradeUniverse, "TradeUniverse");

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
}

wire_methods!(
    PyPortfolioOptimizationSpec,
    PortfolioOptimizationSpec,
    "PortfolioOptimizationSpec",
    module = "finstack_quant.portfolio._optimization.spec_result"
);
py_getters!(PyPortfolioOptimizationSpec("PortfolioOptimizationSpec", module = "finstack_quant.portfolio._optimization.spec_result") |s| {
    objective -> PyObjective = PyObjective::from_inner(s.inner.objective.clone());
    constraints -> Vec<PyConstraint> = s
        .inner
        .constraints
        .iter()
        .cloned()
        .map(PyConstraint::from_inner)
        .collect();
    weighting -> PyWeightingScheme = PyWeightingScheme {
        inner: s.inner.weighting,
    };
    missing_metric_policy -> PyMissingMetricPolicy = PyMissingMetricPolicy {
        inner: s.inner.missing_metric_policy,
    };
    trade_universe -> Option<PyTradeUniverse> = s
        .inner
        .trade_universe
        .clone()
        .map(PyTradeUniverse::from_inner);
    label -> Option<String> = s.inner.label.clone();
});
serde_getters!(
    PyPortfolioOptimizationSpec(
        "PortfolioOptimizationSpec",
        module = "finstack_quant.portfolio._optimization.spec_result"
    ) | s
        | {
            portfolio_spec = &s.inner.portfolio;
        }
);
serde_repr!(PyPortfolioOptimizationSpec, "PortfolioOptimizationSpec");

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
        PyArrowTable::from_envelope(&self.inner.to_trade_table().map_err(core_to_py)?)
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
}

wire_methods!(
    PyPortfolioOptimizationResult,
    PortfolioOptimizationResult,
    "PortfolioOptimizationResult",
    module = "finstack_quant.portfolio._optimization.spec_result"
);
py_getters!(PyPortfolioOptimizationResult("PortfolioOptimizationResult", module = "finstack_quant.portfolio._optimization.spec_result") |s| {
    status -> PyOptimizationStatus = PyOptimizationStatus::from_inner(s.inner.status.clone());
    current_weights -> IndexMap<String, f64> = s
        .inner
        .current_weights
        .iter()
        .map(|(k, v)| (k.as_str().to_owned(), *v))
        .collect();
    optimal_weights -> IndexMap<String, f64> = s
        .inner
        .optimal_weights
        .iter()
        .map(|(k, v)| (k.as_str().to_owned(), *v))
        .collect();
    weight_deltas -> IndexMap<String, f64> = s
        .inner
        .weight_deltas
        .iter()
        .map(|(k, v)| (k.as_str().to_owned(), *v))
        .collect();
    implied_quantities -> IndexMap<String, f64> = s
        .inner
        .implied_quantities
        .iter()
        .map(|(k, v)| (k.as_str().to_owned(), *v))
        .collect();
    constraint_slacks -> IndexMap<String, f64> = s
        .inner
        .constraint_slacks
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    is_feasible -> bool = s.inner.is_feasible();
    objective_value -> f64 = s.inner.objective_value;
    turnover -> f64 = s.inner.turnover;
});
serde_getters!(
    PyPortfolioOptimizationResult(
        "PortfolioOptimizationResult",
        module = "finstack_quant.portfolio._optimization.spec_result"
    ) | s
        | {
            meta = &s.inner.meta;
        }
);
serde_repr!(PyPortfolioOptimizationResult, "PortfolioOptimizationResult");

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
