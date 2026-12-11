//! Typed covenant definition wrappers: `CovenantType`, `CovenantConsequence`,
//! `SpringingCondition`, `Covenant`, `ThresholdSchedule`, `CovenantWaiver` and
//! `CovenantSpec`.
//!
//! Every wrapper is a frozen value object: fluent `with_*` setters return a
//! modified copy, mirroring the consuming Rust builders.

use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::date_utils::{
    date_to_py, dated_values_from_py, dated_values_to_py, py_to_date,
};
use crate::bindings::extract::{label, parse_label, tag};
use crate::bindings::macros::{py_getters, py_py_getters, serde_repr, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_covenants::{
    Covenant, CovenantConsequence, CovenantScope, CovenantSpec, CovenantType, CovenantWaiver,
    SpringingCondition, ThresholdSchedule, ThresholdTest,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType")]
#[pyclass(
    name = "CovenantType",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantType {
    pub(crate) inner: CovenantType,
}

impl PyCovenantType {
    pub(crate) fn from_inner(inner: CovenantType) -> Self {
        Self { inner }
    }
}

macro_rules! threshold_covenant_ctors {
    ($( $fn_name:ident => $variant:ident ),+ $(,)?) => {
        #[pymethods]
        impl PyCovenantType {
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.covenants._spec",
                    concat!("CovenantType.", stringify!($fn_name))
                )]
                #[staticmethod]
                #[pyo3(text_signature = "(threshold)")]
                fn $fn_name(threshold: f64) -> Self {
                    Self::from_inner(CovenantType::$variant { threshold })
                }
            )+
        }
    };
}

threshold_covenant_ctors! {
    max_debt_to_ebitda => MaxDebtToEbitda,
    min_interest_coverage => MinInterestCoverage,
    min_fixed_charge_coverage => MinFixedChargeCoverage,
    max_total_leverage => MaxTotalLeverage,
    max_senior_leverage => MaxSeniorLeverage,
    min_asset_coverage => MinAssetCoverage,
    min_dscr => MinDscr,
    max_net_debt_to_ebitda => MaxNetDebtToEbitda,
    max_capex => MaxCapex,
    min_liquidity => MinLiquidity,
    max_ltv => MaxLtv,
    min_debt_yield => MinDebtYield,
}

wire_methods!(
    PyCovenantType,
    CovenantType,
    "CovenantType",
    module = "finstack_quant.covenants._spec"
);
py_getters!(PyCovenantType("CovenantType", module = "finstack_quant.covenants._spec") |s| {
    covenant_id -> &'static str = s.inner.covenant_id();
    threshold -> Option<f64> = s.inner.get_threshold();
    bound_kind -> PyResult<Option<String>> = s.inner.bound_kind().as_ref().map(label).transpose();
    description -> String = s.inner.to_string();
});
serde_repr!(PyCovenantType, "CovenantType", variant);

