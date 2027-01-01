use super::functions::PyRiskMeasure;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_factor::risk::{
    FactorContribution, PositionEsContribution, PositionFactorContribution,
    PositionResidualContribution, PositionRiskDecomposition, PositionVarContribution,
    ResidualContributionSource, RiskDecomposition,
};
use pyo3::prelude::*;

/// Source kind label and issuer id of a residual contribution.
fn residual_source_parts(source: &ResidualContributionSource) -> (&'static str, Option<&str>) {
    match source {
        ResidualContributionSource::FromCreditModel { issuer_id } => {
            ("from_credit_model", Some(issuer_id.as_str()))
        }
        ResidualContributionSource::Other => ("other", None),
    }
}

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "FactorContribution")]
#[pyclass(
    name = "FactorContribution",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyFactorContribution {
    pub(crate) inner: FactorContribution,
}

impl PyFactorContribution {
    fn from_inner(inner: FactorContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyFactorContribution,
    FactorContribution,
    "FactorContribution",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyFactorContribution("FactorContribution", module = "finstack_quant.models.factor.risk._contributions") |s| {
    factor_id -> String = s.inner.factor_id.as_str().to_owned();
    absolute_risk -> f64 = s.inner.absolute_risk;
    relative_risk -> Option<f64> = s.inner.relative_risk;
    marginal_risk -> Option<f64> = s.inner.marginal_risk;
});

serde_getters!(
    PyFactorContribution(
        "FactorContribution",
        module = "finstack_quant.models.factor.risk._contributions"
    ) | s
        | {
            variance_contribution = &s.inner.variance_contribution;
            variance_derivative = &s.inner.variance_derivative;
        }
);
serde_repr!(PyFactorContribution, "FactorContribution");

tabular_methods!(
    PyFactorContribution,
    "FactorContribution",
    module = "finstack_quant.models.factor.risk._contributions",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "PositionFactorContribution")]
#[pyclass(
    name = "PositionFactorContribution",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionFactorContribution {
    pub(crate) inner: PositionFactorContribution,
}

impl PyPositionFactorContribution {
    fn from_inner(inner: PositionFactorContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionFactorContribution,
    PositionFactorContribution,
    "PositionFactorContribution",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyPositionFactorContribution("PositionFactorContribution", module = "finstack_quant.models.factor.risk._contributions") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    factor_id -> String = s.inner.factor_id.as_str().to_owned();
    risk_contribution -> f64 = s.inner.risk_contribution;
});

serde_getters!(
    PyPositionFactorContribution(
        "PositionFactorContribution",
        module = "finstack_quant.models.factor.risk._contributions"
    ) | s
        | {
            variance_contribution = &s.inner.variance_contribution;
        }
);
serde_repr!(PyPositionFactorContribution, "PositionFactorContribution");

tabular_methods!(
    PyPositionFactorContribution,
    "PositionFactorContribution",
    module = "finstack_quant.models.factor.risk._contributions",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "PositionResidualContribution")]
#[pyclass(
    name = "PositionResidualContribution",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionResidualContribution {
    pub(crate) inner: PositionResidualContribution,
}

impl PyPositionResidualContribution {
    fn from_inner(inner: PositionResidualContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionResidualContribution,
    PositionResidualContribution,
    "PositionResidualContribution",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyPositionResidualContribution("PositionResidualContribution", module = "finstack_quant.models.factor.risk._contributions") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    risk_contribution -> f64 = s.inner.risk_contribution;
    residual_variance -> f64 = s.inner.residual_variance;
    source_kind -> &'static str = residual_source_parts(&s.inner.source).0;
    source_issuer_id -> Option<String> = residual_source_parts(&s.inner.source).1.map(str::to_owned);
});

serde_repr!(
    PyPositionResidualContribution,
    "PositionResidualContribution"
);

tabular_methods!(
    PyPositionResidualContribution,
    "PositionResidualContribution",
    module = "finstack_quant.models.factor.risk._contributions",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "RiskDecomposition")]
#[pyclass(
    name = "RiskDecomposition",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyRiskDecomposition {
    pub(crate) inner: RiskDecomposition,
}

impl PyRiskDecomposition {
    pub(crate) fn from_inner(inner: RiskDecomposition) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyRiskDecomposition,
    "RiskDecomposition",
    module = "finstack_quant.models.factor.risk._contributions"
);

wire_methods!(
    PyRiskDecomposition,
    RiskDecomposition,
    "RiskDecomposition",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyRiskDecomposition("RiskDecomposition", module = "finstack_quant.models.factor.risk._contributions") |s| {
    position_ids -> Vec<String> = s.inner.position_ids.clone();
    residual_variance -> f64 = s.inner.residual_variance;
    total_risk -> f64 = s.inner.total_risk;
    residual_risk -> f64 = s.inner.residual_risk;
    measure -> PyRiskMeasure = PyRiskMeasure::from_inner(s.inner.measure);
    factor_contributions -> Vec<PyFactorContribution> = s
        .inner
        .factor_contributions
        .iter()
        .cloned()
        .map(PyFactorContribution::from_inner)
        .collect();
    position_factor_contributions -> Vec<PyPositionFactorContribution> = s
        .inner
        .position_factor_contributions
        .iter()
        .cloned()
        .map(PyPositionFactorContribution::from_inner)
        .collect();
    position_residual_contributions -> Vec<PyPositionResidualContribution> = s
        .inner
        .position_residual_contributions
        .iter()
        .cloned()
        .map(PyPositionResidualContribution::from_inner)
        .collect();
});

