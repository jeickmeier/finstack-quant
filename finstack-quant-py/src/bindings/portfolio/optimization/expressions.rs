use pyo3::prelude::*;

use pyo3::types::PyType;

use finstack_quant_portfolio::optimization::{
    Constraint, Inequality, MetricExpr, Objective, PerPositionMetric, PositionFilter,
};
use finstack_quant_portfolio::types::{AttributeTest, AttributeValue, ComparisonOp, PositionId};
use finstack_quant_valuations::metrics::MetricId;

use crate::errors::portfolio_to_py;

use super::enums::PyInequality;

fn parse_metric_id(id: &str) -> PyResult<MetricId> {
    // `FromStr::from_str` never fails for `MetricId` — unknown names silently
    // become custom metrics, which the optimizer resolves to all-zero
    // objective coefficients while still reporting `Optimal`. API boundaries
    // therefore parse strictly; genuine custom measures go through
    // `PerPositionMetric.custom_key`.
    MetricId::parse_strict(id).map_err(crate::errors::core_to_py)
}

fn parse_attribute_value(text: Option<String>, number: Option<f64>) -> PyResult<AttributeValue> {
    match (text, number) {
        (Some(t), None) => Ok(AttributeValue::Text(t)),
        (None, Some(n)) => Ok(AttributeValue::Number(n)),
        (Some(_), Some(_)) => Err(crate::errors::value_error(
            "AttributeTest accepts either text= or number=, not both",
        )),
        (None, None) => Err(crate::errors::value_error(
            "AttributeTest requires text= or number=",
        )),
    }
}

fn parse_comparison_op(op: &str) -> PyResult<ComparisonOp> {
    op.parse().map_err(portfolio_to_py)
}

