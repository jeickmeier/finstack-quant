//! Typed covenant definition wrappers and lossless `CovenantValue` conversion.
//!
//! Every wrapper is a frozen value object: fluent `with_*` setters return a
//! modified copy, mirroring the consuming Rust builders.

use crate::bindings::core::config::extract_rounding_mode;
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::money::{
    PyMoney, decimal_from_py, decimal_to_py, is_python_decimal, try_extract_exact_decimal,
};
use crate::bindings::dataframe_utils::{extract_real_f64, is_bool_scalar};
use crate::bindings::date_utils::{date_to_py, opt_py_to_date, py_to_date};
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{py_getters, py_py_getters, serde_repr, wire_methods};
use crate::errors::{core_to_py, type_error};
use finstack_quant_covenants::{
    ComparisonRounding, ConsequenceConflictPolicy, Covenant, CovenantConsequence, CovenantScope,
    CovenantSpec, CovenantType, CovenantValue, CovenantWaiver, CureBasis, CureRecord,
    IndeterminatePolicy, MaturityConflictRule, RateConflictRule, SpringingCondition,
    SweepConflictRule, ThresholdSchedule, ThresholdTest,
};
use pyo3::prelude::*;
use rust_decimal::Decimal;

/// Convert a Python `Money`, `decimal.Decimal`, `float`, or `int` (excluding `bool`)
/// into a typed Rust [`CovenantValue`] without precision loss.
pub(crate) fn covenant_value_from_py(obj: &Bound<'_, PyAny>) -> PyResult<CovenantValue> {
    if is_bool_scalar(obj) {
        return Err(type_error("covenant value must not be bool"));
    }
    if let Ok(money) = obj.extract::<PyRef<'_, PyMoney>>() {
        return Ok(CovenantValue::Money(money.inner));
    }
    if is_python_decimal(obj)? {
        return Ok(CovenantValue::Decimal(decimal_from_py(obj)?));
    }
    let scalar = extract_real_f64(obj, "covenant value")?;
    Ok(CovenantValue::Scalar(scalar))
}

/// Convert a Rust [`CovenantValue`] to Python `Money`, `decimal.Decimal`, or `float`.
pub(crate) fn covenant_value_to_py<'py>(
    py: Python<'py>,
    value: CovenantValue,
) -> PyResult<Bound<'py, PyAny>> {
    match value {
        CovenantValue::Money(m) => Ok(Bound::new(py, PyMoney::from_inner(m))?.into_any()),
        CovenantValue::Decimal(d) => decimal_to_py(py, d),
        CovenantValue::Scalar(v) => Ok(v.into_pyobject(py)?.into_any()),
    }
}

/// Convert an optional [`CovenantValue`] to `Money | Decimal | float | None`.
pub(crate) fn opt_covenant_value_to_py<'py>(
    py: Python<'py>,
    value: Option<CovenantValue>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    value.map(|v| covenant_value_to_py(py, v)).transpose()
}

/// Convert a slice/vec of optional [`CovenantValue`]s to Python objects.
pub(crate) fn opt_covenant_values_to_py<'py>(
    py: Python<'py>,
    values: &[Option<CovenantValue>],
) -> PyResult<Vec<Option<Bound<'py, PyAny>>>> {
    values
        .iter()
        .map(|&v| opt_covenant_value_to_py(py, v))
        .collect()
}