serde_getters!(
    PyRiskDecomposition(
        "RiskDecomposition",
        module = "finstack_quant.models.factor.risk._contributions"
    ) | s
        | {
            systematic_variance = &s.inner.systematic_variance;
            basis = &s.inner.basis;
            residual_sources = &s.inner.residual_sources;
            unmodelled_risk = &s.inner.unmodelled_risk;
        }
);

serde_repr!(PyRiskDecomposition, "RiskDecomposition");

#[pymethods]
impl PyRiskDecomposition {
    #[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "RiskDecomposition.to_factor_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_factor_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_factor_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "RiskDecomposition.to_position_factor_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_factor_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_position_factor_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "RiskDecomposition.to_position_residual_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_residual_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_position_residual_table()
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyRiskDecomposition {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        self.to_factor_table()
    }
}

tabular_methods!(
    PyRiskDecomposition,
    "RiskDecomposition",
    module = "finstack_quant.models.factor.risk._contributions"
);

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "PositionVarContribution")]
#[pyclass(
    name = "PositionVarContribution",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionVarContribution {
    pub(crate) inner: PositionVarContribution,
}

impl PyPositionVarContribution {
    fn from_inner(inner: PositionVarContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionVarContribution,
    PositionVarContribution,
    "PositionVarContribution",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyPositionVarContribution("PositionVarContribution", module = "finstack_quant.models.factor.risk._contributions") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    component_var -> f64 = s.inner.component_var;
    relative_var -> Option<f64> = s.inner.relative_var;
    marginal_var -> Option<f64> = s.inner.marginal_var;
    incremental_var -> Option<f64> = s.inner.incremental_var;
});

serde_repr!(PyPositionVarContribution, "PositionVarContribution");

tabular_methods!(
    PyPositionVarContribution,
    "PositionVarContribution",
    module = "finstack_quant.models.factor.risk._contributions",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "PositionEsContribution")]
#[pyclass(
    name = "PositionEsContribution",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionEsContribution {
    pub(crate) inner: PositionEsContribution,
}

impl PyPositionEsContribution {
    fn from_inner(inner: PositionEsContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionEsContribution,
    PositionEsContribution,
    "PositionEsContribution",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyPositionEsContribution("PositionEsContribution", module = "finstack_quant.models.factor.risk._contributions") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    component_es -> f64 = s.inner.component_es;
    relative_es -> Option<f64> = s.inner.relative_es;
    marginal_es -> Option<f64> = s.inner.marginal_es;
});

serde_repr!(PyPositionEsContribution, "PositionEsContribution");

tabular_methods!(
    PyPositionEsContribution,
    "PositionEsContribution",
    module = "finstack_quant.models.factor.risk._contributions",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._contributions", "PositionRiskDecomposition")]
#[pyclass(
    name = "PositionRiskDecomposition",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionRiskDecomposition {
    pub(crate) inner: PositionRiskDecomposition,
}

impl PyPositionRiskDecomposition {
    pub(crate) fn from_inner(inner: PositionRiskDecomposition) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyPositionRiskDecomposition,
    "PositionRiskDecomposition",
    module = "finstack_quant.models.factor.risk._contributions"
);

wire_methods!(
    PyPositionRiskDecomposition,
    PositionRiskDecomposition,
    "PositionRiskDecomposition",
    module = "finstack_quant.models.factor.risk._contributions"
);

py_getters!(PyPositionRiskDecomposition("PositionRiskDecomposition", module = "finstack_quant.models.factor.risk._contributions") |s| {
    var_allocation -> PyResult<String> = crate::bindings::extract::label(&s.inner.var_allocation);
    method -> PyResult<String> = crate::bindings::extract::label(&s.inner.method);
    raw_portfolio_var -> f64 = s.inner.raw_portfolio_var;
    raw_portfolio_es -> f64 = s.inner.raw_portfolio_es;
    portfolio_var -> f64 = s.inner.portfolio_var;
    portfolio_es -> f64 = s.inner.portfolio_es;
    confidence -> f64 = s.inner.confidence;
    tail_mass -> Option<f64> = s.inner.tail_mass;
    n_positions -> usize = s.inner.n_positions;
    euler_residual -> Option<f64> = s.inner.euler_residual;
    var_contributions -> Vec<PyPositionVarContribution> = s
        .inner
        .var_contributions
        .iter()
        .cloned()
        .map(PyPositionVarContribution::from_inner)
        .collect();
    es_contributions -> Vec<PyPositionEsContribution> = s
        .inner
        .es_contributions
        .iter()
        .cloned()
        .map(PyPositionEsContribution::from_inner)
        .collect();
});

serde_repr!(PyPositionRiskDecomposition, "PositionRiskDecomposition");

tabular_methods!(
    PyPositionRiskDecomposition,
    "PositionRiskDecomposition",
    module = "finstack_quant.models.factor.risk._contributions",
    table = to_table
);