/// Accept an ``Inequality`` object or one of its string spellings
/// (``"le"``/``"<="``, ``"ge"``/``">="``, ``"eq"``/``"=="``).
fn extract_inequality(op: &Bound<'_, PyAny>) -> PyResult<Inequality> {
    if let Ok(typed) = op.cast::<PyInequality>() {
        return Ok(typed.borrow().inner);
    }
    let text: String = op.extract().map_err(|_| {
        crate::errors::type_error(
            "expected an Inequality or one of 'le', '<=', 'ge', '>=', 'eq', '=='",
        )
    })?;
    text.parse().map_err(portfolio_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric")]
#[pyclass(
    name = "PerPositionMetric",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPerPositionMetric {
    pub(crate) inner: PerPositionMetric,
}

impl PyPerPositionMetric {
    pub(crate) fn from_inner(inner: PerPositionMetric) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPerPositionMetric {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.metric")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, metric_id)")]
    fn metric(_cls: &Bound<'_, PyType>, metric_id: &str) -> PyResult<Self> {
        Ok(Self::from_inner(PerPositionMetric::Metric(
            parse_metric_id(metric_id)?,
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.custom_key")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, key)")]
    fn custom_key(_cls: &Bound<'_, PyType>, key: &str) -> Self {
        Self::from_inner(PerPositionMetric::CustomKey(key.to_owned()))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.pv_base")]
    #[classmethod]
    fn pv_base(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(PerPositionMetric::PvBase)
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.attribute")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, key)")]
    fn attribute(_cls: &Bound<'_, PyType>, key: &str) -> Self {
        Self::from_inner(PerPositionMetric::Attribute(key.to_owned()))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.attribute_indicator")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, key, op, text=None, number=None)")]
    #[pyo3(signature = (key, op, text=None, number=None))]
    fn attribute_indicator(
        _cls: &Bound<'_, PyType>,
        key: &str,
        op: &str,
        text: Option<String>,
        number: Option<f64>,
    ) -> PyResult<Self> {
        let test = AttributeTest::new(
            key.to_owned(),
            parse_comparison_op(op)?,
            parse_attribute_value(text, number)?,
        );
        Ok(Self::from_inner(PerPositionMetric::AttributeIndicator(
            test,
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.constant")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, value)")]
    fn constant(_cls: &Bound<'_, PyType>, value: f64) -> Self {
        Self::from_inner(PerPositionMetric::Constant(value))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PerPositionMetric.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::tag(&self.inner)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!("PerPositionMetric.{}(...)", self.kind()?))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter")]
#[pyclass(
    name = "PositionFilter",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionFilter {
    pub(crate) inner: PositionFilter,
}

impl PyPositionFilter {
    pub(crate) fn from_inner(inner: PositionFilter) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPositionFilter {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.all")]
    #[classmethod]
    fn all(_cls: &Bound<'_, PyType>) -> Self {
        Self::from_inner(PositionFilter::All)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.by_entity_id")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, entity_id)")]
    fn by_entity_id(_cls: &Bound<'_, PyType>, entity_id: &str) -> Self {
        Self::from_inner(PositionFilter::ByEntityId(entity_id.into()))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.by_attribute")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, key, op, text=None, number=None)")]
    #[pyo3(signature = (key, op, text=None, number=None))]
    fn by_attribute(
        _cls: &Bound<'_, PyType>,
        key: &str,
        op: &str,
        text: Option<String>,
        number: Option<f64>,
    ) -> PyResult<Self> {
        let test = AttributeTest::new(
            key.to_owned(),
            parse_comparison_op(op)?,
            parse_attribute_value(text, number)?,
        );
        Ok(Self::from_inner(PositionFilter::ByAttribute(test)))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.by_position_ids")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, position_ids)")]
    fn by_position_ids(_cls: &Bound<'_, PyType>, position_ids: Vec<String>) -> Self {
        let ids = position_ids.into_iter().map(PositionId::new).collect();
        Self::from_inner(PositionFilter::ByPositionIds(ids))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.not_")]
    #[classmethod]
    #[pyo3(name = "not_", text_signature = "($cls, inner)")]
    fn not_(_cls: &Bound<'_, PyType>, inner: PyPositionFilter) -> Self {
        Self::from_inner(PositionFilter::Not(Box::new(inner.inner)))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.and_")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, filters)")]
    fn and_(_cls: &Bound<'_, PyType>, filters: Vec<PyPositionFilter>) -> Self {
        Self::from_inner(PositionFilter::And(
            filters.into_iter().map(|f| f.inner).collect(),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.or_")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, filters)")]
    fn or_(_cls: &Bound<'_, PyType>, filters: Vec<PyPositionFilter>) -> Self {
        Self::from_inner(PositionFilter::Or(
            filters.into_iter().map(|f| f.inner).collect(),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "PositionFilter.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::tag(&self.inner)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!("PositionFilter.{}(...)", self.kind()?))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "MetricExpr")]
#[pyclass(
    name = "MetricExpr",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyMetricExpr {
    pub(crate) inner: MetricExpr,
}

impl PyMetricExpr {
    pub(crate) fn from_inner(inner: MetricExpr) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyMetricExpr {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "MetricExpr.weighted_sum")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, metric, filter=None)")]
    #[pyo3(signature = (metric, filter=None))]
    fn weighted_sum(
        _cls: &Bound<'_, PyType>,
        metric: PyPerPositionMetric,
        filter: Option<PyPositionFilter>,
    ) -> Self {
        Self::from_inner(MetricExpr::WeightedSum {
            metric: metric.inner,
            filter: filter.map(|f| f.inner),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "MetricExpr.value_weighted_average")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, metric, filter=None)")]
    #[pyo3(signature = (metric, filter=None))]
    fn value_weighted_average(
        _cls: &Bound<'_, PyType>,
        metric: PyPerPositionMetric,
        filter: Option<PyPositionFilter>,
    ) -> Self {
        Self::from_inner(MetricExpr::ValueWeightedAverage {
            metric: metric.inner,
            filter: filter.map(|f| f.inner),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "MetricExpr.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::tag(&self.inner)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!("MetricExpr.{}(...)", self.kind()?))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Objective")]
#[pyclass(
    name = "Objective",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyObjective {
    pub(crate) inner: Objective,
}

impl PyObjective {
    pub(crate) fn from_inner(inner: Objective) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyObjective {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Objective.maximize")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, expr)")]
    fn maximize(_cls: &Bound<'_, PyType>, expr: PyMetricExpr) -> Self {
        Self::from_inner(Objective::Maximize(expr.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Objective.minimize")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, expr)")]
    fn minimize(_cls: &Bound<'_, PyType>, expr: PyMetricExpr) -> Self {
        Self::from_inner(Objective::Minimize(expr.inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Objective.direction")]
    #[getter]
    fn direction(&self) -> PyResult<String> {
        crate::bindings::extract::tag(&self.inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Objective.expr")]
    #[getter]
    fn expr(&self) -> PyMetricExpr {
        match &self.inner {
            Objective::Maximize(e) | Objective::Minimize(e) => PyMetricExpr::from_inner(e.clone()),
        }
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!("Objective.{}(...)", self.direction()?))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint")]
#[pyclass(
    name = "Constraint",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyConstraint {
    pub(crate) inner: Constraint,
}

impl PyConstraint {
    pub(crate) fn from_inner(inner: Constraint) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyConstraint {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.metric_bound")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, metric, op, rhs, label=None)")]
    #[pyo3(signature = (metric, op, rhs, label=None))]
    fn metric_bound(
        _cls: &Bound<'_, PyType>,
        metric: PyMetricExpr,
        op: &Bound<'_, PyAny>,
        rhs: f64,
        label: Option<String>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(Constraint::MetricBound {
            label,
            metric: metric.inner,
            op: extract_inequality(op)?,
            rhs,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.weight_bounds")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, filter, min, max, label=None)")]
    #[pyo3(signature = (filter, min, max, label=None))]
    fn weight_bounds(
        _cls: &Bound<'_, PyType>,
        filter: PyPositionFilter,
        min: f64,
        max: f64,
        label: Option<String>,
    ) -> Self {
        Self::from_inner(Constraint::WeightBounds {
            label,
            filter: filter.inner,
            min,
            max,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.max_turnover")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, max_turnover, label=None)")]
    #[pyo3(signature = (max_turnover, label=None))]
    fn max_turnover(_cls: &Bound<'_, PyType>, max_turnover: f64, label: Option<String>) -> Self {
        Self::from_inner(Constraint::MaxTurnover {
            label,
            max_turnover,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.budget")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, rhs)")]
    fn budget(_cls: &Bound<'_, PyType>, rhs: f64) -> Self {
        Self::from_inner(Constraint::Budget { rhs })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.exposure_limit")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, key, value, max_share, label=None)")]
    #[pyo3(signature = (key, value, max_share, label=None))]
    fn exposure_limit(
        _cls: &Bound<'_, PyType>,
        key: &str,
        value: &str,
        max_share: f64,
        label: Option<String>,
    ) -> PyResult<Self> {
        let mut c = Constraint::exposure_limit(key, value, max_share).map_err(portfolio_to_py)?;
        if let Some(lbl) = label {
            c = c.with_label(lbl);
        }
        Ok(Self::from_inner(c))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.exposure_minimum")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, key, value, min_share, label=None)")]
    #[pyo3(signature = (key, value, min_share, label=None))]
    fn exposure_minimum(
        _cls: &Bound<'_, PyType>,
        key: &str,
        value: &str,
        min_share: f64,
        label: Option<String>,
    ) -> PyResult<Self> {
        let mut c = Constraint::exposure_minimum(key, value, min_share).map_err(portfolio_to_py)?;
        if let Some(lbl) = label {
            c = c.with_label(lbl);
        }
        Ok(Self::from_inner(c))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.with_label")]
    #[pyo3(text_signature = "($self, label)")]
    fn with_label(&self, label: String) -> Self {
        Self::from_inner(self.inner.clone().with_label(label))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::tag(&self.inner)
    }

    fn __repr__(&self) -> PyResult<String> {
        let kind = self.kind()?;
        Ok(match self.inner.label() {
            Some(lbl) => format!("Constraint.{kind}(label={lbl:?})"),
            None => format!("Constraint.{kind}(...)"),
        })
    }
}

crate::bindings::macros::wire_methods!(
    PyPerPositionMetric,
    PerPositionMetric,
    "PerPositionMetric",
    module = "finstack_quant.portfolio._optimization.expressions"
);

crate::bindings::macros::wire_methods!(
    PyPositionFilter,
    PositionFilter,
    "PositionFilter",
    module = "finstack_quant.portfolio._optimization.expressions"
);

crate::bindings::macros::wire_methods!(
    PyMetricExpr,
    MetricExpr,
    "MetricExpr",
    module = "finstack_quant.portfolio._optimization.expressions"
);

crate::bindings::macros::wire_methods!(
    PyObjective,
    Objective,
    "Objective",
    module = "finstack_quant.portfolio._optimization.expressions"
);

crate::bindings::macros::wire_methods!(
    PyConstraint,
    Constraint,
    "Constraint",
    module = "finstack_quant.portfolio._optimization.expressions"
);

crate::bindings::macros::py_getters!(PyConstraint |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.expressions", "Constraint.label")]
    label -> Option<String> = item.inner.label().map(str::to_owned);
});