/// Extract an exact `Decimal` from `decimal.Decimal`, `int`, or decimal `str`
/// (rejecting `bool` and binary `float`).
fn exact_decimal_from_py(obj: &Bound<'_, PyAny>, field: &str) -> PyResult<Decimal> {
    try_extract_exact_decimal(obj)?.ok_or_else(|| {
        type_error(format!(
            "{field} must be decimal.Decimal, int, or decimal str"
        ))
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ComparisonRounding")]
#[pyclass(
    name = "ComparisonRounding",
    module = "finstack_quant.covenants",
    frozen,
    eq
)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PyComparisonRounding {
    pub(crate) inner: ComparisonRounding,
}

impl PyComparisonRounding {
    pub(crate) fn from_inner(inner: ComparisonRounding) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyComparisonRounding,
    ComparisonRounding,
    "ComparisonRounding",
    module = "finstack_quant.covenants._spec",
    validate
);
py_getters!(PyComparisonRounding("ComparisonRounding", module = "finstack_quant.covenants._spec") |s| {
    scale -> u32 = s.inner.scale;
    mode -> PyResult<String> = label(&s.inner.mode);
});
serde_repr!(PyComparisonRounding, "ComparisonRounding");

#[pymethods]
impl PyComparisonRounding {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ComparisonRounding.__init__")]
    #[new]
    #[pyo3(text_signature = "(scale, mode)")]
    fn new(scale: u32, mode: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = ComparisonRounding {
            scale,
            mode: extract_rounding_mode(mode)?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ConsequenceConflictPolicy")]
#[pyclass(
    name = "ConsequenceConflictPolicy",
    module = "finstack_quant.covenants",
    frozen,
    eq
)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PyConsequenceConflictPolicy {
    pub(crate) inner: ConsequenceConflictPolicy,
}

impl PyConsequenceConflictPolicy {
    pub(crate) fn from_inner(inner: ConsequenceConflictPolicy) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyConsequenceConflictPolicy,
    ConsequenceConflictPolicy,
    "ConsequenceConflictPolicy",
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_getters!(PyConsequenceConflictPolicy("ConsequenceConflictPolicy", module = "finstack_quant.covenants._spec") |s| {
    rate_increase -> PyResult<String> = label(&s.inner.rate_increase);
    cash_sweep -> PyResult<String> = label(&s.inner.cash_sweep);
    cash_trap -> PyResult<String> = label(&s.inner.cash_trap);
    accelerate_maturity -> PyResult<String> = label(&s.inner.accelerate_maturity);
});
serde_repr!(PyConsequenceConflictPolicy, "ConsequenceConflictPolicy");

#[pymethods]
impl PyConsequenceConflictPolicy {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ConsequenceConflictPolicy.__init__")]
    #[new]
    #[pyo3(
        signature = (*, rate_increase, cash_sweep, cash_trap, accelerate_maturity),
        text_signature = "(*, rate_increase, cash_sweep, cash_trap, accelerate_maturity)"
    )]
    fn new(
        rate_increase: &str,
        cash_sweep: &str,
        cash_trap: &str,
        accelerate_maturity: &str,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(ConsequenceConflictPolicy {
            rate_increase: parse_label::<RateConflictRule>(rate_increase, "rate_increase")?,
            cash_sweep: parse_label::<SweepConflictRule>(cash_sweep, "cash_sweep")?,
            cash_trap: parse_label::<SweepConflictRule>(cash_trap, "cash_trap")?,
            accelerate_maturity: parse_label::<MaturityConflictRule>(
                accelerate_maturity,
                "accelerate_maturity",
            )?,
        }))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CureRecord")]
#[pyclass(name = "CureRecord", module = "finstack_quant.covenants", frozen, eq)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCureRecord {
    pub(crate) inner: CureRecord,
}

impl PyCureRecord {
    pub(crate) fn from_inner(inner: CureRecord) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCureRecord,
    CureRecord,
    "CureRecord",
    module = "finstack_quant.covenants._spec",
    validate
);
py_getters!(PyCureRecord("CureRecord", module = "finstack_quant.covenants._spec") |s| {
    basis -> PyResult<String> = label(&s.inner.basis);
    evidence -> &str = &s.inner.evidence;
});
py_py_getters!(PyCureRecord("CureRecord", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    cured_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.cured_date);
    observed_value -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.observed_value);
});
serde_repr!(PyCureRecord, "CureRecord");

#[pymethods]
impl PyCureRecord {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CureRecord.__init__")]
    #[new]
    #[pyo3(
        signature = (cured_date, basis, evidence, *, observed_value=None),
        text_signature = "(cured_date, basis, evidence, *, observed_value=None)"
    )]
    fn new(
        cured_date: &Bound<'_, PyAny>,
        basis: &str,
        evidence: String,
        observed_value: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let inner = CureRecord {
            cured_date: py_to_date(cured_date)?,
            basis: parse_label::<CureBasis>(basis, "basis")?,
            observed_value: observed_value.map(covenant_value_from_py).transpose()?,
            evidence,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType")]
#[pyclass(name = "CovenantType", module = "finstack_quant.covenants", frozen, eq)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantType {
    pub(crate) inner: CovenantType,
}

impl PyCovenantType {
    pub(crate) fn from_inner(inner: CovenantType) -> Self {
        Self { inner }
    }
}

macro_rules! ratio_covenant_ctors {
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
                fn $fn_name(threshold: f64) -> PyResult<Self> {
                    let inner = CovenantType::$variant { threshold };
                    inner.validate().map_err(core_to_py)?;
                    Ok(Self::from_inner(inner))
                }
            )+
        }
    };
}

