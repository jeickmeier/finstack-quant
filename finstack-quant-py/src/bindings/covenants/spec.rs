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
use crate::bindings::extract::{label, parse_label};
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
}

crate::bindings::macros::wire_methods!(
    PyCovenantType,
    CovenantType,
    "CovenantType",
    module = "finstack_quant.covenants._spec"
);
crate::bindings::macros::py_getters!(PyCovenantType |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.covenant_id")]
    covenant_id -> &'static str = s.inner.covenant_id();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.threshold")]
    threshold -> Option<f64> = s.inner.get_threshold();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.bound_kind")]
    bound_kind -> PyResult<Option<String>> = s.inner.bound_kind().as_ref().map(label).transpose();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.description")]
    description -> String = s.inner.to_string();
});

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

    fn __repr__(&self) -> String {
        match self.inner.get_threshold() {
            Some(threshold) => format!(
                "CovenantType(covenant_id={:?}, threshold={threshold})",
                self.inner.covenant_id()
            ),
            None => format!(
                "CovenantType(covenant_id={:?}, description={:?})",
                self.inner.covenant_id(),
                self.inner.to_string()
            ),
        }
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

crate::bindings::macros::wire_methods!(
    PyCovenantConsequence,
    CovenantConsequence,
    "CovenantConsequence",
    module = "finstack_quant.covenants._spec"
);
crate::bindings::macros::py_getters!(PyCovenantConsequence |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.kind")]
    kind -> &'static str = match s.inner {
        CovenantConsequence::Default => "default",
        CovenantConsequence::RateIncrease { .. } => "rate_increase",
        CovenantConsequence::CashSweep { .. } => "cash_sweep",
        CovenantConsequence::BlockDistributions => "block_distributions",
        CovenantConsequence::RequireCollateral { .. } => "require_collateral",
        CovenantConsequence::AccelerateMaturity { .. } => "accelerate_maturity",
    };
});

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

    fn __repr__(&self) -> String {
        match &self.inner {
            CovenantConsequence::Default => "CovenantConsequence(kind=\"default\")".to_string(),
            CovenantConsequence::BlockDistributions => {
                "CovenantConsequence(kind=\"block_distributions\")".to_string()
            }
            CovenantConsequence::RateIncrease { bp_increase } => {
                format!("CovenantConsequence(kind=\"rate_increase\", bp_increase={bp_increase})")
            }
            CovenantConsequence::CashSweep { sweep_percentage } => format!(
                "CovenantConsequence(kind=\"cash_sweep\", sweep_percentage={sweep_percentage})"
            ),
            CovenantConsequence::RequireCollateral { description } => format!(
                "CovenantConsequence(kind=\"require_collateral\", description={description:?})"
            ),
            CovenantConsequence::AccelerateMaturity { new_maturity } => format!(
                "CovenantConsequence(kind=\"accelerate_maturity\", new_maturity=\"{new_maturity}\")"
            ),
        }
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

crate::bindings::macros::wire_methods!(
    PySpringingCondition,
    SpringingCondition,
    "SpringingCondition",
    module = "finstack_quant.covenants._spec"
);
crate::bindings::macros::py_getters!(PySpringingCondition |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition.metric_id")]
    metric_id -> &str = s.inner.metric_id.as_str();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition.test")]
    test -> &'static str = s.inner.test.label();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition.value")]
    value -> f64 = s.inner.test.value();
});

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

    fn __repr__(&self) -> String {
        let (test, value) = (self.inner.test.label(), self.inner.test.value());
        format!(
            "SpringingCondition(metric_id={:?}, test={test:?}, value={value})",
            self.inner.metric_id.as_str()
        )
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

crate::bindings::macros::wire_methods!(
    PyCovenant,
    Covenant,
    "Covenant",
    module = "finstack_quant.covenants._spec"
);
crate::bindings::macros::py_getters!(PyCovenant |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.covenant_type")]
    covenant_type -> PyCovenantType = PyCovenantType::from_inner(s.inner.covenant_type.clone());

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.test_frequency")]
    test_frequency -> PyTenor = PyTenor::from_inner(s.inner.test_frequency);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.cure_period_days")]
    cure_period_days -> Option<i32> = s.inner.cure_period_days;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.consequences")]
    consequences -> Vec<PyCovenantConsequence> = s
        .inner
        .consequences
        .iter()
        .cloned()
        .map(PyCovenantConsequence::from_inner)
        .collect();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.is_active")]
    is_active -> bool = s.inner.is_active;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.scope")]
    scope -> PyResult<String> = label(&s.inner.scope);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.springing_condition")]
    springing_condition -> Option<PySpringingCondition> = s
        .inner
        .springing_condition
        .clone()
        .map(PySpringingCondition::from_inner);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.label")]
    label -> &str = &s.inner.label;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.description")]
    description -> String = s.inner.description();
});

