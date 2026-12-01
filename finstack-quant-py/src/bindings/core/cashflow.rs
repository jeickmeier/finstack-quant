//! Python bindings for `finstack_quant_core::cashflow`.

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule, PyType};

use crate::bindings::core::dates::daycount::{PyDayCount, PyDayCountContext};
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, dates_from_py, py_to_date};
use crate::bindings::macros::{label_enum, wire_methods};
use crate::errors::{core_to_py, type_error};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CFKind")]
#[pyclass(
    name = "CFKind",
    module = "finstack_quant.core.cashflow",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyCFKind {
    /// Inner cashflow kind.
    pub(crate) inner: CFKind,
}

impl PyCFKind {
    /// Build from an existing Rust [`CFKind`].
    pub(crate) const fn from_inner(inner: CFKind) -> Self {
        Self { inner }
    }
}

label_enum!(
    PyCFKind,
    CFKind,
    "CFKind",
    module = "finstack_quant.core.cashflow",
    variants = constants,
    label = |inner| Ok(inner.to_string()),
    repr = |inner, _name| Ok(format!("CFKind('{inner}')")),
    {
        FIXED => Fixed,
        FLOATING => Floating,
        INFLATION_COUPON => InflationCoupon,
        FEE => Fee,
        COMMITMENT_FEE => CommitmentFee,
        USAGE_FEE => UsageFee,
        FACILITY_FEE => FacilityFee,
        LC_FEE => LcFee,
        FRONTING_FEE => FrontingFee,
        NOTIONAL => Notional,
        DERIVATIVE_SETTLEMENT => DerivativeSettlement,
        PIK => Pik,
        AMORTIZATION => Amortization,
        PRE_PAYMENT => PrePayment,
        REVOLVING_DRAW => RevolvingDraw,
        REVOLVING_REPAYMENT => RevolvingRepayment,
        DEFAULTED_NOTIONAL => DefaultedNotional,
        RECOVERY => Recovery,
        ACCRUED_ON_DEFAULT => AccruedOnDefault,
        PROTECTION_PAYMENT => ProtectionPayment,
        STUB => Stub,
        INITIAL_MARGIN_POST => InitialMarginPost,
        INITIAL_MARGIN_RETURN => InitialMarginReturn,
        VARIATION_MARGIN_RECEIVE => VariationMarginReceive,
        VARIATION_MARGIN_PAY => VariationMarginPay,
        MARGIN_INTEREST => MarginInterest,
        COLLATERAL_SUBSTITUTION_IN => CollateralSubstitutionIn,
        COLLATERAL_SUBSTITUTION_OUT => CollateralSubstitutionOut,
    }
);