ratio_covenant_ctors! {
    max_debt_to_ebitda => MaxDebtToEbitda,
    min_interest_coverage => MinInterestCoverage,
    min_fixed_charge_coverage => MinFixedChargeCoverage,
    max_total_leverage => MaxTotalLeverage,
    max_senior_leverage => MaxSeniorLeverage,
    min_asset_coverage => MinAssetCoverage,
    min_dscr => MinDscr,
    max_net_debt_to_ebitda => MaxNetDebtToEbitda,
    max_ltv => MaxLtv,
    min_debt_yield => MinDebtYield,
}

wire_methods!(
    PyCovenantType,
    CovenantType,
    "CovenantType",
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_getters!(PyCovenantType("CovenantType", module = "finstack_quant.covenants._spec") |s| {
    covenant_id -> &'static str = s.inner.covenant_id();
    bound_kind -> PyResult<Option<String>> = s.inner.bound_kind().as_ref().map(label).transpose();
    description -> String = s.inner.to_string();
});
py_py_getters!(PyCovenantType("CovenantType", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    threshold -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.get_threshold());
});
serde_repr!(PyCovenantType, "CovenantType");

#[pymethods]
impl PyCovenantType {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.max_capex")]
    #[staticmethod]
    #[pyo3(text_signature = "(threshold)")]
    fn max_capex(threshold: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = CovenantType::MaxCapex {
            threshold: covenant_value_from_py(threshold)?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.min_liquidity")]
    #[staticmethod]
    #[pyo3(text_signature = "(threshold)")]
    fn min_liquidity(threshold: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = CovenantType::MinLiquidity {
            threshold: covenant_value_from_py(threshold)?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.negative")]
    #[staticmethod]
    #[pyo3(text_signature = "(restriction)")]
    fn negative(restriction: String) -> PyResult<Self> {
        let inner = CovenantType::Negative { restriction };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.affirmative")]
    #[staticmethod]
    #[pyo3(text_signature = "(requirement)")]
    fn affirmative(requirement: String) -> PyResult<Self> {
        let inner = CovenantType::Affirmative { requirement };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.custom")]
    #[staticmethod]
    #[pyo3(text_signature = "(metric, test, value)")]
    fn custom(metric: String, test: &str, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = CovenantType::Custom {
            metric,
            test: ThresholdTest::new(test, covenant_value_from_py(value)?).map_err(core_to_py)?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantType.basket")]
    #[staticmethod]
    #[pyo3(text_signature = "(name, limit)")]
    fn basket(name: String, limit: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = CovenantType::Basket {
            name,
            limit: covenant_value_from_py(limit)?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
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
    eq
)]
#[derive(Clone, PartialEq, Eq)]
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
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_getters!(PyCovenantConsequence("CovenantConsequence", module = "finstack_quant.covenants._spec") |s| {
    kind -> &'static str = s.inner.kind();
});
serde_repr!(PyCovenantConsequence, "CovenantConsequence");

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
    fn rate_increase(bp_increase: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = CovenantConsequence::RateIncrease {
            bp_increase: exact_decimal_from_py(bp_increase, "bp_increase")?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.cash_sweep")]
    #[staticmethod]
    #[pyo3(text_signature = "(sweep_fraction)")]
    fn cash_sweep(sweep_fraction: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = CovenantConsequence::CashSweep {
            sweep_fraction: exact_decimal_from_py(sweep_fraction, "sweep_fraction")?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.block_distributions")]
    #[staticmethod]
    fn block_distributions() -> Self {
        Self::from_inner(CovenantConsequence::BlockDistributions)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantConsequence.require_collateral")]
    #[staticmethod]
    #[pyo3(text_signature = "(description)")]
    fn require_collateral(description: String) -> PyResult<Self> {
        let inner = CovenantConsequence::RequireCollateral { description };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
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
        signature = (trap_fraction, *, reserve_id=None),
        text_signature = "(trap_fraction, *, reserve_id=None)"
    )]
    fn cash_trap(trap_fraction: &Bound<'_, PyAny>, reserve_id: Option<String>) -> PyResult<Self> {
        let inner = CovenantConsequence::CashTrap {
            reserve_id,
            trap_fraction: exact_decimal_from_py(trap_fraction, "trap_fraction")?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition")]
#[pyclass(
    name = "SpringingCondition",
    module = "finstack_quant.covenants",
    frozen,
    eq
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
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_getters!(PySpringingCondition("SpringingCondition", module = "finstack_quant.covenants._spec") |s| {
    metric_id -> &str = s.inner.metric_id.as_str();
    test -> &'static str = s.inner.test.label();
});
py_py_getters!(PySpringingCondition("SpringingCondition", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    value -> PyResult<Bound<'py, PyAny>> = covenant_value_to_py(py, s.inner.test.value());
});
serde_repr!(PySpringingCondition, "SpringingCondition");

#[pymethods]
impl PySpringingCondition {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "SpringingCondition.__init__")]
    #[new]
    #[pyo3(text_signature = "(metric_id, test, value)")]
    fn new(metric_id: String, test: &str, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = SpringingCondition {
            metric_id: metric_id.into(),
            test: ThresholdTest::new(test, covenant_value_from_py(value)?).map_err(core_to_py)?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant")]
#[pyclass(name = "Covenant", module = "finstack_quant.covenants", frozen, eq)]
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
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_getters!(PyCovenant("Covenant", module = "finstack_quant.covenants._spec") |s| {
    covenant_type -> PyCovenantType = PyCovenantType::from_inner(s.inner.covenant_type.clone());
    test_frequency -> PyTenor = PyTenor::from_inner(s.inner.test_frequency);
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
    indeterminate_policy -> PyResult<String> = label(&s.inner.indeterminate_policy);
    comparison_rounding -> Option<PyComparisonRounding> = s
        .inner
        .comparison_rounding
        .map(PyComparisonRounding::from_inner);
    description -> String = s.inner.description();
});
serde_repr!(PyCovenant, "Covenant");

#[pymethods]
impl PyCovenant {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.__init__")]
    #[new]
    #[pyo3(
        signature = (covenant_type, label, scope, test_frequency, is_active, cure_period_days),
        text_signature = "(covenant_type, label, scope, test_frequency, is_active, cure_period_days)"
    )]
    fn new(
        covenant_type: PyRef<'_, PyCovenantType>,
        label: String,
        scope: &str,
        test_frequency: &Bound<'_, PyAny>,
        is_active: bool,
        cure_period_days: Option<i32>,
    ) -> PyResult<Self> {
        let inner = Covenant::new(
            covenant_type.inner.clone(),
            label,
            parse_label::<CovenantScope>(scope, "scope")?,
            extract_tenor(test_frequency)?,
            is_active,
            cure_period_days,
        );
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_consequences")]
    #[pyo3(text_signature = "(consequences)")]
    fn with_consequences(&self, consequences: Vec<PyRef<'_, PyCovenantConsequence>>) -> Self {
        let items = consequences.into_iter().map(|c| c.inner.clone()).collect();
        Self::from_inner(self.inner.clone().with_consequences(items))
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_indeterminate_policy")]
    #[pyo3(text_signature = "(policy)")]
    fn with_indeterminate_policy(&self, policy: &str) -> PyResult<Self> {
        Ok(Self::from_inner(
            self.inner
                .clone()
                .with_indeterminate_policy(parse_label::<IndeterminatePolicy>(policy, "policy")?),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "Covenant.with_comparison_rounding")]
    #[pyo3(text_signature = "(rounding)")]
    fn with_comparison_rounding(&self, rounding: PyRef<'_, PyComparisonRounding>) -> Self {
        Self::from_inner(self.inner.clone().with_comparison_rounding(rounding.inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule")]
#[pyclass(
    name = "ThresholdSchedule",
    module = "finstack_quant.covenants",
    frozen,
    eq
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
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_py_getters!(PyThresholdSchedule("ThresholdSchedule", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    entries -> PyResult<Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> = s
        .inner
        .entries()
        .iter()
        .map(|&(d, v)| Ok((date_to_py(py, d)?, covenant_value_to_py(py, v)?)))
        .collect();
});

#[pymethods]
impl PyThresholdSchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule.__init__")]
    #[new]
    #[pyo3(text_signature = "(entries)")]
    fn new(entries: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>) -> PyResult<Self> {
        let entries = entries
            .iter()
            .map(|(date, value)| Ok((py_to_date(date)?, covenant_value_from_py(value)?)))
            .collect::<PyResult<Vec<_>>>()?;
        ThresholdSchedule::new(entries)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "ThresholdSchedule.threshold_for")]
    #[pyo3(text_signature = "(test_date)")]
    fn threshold_for<'py>(
        &self,
        py: Python<'py>,
        test_date: &Bound<'_, PyAny>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        opt_covenant_value_to_py(py, self.inner.threshold_for(py_to_date(test_date)?))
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
    eq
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
    module = "finstack_quant.covenants._spec",
    rust_json
);
py_getters!(PyCovenantWaiver("CovenantWaiver", module = "finstack_quant.covenants._spec") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    description -> &str = &s.inner.description;
});
py_py_getters!(PyCovenantWaiver("CovenantWaiver", module = "finstack_quant.covenants._spec") |s, py, 'py| {
    effective_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.effective_date);
    expiry_date -> PyResult<Option<Bound<'py, PyAny>>> =
        crate::bindings::date_utils::opt_date_to_py(py, s.inner.expiry_date);
    amended_threshold -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.amended_threshold);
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
        amended_threshold: Option<&Bound<'_, PyAny>>,
        description: String,
    ) -> PyResult<Self> {
        let inner = CovenantWaiver {
            covenant_id,
            effective_date: py_to_date(effective_date)?,
            expiry_date: opt_py_to_date(expiry_date)?,
            amended_threshold: amended_threshold
                .filter(|obj| !obj.is_none())
                .map(covenant_value_from_py)
                .transpose()?,
            description,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec")]
#[pyclass(name = "CovenantSpec", module = "finstack_quant.covenants", frozen, eq)]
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
    rust_json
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
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.with_metric")]
    #[staticmethod]
    #[pyo3(text_signature = "(covenant, metric_id)")]
    fn with_metric(covenant: PyRef<'_, PyCovenant>, metric_id: String) -> Self {
        Self::from_inner(CovenantSpec::with_metric(covenant.inner.clone(), metric_id))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._spec", "CovenantSpec.qualitative")]
    #[staticmethod]
    #[pyo3(text_signature = "(covenant)")]
    fn qualitative(covenant: PyRef<'_, PyCovenant>) -> PyResult<Self> {
        let inner = CovenantSpec::qualitative(covenant.inner.clone());
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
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