#[pymethods]
impl PyCovenant {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.__init__")]
    #[new]
    #[pyo3(text_signature = "(covenant_type, test_frequency, label)")]
    fn new(
        covenant_type: PyRef<'_, PyCovenantType>,
        test_frequency: &Bound<'_, PyAny>,
        label: String,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(Covenant::new(
            covenant_type.inner.clone(),
            extract_tenor(test_frequency)?,
            label,
        )))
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

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "Covenant(label={:?}, covenant_type={:?}, test_frequency=\"{}\", cure_period_days={}, scope={:?}, is_active={})",
            self.inner.label,
            self.inner.description(),
            self.inner.test_frequency,
            self.inner
                .cure_period_days
                .map_or("None".to_string(), |d| d.to_string()),
            label(&self.inner.scope)?,
            if self.inner.is_active {
                "True"
            } else {
                "False"
            },
        ))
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

crate::bindings::macros::wire_methods!(
    PyThresholdSchedule,
    ThresholdSchedule,
    "ThresholdSchedule",
    module = "finstack_quant.covenants._spec"
);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule.entries")]
    #[getter]
    fn entries<'py>(&self, py: Python<'py>) -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> {
        dated_values_to_py(py, self.inner.entries())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule.threshold_for")]
    #[pyo3(text_signature = "(test_date)")]
    fn threshold_for(&self, test_date: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
        Ok(self.inner.threshold_for(py_to_date(test_date)?))
    }

    fn __len__(&self) -> usize {
        self.inner.entries().len()
    }

    fn __repr__(&self) -> String {
        let entries: Vec<String> = self
            .inner
            .entries()
            .iter()
            .map(|(date, value)| format!("(\"{date}\", {value})"))
            .collect();
        format!("ThresholdSchedule([{}])", entries.join(", "))
    }
}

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

crate::bindings::macros::wire_methods!(
    PyCovenantWaiver,
    CovenantWaiver,
    "CovenantWaiver",
    module = "finstack_quant.covenants._spec"
);
crate::bindings::macros::py_getters!(PyCovenantWaiver |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver.covenant_id")]
    covenant_id -> &str = &s.inner.covenant_id;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver.amended_threshold")]
    amended_threshold -> Option<f64> = s.inner.amended_threshold;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver.description")]
    description -> &str = &s.inner.description;
});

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
            expiry_date: expiry_date.map(py_to_date).transpose()?,
            amended_threshold,
            description,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver.effective_date")]
    #[getter]
    fn effective_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.effective_date)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantWaiver.expiry_date")]
    #[getter]
    fn expiry_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .expiry_date
            .map(|date| date_to_py(py, date))
            .transpose()
    }
}

crate::bindings::macros::serde_repr!(PyCovenantWaiver, "CovenantWaiver");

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

crate::bindings::macros::wire_methods!(
    PyCovenantSpec,
    CovenantSpec,
    "CovenantSpec",
    module = "finstack_quant.covenants._spec",
    validate
);
crate::bindings::macros::py_getters!(PyCovenantSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.denominator_metric_id")]
    denominator_metric_id -> Option<&str> = s
        .inner
        .denominator_metric_id
        .as_ref()
        .map(|id| id.as_str());

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.covenant")]
    covenant -> PyCovenant = PyCovenant::from_inner(s.inner.covenant.clone());

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.metric_id")]
    metric_id -> Option<&str> = s.inner.metric_id.as_ref().map(|id| id.as_str());

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.threshold_schedule")]
    threshold_schedule -> Option<PyThresholdSchedule> = s
        .inner
        .threshold_schedule
        .clone()
        .map(PyThresholdSchedule::from_inner);
});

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

    fn __repr__(&self) -> String {
        format!(
            "CovenantSpec(label={:?}, covenant_type={:?}, metric_id={}, threshold_schedule={})",
            self.inner.covenant.label,
            self.inner.covenant.description(),
            self.inner
                .metric_id
                .as_ref()
                .map_or("None".to_string(), |id| format!("{:?}", id.as_str())),
            self.inner
                .threshold_schedule
                .as_ref()
                .map_or("None".to_string(), |s| format!(
                    "<{} entries>",
                    s.entries().len()
                )),
        )
    }
}