#[pymethods]
impl PyCFKind {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CFKind.from_name")]
    #[classmethod]
    fn from_name(_cls: &Bound<'_, PyType>, name: &str) -> PyResult<Self> {
        CFKind::from_name(name)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CFKind.is_coupon")]
    fn is_coupon(&self) -> bool {
        self.inner.is_coupon()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CFKind.is_principal_like")]
    fn is_principal_like(&self) -> bool {
        self.inner.is_principal_like()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CFKind.is_cash_settlement")]
    fn is_cash_settlement(&self) -> bool {
        self.inner.is_cash_settlement()
    }
}

crate::bindings::macros::py_getters!(PyCFKind |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CFKind.name")]
    name -> String = s.inner.to_string();
});

/// Extract a [`CFKind`] from a `CFKind` wrapper or a snake_case string.
pub(crate) fn extract_cf_kind(obj: &Bound<'_, PyAny>) -> PyResult<CFKind> {
    if let Ok(kind) = obj.extract::<PyRef<'_, PyCFKind>>() {
        return Ok(kind.inner);
    }
    if let Ok(name) = obj.extract::<String>() {
        return name.parse::<CFKind>().map_err(core_to_py);
    }
    Err(type_error("expected CFKind or str"))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual")]
#[pyclass(
    name = "CashFlowAccrual",
    module = "finstack_quant.core.cashflow",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyCashFlowAccrual {
    pub(crate) inner: CashFlowAccrual,
}

crate::bindings::macros::serde_repr!(PyCashFlowAccrual, "CashFlowAccrual");
crate::bindings::macros::wire_methods!(
    PyCashFlowAccrual,
    CashFlowAccrual,
    "CashFlowAccrual",
    module = "finstack_quant.core.cashflow"
);

impl PyCashFlowAccrual {
    /// Build from an existing Rust [`CashFlowAccrual`].
    pub(crate) const fn from_inner(inner: CashFlowAccrual) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCashFlowAccrual {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.__init__")]
    #[new]
    #[pyo3(signature = (start, end, day_count, context, projected_index_rate=None, nominal_dates=None))]
    fn new(
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        day_count: PyRef<'_, PyDayCount>,
        context: PyRef<'_, PyDayCountContext>,
        projected_index_rate: Option<f64>,
        nominal_dates: Option<Vec<Bound<'_, PyAny>>>,
    ) -> PyResult<Self> {
        let start = py_to_date(start)?;
        let end = py_to_date(end)?;
        let inner = if let Some(dates) = nominal_dates {
            let dates = dates_from_py(&dates)?;
            CashFlowAccrual::from_nominal_dates(
                start,
                end,
                day_count.inner,
                projected_index_rate,
                context.inner.clone(),
                dates,
            )
        } else {
            CashFlowAccrual::new(
                start,
                end,
                day_count.inner,
                projected_index_rate,
                context.inner.clone(),
            )
        }
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.nominal_dates")]
    #[getter]
    fn nominal_dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner
            .get_nominal_dates()
            .iter()
            .map(|date| date_to_py(py, *date))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.start")]
    #[getter]
    fn start<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_start())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.end")]
    #[getter]
    fn end<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_end())
    }
}

crate::bindings::macros::py_getters!(PyCashFlowAccrual |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.day_count")]
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.get_day_count());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.projected_index_rate")]
    projected_index_rate -> Option<f64> = s.inner.get_projected_index_rate();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlowAccrual.context")]
    context -> PyDayCountContext = PyDayCountContext {
            inner: s.inner.get_context().clone(),
        };
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow")]
#[pyclass(
    name = "CashFlow",
    module = "finstack_quant.core.cashflow",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyCashFlow {
    /// Inner dated cashflow.
    pub(crate) inner: CashFlow,
}

impl PyCashFlow {
    /// Build from an existing Rust [`CashFlow`].
    pub(crate) const fn from_inner(inner: CashFlow) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCashFlow {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.__init__")]
    #[new]
    #[pyo3(
        signature = (date, amount, kind, accrual_factor, reset_date=None, rate=None, principal=None),
        text_signature = "(date, amount, kind, accrual_factor, reset_date=None, rate=None, principal=None)"
    )]
    fn new(
        date: &Bound<'_, PyAny>,
        amount: PyMoney,
        kind: &Bound<'_, PyAny>,
        accrual_factor: f64,
        reset_date: Option<&Bound<'_, PyAny>>,
        rate: Option<f64>,
        principal: Option<(PyMoney, Bound<'_, PyAny>)>,
    ) -> PyResult<Self> {
        let mut params = CashFlowParams::new(
            py_to_date(date)?,
            reset_date.map(py_to_date).transpose()?,
            amount.inner,
            extract_cf_kind(kind)?,
            accrual_factor,
            rate,
        );
        if let Some((delta, balance_date)) = principal {
            params = params
                .with_principal_delta(delta.inner)
                .with_principal_date(py_to_date(&balance_date)?);
        }
        Ok(Self::from_inner(params.build().map_err(core_to_py)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.date")]
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_date())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.reset_date")]
    #[getter]
    fn reset_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_reset_date()
            .map(|d| date_to_py(py, d))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.accrual")]
    #[getter]
    fn accrual(&self) -> Option<PyCashFlowAccrual> {
        self.inner
            .get_accrual()
            .clone()
            .map(PyCashFlowAccrual::from_inner)
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.get_balance_date")]
    fn get_balance_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_balance_date()
            .map(|date| date_to_py(py, date))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.with_principal")]
    fn with_principal(&self, delta: PyMoney, date: &Bound<'_, PyAny>) -> PyResult<Self> {
        let date = py_to_date(date)?;
        Ok(Self::from_inner(
            self.inner
                .with_principal(delta.inner, date)
                .map_err(core_to_py)?,
        ))
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.with_accrual")]
    fn with_accrual(&self, accrual: PyRef<'_, PyCashFlowAccrual>) -> PyResult<Self> {
        Ok(Self::from_inner(
            self.inner
                .with_accrual(accrual.inner.clone())
                .map_err(core_to_py)?,
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        let reset = self
            .inner
            .get_reset_date()
            .map_or_else(|| "None".to_string(), |d| format!("'{d}'"));
        let rate = self
            .inner
            .get_rate()
            .map_or_else(|| "None".to_string(), |r| r.to_string());
        format!(
            "CashFlow(date='{}', amount={} {}, kind='{}', reset_date={reset}, accrual_factor={}, rate={rate})",
            self.inner.get_date(),
            self.inner.get_amount().amount(),
            self.inner.get_amount().currency(),
            self.inner.get_kind(),
            self.inner.get_accrual_factor(),
        )
    }
}

crate::bindings::macros::py_getters!(PyCashFlow |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.amount")]
    amount -> PyMoney = PyMoney::from_inner(s.inner.get_amount());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.kind")]
    kind -> PyCFKind = PyCFKind::from_inner(s.inner.get_kind());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.accrual_factor")]
    accrual_factor -> f64 = s.inner.get_accrual_factor();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.rate")]
    rate -> Option<f64> = s.inner.get_rate();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "CashFlow.principal_delta")]
    principal_delta -> Option<PyMoney> = s.inner.get_principal_delta().map(PyMoney::from_inner);
});

wire_methods!(
    PyCashFlow,
    CashFlow,
    "CashFlow",
    module = "finstack_quant.core.cashflow",
    validate
);

/// Register the `finstack_quant.core.cashflow` submodule.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "cashflow")?;
    module.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.cashflow", "__module__"),
    )?;
    module.add_class::<PyCFKind>()?;
    module.add_class::<PyCashFlow>()?;
    module.add_class::<PyCashFlowAccrual>()?;

    let all = PyList::new(py, ["CFKind", "CashFlow", "CashFlowAccrual"])?;
    module.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &module)?;
    Ok(())
}