#[pymethods]
impl PyCovenantType {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.negative")]
    #[staticmethod]
    #[pyo3(text_signature = "(restriction)")]
    fn negative(restriction: String) -> Self {
        Self::from_inner(CovenantType::Negative { restriction })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.affirmative")]
    #[staticmethod]
    #[pyo3(text_signature = "(requirement)")]
    fn affirmative(requirement: String) -> Self {
        Self::from_inner(CovenantType::Affirmative { requirement })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.custom")]
    #[staticmethod]
    #[pyo3(text_signature = "(metric, test, value)")]
    fn custom(metric: String, test: &str, value: f64) -> PyResult<Self> {
        Ok(Self::from_inner(CovenantType::Custom {
            metric,
            test: ThresholdTest::new(test, value).map_err(core_to_py)?,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.basket")]
    #[staticmethod]
    #[pyo3(text_signature = "(name, limit)")]
    fn basket(name: String, limit: f64) -> Self {
        Self::from_inner(CovenantType::Basket { name, limit })
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence")]
#[pyclass(
    name = "CovenantConsequence",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantConsequence {
    pub(crate) inner: CovenantConsequence,
}

impl PyCovenantConsequence {
    pub(crate) fn from_inner(inner: CovenantConsequence) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantConsequence,
    CovenantConsequence,
    "CovenantConsequence",
    module = "finstack_quant.covenants._spec"
);
py_getters!(PyCovenantConsequence("CovenantConsequence", module = "finstack_quant.covenants._spec") |s| {
    kind -> PyResult<String> = tag(&s.inner);
});
serde_repr!(PyCovenantConsequence, "CovenantConsequence", variant);

#[pymethods]
impl PyCovenantConsequence {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.default")]
    #[staticmethod]
    #[pyo3(name = "default")]
    fn event_of_default() -> Self {
        Self::from_inner(CovenantConsequence::Default)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.rate_increase")]
    #[staticmethod]
    #[pyo3(text_signature = "(bp_increase)")]
    fn rate_increase(bp_increase: f64) -> Self {
        Self::from_inner(CovenantConsequence::RateIncrease { bp_increase })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.cash_sweep")]
    #[staticmethod]
    #[pyo3(text_signature = "(sweep_percentage)")]
    fn cash_sweep(sweep_percentage: f64) -> Self {
        Self::from_inner(CovenantConsequence::CashSweep { sweep_percentage })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.block_distributions")]
    #[staticmethod]
    fn block_distributions() -> Self {
        Self::from_inner(CovenantConsequence::BlockDistributions)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.require_collateral")]
    #[staticmethod]
    #[pyo3(text_signature = "(description)")]
    fn require_collateral(description: String) -> Self {
        Self::from_inner(CovenantConsequence::RequireCollateral { description })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.accelerate_maturity")]
    #[staticmethod]
    #[pyo3(text_signature = "(new_maturity)")]
    fn accelerate_maturity(new_maturity: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self::from_inner(CovenantConsequence::AccelerateMaturity {
            new_maturity: py_to_date(new_maturity)?,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.draw_stop")]
    #[staticmethod]
    fn draw_stop() -> Self {
        Self::from_inner(CovenantConsequence::DrawStop)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.cash_trap")]
    #[staticmethod]
    #[pyo3(
        signature = (*, reserve_id=None, trap_percentage=1.0),
        text_signature = "(*, reserve_id=None, trap_percentage=1.0)"
    )]
    fn cash_trap(reserve_id: Option<String>, trap_percentage: f64) -> Self {
        Self::from_inner(CovenantConsequence::CashTrap {
            reserve_id,
            trap_percentage,
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition")]
#[pyclass(
    name = "SpringingCondition",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PySpringingCondition {
    pub(crate) inner: SpringingCondition,
}

impl PySpringingCondition {
    pub(crate) fn from_inner(inner: SpringingCondition) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PySpringingCondition,
    SpringingCondition,
    "SpringingCondition",
    module = "finstack_quant.covenants._spec"
);
py_getters!(PySpringingCondition("SpringingCondition", module = "finstack_quant.covenants._spec") |s| {
    metric_id -> &str = s.inner.metric_id.as_str();
    test -> &'static str = s.inner.test.label();
    value -> f64 = s.inner.test.value();
});
serde_repr!(PySpringingCondition, "SpringingCondition");

#[pymethods]
impl PySpringingCondition {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition.__init__")]
    #[new]
    #[pyo3(text_signature = "(metric_id, test, value)")]
    fn new(metric_id: String, test: &str, value: f64) -> PyResult<Self> {
        Ok(Self::from_inner(SpringingCondition {
            metric_id: metric_id.into(),
            test: ThresholdTest::new(test, value).map_err(core_to_py)?,
        }))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant")]
#[pyclass(
    name = "Covenant",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenant {
    pub(crate) inner: Covenant,
}

impl PyCovenant {
    pub(crate) fn from_inner(inner: Covenant) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenant,
    Covenant,
    "Covenant",
    module = "finstack_quant.covenants._spec"
);
py_getters!(PyCovenant("Covenant", module = "finstack_quant.covenants._spec") |s| {
    covenant_type -> PyCovenantType = PyCovenantType::from_inner(s.inner.covenant_type.clone());
    test_frequency -> Option<PyTenor> = s.inner.test_frequency.map(PyTenor::from_inner);
    cure_period_days -> Option<i32> = s.inner.cure_period_days;
    consequences -> Vec<PyCovenantConsequence> = s
        .inner
        .consequences
        .iter()
        .cloned()
        .map(PyCovenantConsequence::from_inner)
        .collect();
    is_active -> bool = s.inner.is_active;
    scope -> PyResult<String> = label(&s.inner.scope);
    springing_condition -> Option<PySpringingCondition> = s
        .inner
        .springing_condition
        .clone()
        .map(PySpringingCondition::from_inner);
    label -> &str = &s.inner.label;
    description -> String = s.inner.description();
});
serde_repr!(PyCovenant, "Covenant");

#[pymethods]
impl PyCovenant {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.__init__")]
    #[new]
    #[pyo3(text_signature = "(covenant_type, label)")]
    fn new(covenant_type: PyRef<'_, PyCovenantType>, label: String) -> Self {
        Self::from_inner(Covenant::new(covenant_type.inner.clone(), label))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_test_frequency")]
    #[pyo3(signature = (test_frequency), text_signature = "(test_frequency)")]
    fn with_test_frequency(&self, test_frequency: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self::from_inner(
            self.inner
                .clone()
                .with_test_frequency(extract_tenor(test_frequency)?),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_cure_period")]
    #[pyo3(signature = (days), text_signature = "(days)")]
    fn with_cure_period(&self, days: Option<i32>) -> Self {
        Self::from_inner(self.inner.clone().with_cure_period(days))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_consequence")]
    #[pyo3(text_signature = "(consequence)")]
    fn with_consequence(&self, consequence: PyRef<'_, PyCovenantConsequence>) -> Self {
        Self::from_inner(
            self.inner
                .clone()
                .with_consequence(consequence.inner.clone()),
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_scope")]
    #[pyo3(text_signature = "(scope)")]
    fn with_scope(&self, scope: &str) -> PyResult<Self> {
        Ok(Self::from_inner(
            self.inner
                .clone()
                .with_scope(parse_label::<CovenantScope>(scope, "scope")?),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_springing_condition")]
    #[pyo3(text_signature = "(condition)")]
    fn with_springing_condition(&self, condition: PyRef<'_, PySpringingCondition>) -> Self {
        Self::from_inner(
            self.inner
                .clone()
                .with_springing_condition(condition.inner.clone()),
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule")]
#[pyclass(
    name = "ThresholdSchedule",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyThresholdSchedule {
    pub(crate) inner: ThresholdSchedule,
}

impl PyThresholdSchedule {
    pub(crate) fn from_inner(inner: ThresholdSchedule) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyThresholdSchedule,
    ThresholdSchedule,
    "ThresholdSchedule",
    module = "finstack_quant.covenants._spec"
);
py_py_getters!(PyThresholdSchedule("ThresholdSchedule", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    entries -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = dated_values_to_py(py, s.inner.entries());
});

#[pymethods]
impl PyThresholdSchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule.__init__")]
    #[new]
    #[pyo3(text_signature = "(entries)")]
    fn new(entries: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>) -> PyResult<Self> {
        let entries = dated_values_from_py(&entries)?;
        ThresholdSchedule::new(entries)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule.threshold_for")]
    #[pyo3(text_signature = "(test_date)")]
    fn threshold_for(&self, test_date: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
        Ok(self.inner.threshold_for(py_to_date(test_date)?))
    }

    fn __len__(&self) -> usize {
        self.inner.entries().len()
    }
}

serde_repr!(PyThresholdSchedule, "ThresholdSchedule");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver")]
#[pyclass(
    name = "CovenantWaiver",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantWaiver {
    pub(crate) inner: CovenantWaiver,
}

impl PyCovenantWaiver {
    pub(crate) fn from_inner(inner: CovenantWaiver) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantWaiver,
    CovenantWaiver,
    "CovenantWaiver",
    module = "finstack_quant.covenants._spec"
);
py_getters!(PyCovenantWaiver("CovenantWaiver", module = "finstack_quant.covenants._spec") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    amended_threshold -> Option<f64> = s.inner.amended_threshold;
    description -> &str = &s.inner.description;
});
py_py_getters!(PyCovenantWaiver("CovenantWaiver", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    effective_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.effective_date);
    expiry_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s
        .inner
        .expiry_date);
});
serde_repr!(PyCovenantWaiver, "CovenantWaiver");

#[pymethods]
impl PyCovenantWaiver {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver.__init__")]
    #[new]
    #[pyo3(
        signature = (covenant_id, effective_date, expiry_date=None, amended_threshold=None, description=String::new()),
        text_signature = "(covenant_id, effective_date, expiry_date=None, amended_threshold=None, description=\"\")"
    )]
    fn new(
        covenant_id: String,
        effective_date: &Bound<'_, PyAny>,
        expiry_date: Option<&Bound<'_, PyAny>>,
        amended_threshold: Option<f64>,
        description: String,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(CovenantWaiver {
            covenant_id,
            effective_date: py_to_date(effective_date)?,
            expiry_date: crate::bindings::date_utils::opt_py_to_date(expiry_date)?,
            amended_threshold,
            description,
        }))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec")]
#[pyclass(
    name = "CovenantSpec",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantSpec {
    pub(crate) inner: CovenantSpec,
}

impl PyCovenantSpec {
    pub(crate) fn from_inner(inner: CovenantSpec) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantSpec,
    CovenantSpec,
    "CovenantSpec",
    module = "finstack_quant.covenants._spec",
    validate
);
py_getters!(PyCovenantSpec("CovenantSpec", module = "finstack_quant.covenants._spec") |s| {
    denominator_metric_id -> Option<&str> = s
        .inner
        .denominator_metric_id
        .as_ref()
        .map(|id| id.as_str());
    covenant -> PyCovenant = PyCovenant::from_inner(s.inner.covenant.clone());
    metric_id -> Option<&str> = s.inner.metric_id.as_ref().map(|id| id.as_str());
    threshold_schedule -> Option<PyThresholdSchedule> = s
        .inner
        .threshold_schedule
        .clone()
        .map(PyThresholdSchedule::from_inner);
});
serde_repr!(PyCovenantSpec, "CovenantSpec");

#[pymethods]
impl PyCovenantSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.__init__")]
    #[new]
    #[pyo3(signature = (covenant, metric_id=None), text_signature = "(covenant, metric_id=None)")]
    fn new(covenant: PyRef<'_, PyCovenant>, metric_id: Option<String>) -> Self {
        let inner = match metric_id {
            Some(metric_id) => CovenantSpec::with_metric(covenant.inner.clone(), metric_id),
            None => CovenantSpec::new(covenant.inner.clone()),
        };
        Self::from_inner(inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.with_denominator_metric")]
    #[pyo3(text_signature = "(metric_id)")]
    fn with_denominator_metric(&self, metric_id: String) -> Self {
        Self::from_inner(self.inner.clone().with_denominator_metric(metric_id))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.with_threshold_schedule")]
    #[pyo3(text_signature = "(schedule)")]
    fn with_threshold_schedule(&self, schedule: PyRef<'_, PyThresholdSchedule>) -> Self {
        Self::from_inner(
            self.inner
                .clone()
                .with_threshold_schedule(schedule.inner.clone()),
        )
    }
}
