//! Python bindings for `finstack_quant_core::cashflow`.

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule, PyType};

use crate::bindings::core::dates::daycount::{PyDayCount, PyDayCountContext};
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::wire_methods;
use crate::errors::core_to_py;

/// Wrapper for [`CFKind`] exposed as `finstack_quant.core.cashflow.CFKind`.
#[pyclass(
    name = "CFKind",
    module = "finstack_quant.core.cashflow",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

macro_rules! cf_kind_classattrs {
    ($( $(#[$doc:meta])* $name:ident => $variant:ident ),+ $(,)?) => {
        #[pymethods]
        impl PyCFKind {
            $(
                $(#[$doc])*
                #[classattr]
                const $name: PyCFKind = PyCFKind { inner: CFKind::$variant };
            )+
        }
    };
}

cf_kind_classattrs! {
    /// Fixed-rate coupon cash-flow.
    FIXED => Fixed,
    /// Floating-rate coupon cash-flow (or index fixing event).
    FLOATING => Floating,
    /// Inflation-linked coupon cash-flow.
    INFLATION_COUPON => InflationCoupon,
    /// Up-front fee or cost paid at inception.
    FEE => Fee,
    /// Commitment fee on undrawn balance.
    COMMITMENT_FEE => CommitmentFee,
    /// Usage fee on drawn balance.
    USAGE_FEE => UsageFee,
    /// Facility fee on total commitment.
    FACILITY_FEE => FacilityFee,
    /// Letter-of-credit fee on the face of issued letters of credit.
    LC_FEE => LcFee,
    /// Fronting fee paid to the issuing bank on outstanding letters of credit.
    FRONTING_FEE => FrontingFee,
    /// Principal exchange or notional flow.
    NOTIONAL => Notional,
    /// Net contractual derivative payoff without a principal exchange.
    DERIVATIVE_SETTLEMENT => DerivativeSettlement,
    /// Payment-in-kind interest capitalization.
    PIK => Pik,
    /// Scheduled amortization (principal repayment).
    AMORTIZATION => Amortization,
    /// Prepayment of principal (unscheduled early repayment).
    PRE_PAYMENT => PrePayment,
    /// Revolving facility draw (borrowing).
    REVOLVING_DRAW => RevolvingDraw,
    /// Revolving facility repayment.
    REVOLVING_REPAYMENT => RevolvingRepayment,
    /// Defaulted notional (principal written down due to credit event).
    DEFAULTED_NOTIONAL => DefaultedNotional,
    /// Recovery cashflow from defaulted principal.
    RECOVERY => Recovery,
    /// Accrued-on-default interest (ISDA standard for CDS).
    ACCRUED_ON_DEFAULT => AccruedOnDefault,
    /// Credit protection payment (cash paid by the protection seller).
    PROTECTION_PAYMENT => ProtectionPayment,
    /// Irregular stub period interest.
    STUB => Stub,
    /// Initial margin posting (collateral transfer out).
    INITIAL_MARGIN_POST => InitialMarginPost,
    /// Initial margin return (collateral returned).
    INITIAL_MARGIN_RETURN => InitialMarginReturn,
    /// Variation margin received.
    VARIATION_MARGIN_RECEIVE => VariationMarginReceive,
    /// Variation margin paid.
    VARIATION_MARGIN_PAY => VariationMarginPay,
    /// Interest accrued on posted margin collateral.
    MARGIN_INTEREST => MarginInterest,
    /// Collateral substitution inflow.
    COLLATERAL_SUBSTITUTION_IN => CollateralSubstitutionIn,
    /// Collateral substitution outflow.
    COLLATERAL_SUBSTITUTION_OUT => CollateralSubstitutionOut,
}

#[pymethods]
impl PyCFKind {
    /// Parse a canonical cashflow kind label, ignoring outer whitespace and ASCII case.
    #[classmethod]
    #[pyo3(text_signature = "(cls, name)")]
    fn parse(_cls: &Bound<'_, PyType>, name: &str) -> PyResult<Self> {
        name.parse::<CFKind>()
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    /// Canonical snake_case label of this kind.
    #[getter]
    fn name(&self) -> String {
        self.inner.to_string()
    }

    /// Whether this kind is interest-bearing (Fixed/Floating/InflationCoupon/Stub).
    fn is_coupon(&self) -> bool {
        self.inner.is_coupon()
    }

    /// Whether this kind changes principal balance (notional, PIK, amortization, …).
    fn is_principal_like(&self) -> bool {
        self.inner.is_principal_like()
    }

    /// Whether this kind represents a cash settlement (all kinds except PIK and DefaultedNotional).
    fn is_cash_settlement(&self) -> bool {
        self.inner.is_cash_settlement()
    }

    /// Hash consistent with equality on the underlying kind.
    fn __hash__(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.inner.hash(&mut hasher);
        hasher.finish()
    }

    /// Snake_case label.
    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    /// Debug-style representation.
    fn __repr__(&self) -> String {
        format!("CFKind('{}')", self.inner)
    }
}

/// Extract a [`CFKind`] from a `CFKind` wrapper or a snake_case string.
pub(crate) fn extract_cf_kind(obj: &Bound<'_, PyAny>) -> PyResult<CFKind> {
    if let Ok(kind) = obj.extract::<PyRef<'_, PyCFKind>>() {
        return Ok(kind.inner);
    }
    if let Ok(name) = obj.extract::<String>() {
        return name.parse::<CFKind>().map_err(core_to_py);
    }
    Err(PyTypeError::new_err("expected CFKind or str"))
}

/// Contractual accrual boundaries and conventions, independent of payment date.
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

impl PyCashFlowAccrual {
    /// Build from an existing Rust [`CashFlowAccrual`].
    pub(crate) const fn from_inner(inner: CashFlowAccrual) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCashFlowAccrual {
    /// Construct contractual coupon metadata.
    ///
    /// Parameters
    /// ----------
    /// start : datetime.date or str
    ///     Inclusive accrual start.
    /// end : datetime.date or str
    ///     Exclusive accrual end, independent of payment lag.
    /// day_count : DayCount
    ///     Convention used to calculate the year fraction.
    /// projected_index_rate : float, optional
    ///     Decimal index rate before spread, gearing and constraints.
    /// context : DayCountContext
    ///     The complete day-count context the accrual factor was calculated
    ///     with: calendar, frequency, business-day basis, regular ICMA or
    ///     full ACT/365L coupon period, and termination status.
    ///
    /// nominal_dates : list of dates, optional
    ///     Consecutive nominal boundaries covering a multi-period ACT/ACT ICMA coupon.
    ///
    /// Raises
    /// ------
    /// KeyError
    ///     If ``day_count`` is ``DayCount.BUS_252`` and ``context.calendar_id``
    ///     names an unknown holiday calendar.
    /// ValueError
    ///     If either date cannot be parsed, ``start`` is not before ``end``,
    ///     ``projected_index_rate`` is not finite, or ``context`` fails
    ///     ``day_count`` validation (for example missing ``BUS_252`` calendar,
    ///     missing or non-overlapping ``ACT/ACT ICMA`` coupon period, or
    ///     out-of-bounds ``ACT/365L`` period).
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
            if day_count.inner != finstack_quant_core::dates::DayCount::ActActIsma {
                return Err(PyValueError::new_err("nominal_dates requires ACT/ACT ICMA"));
            }
            let dates = dates.iter().map(py_to_date).collect::<PyResult<_>>()?;
            CashFlowAccrual::from_nominal_dates(
                start,
                end,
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

    /// Unadjusted reference dates for a multi-period ICMA coupon.
    #[getter]
    fn nominal_dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner
            .get_nominal_dates()
            .iter()
            .map(|date| date_to_py(py, *date))
            .collect()
    }

    /// Inclusive accrual start as a Python date.
    #[getter]
    fn start<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_start())
    }

    /// Exclusive accrual end as a Python date.
    #[getter]
    fn end<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_end())
    }

    /// Convention used to calculate accrual year fractions.
    #[getter]
    fn day_count(&self) -> PyDayCount {
        PyDayCount::from_inner(self.inner.get_day_count())
    }

    /// Unconstrained decimal index rate, or None if unprojected.
    #[getter]
    fn projected_index_rate(&self) -> Option<f64> {
        self.inner.get_projected_index_rate()
    }

    /// The complete day-count context the accrual factor was calculated with.
    #[getter]
    fn context(&self) -> PyDayCountContext {
        PyDayCountContext {
            inner: self.inner.get_context().clone(),
        }
    }
}

/// Wrapper for [`CashFlow`] exposed as `finstack_quant.core.cashflow.CashFlow`.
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
    /// Construct a dated cashflow.
    ///
    /// The Python positional order is ``(date, amount, kind, accrual_factor,
    /// reset_date, rate)`` so the four required inputs come first; the Rust
    /// constructor ``CashFlow::new`` orders them ``(date, reset_date, amount,
    /// kind, accrual_factor, rate)``. Prefer keyword arguments for the
    /// optional fields.
    ///
    /// Parameters
    /// ----------
    /// date : datetime.date or str
    ///     Payment date.
    /// amount : Money
    ///     Monetary amount including its currency.
    /// kind : CFKind or str
    ///     Cashflow classification.
    /// accrual_factor : float
    ///     Accrual year fraction used for the coupon amount (required, as in
    ///     Rust and the JSON wire form; ``0.0`` for non-coupon rows).
    /// reset_date : datetime.date or str, optional
    ///     Index reset date for floating coupons.
    /// rate : float, optional
    ///     Effective annual rate (decimal, ``0.05`` = 5%) used to compute
    ///     this cashflow.
    /// principal : tuple[Money, datetime.date or str], optional
    ///     ``(delta, date)``: the signed change in outstanding and its
    ///     balance-effective date. Required on principal kinds and rejected
    ///     on others; attach accrual metadata with ``with_accrual``.
    ///
    /// Raises
    /// ------
    /// ValueError
    ///     If a date or kind cannot be parsed, or the row is invalid.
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

    /// Payment date as ``datetime.date``.
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.get_date())
    }

    /// Optional index reset date as ``datetime.date``.
    #[getter]
    fn reset_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_reset_date()
            .map(|d| date_to_py(py, d))
            .transpose()
    }

    /// Monetary amount including its currency.
    #[getter]
    fn amount(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.get_amount())
    }

    /// Cashflow classification.
    #[getter]
    fn kind(&self) -> PyCFKind {
        PyCFKind::from_inner(self.inner.get_kind())
    }

    /// Accrual year fraction.
    #[getter]
    fn accrual_factor(&self) -> f64 {
        self.inner.get_accrual_factor()
    }

    /// Effective annual rate, when known.
    #[getter]
    fn rate(&self) -> Option<f64> {
        self.inner.get_rate()
    }

    /// Contractual coupon metadata, or None for an unannotated row.
    #[getter]
    fn accrual(&self) -> Option<PyCashFlowAccrual> {
        self.inner
            .get_accrual()
            .clone()
            .map(PyCashFlowAccrual::from_inner)
    }
    /// Explicit principal movement, or None when derived from kind and amount.
    #[getter]
    fn principal_delta(&self) -> Option<PyMoney> {
        self.inner.get_principal_delta().map(PyMoney::from_inner)
    }
    /// Explicit economic principal date, or None for a row that moves no principal.
    #[getter]
    fn principal_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_balance_date()
            .map(|date| date_to_py(py, date))
            .transpose()
    }

    /// Return the explicit balance date, or None for a row that moves no principal.
    fn get_balance_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_balance_date()
            .map(|date| date_to_py(py, date))
            .transpose()
    }

    /// Return a copy with a new principal change and balance date.
    ///
    /// Parameters
    /// ----------
    /// delta : Money
    ///     Signed principal change in the cash currency; positive increases it.
    /// date : datetime.date or str
    ///     Balance-effective date; the cash payment date stays on the row.
    ///
    /// Returns
    /// -------
    /// CashFlow
    ///     The updated row; this row is unchanged.
    ///
    /// Raises
    /// ------
    /// ValueError
    ///     If the date cannot be parsed or the updated row is invalid.
    fn with_principal(&self, delta: PyMoney, date: &Bound<'_, PyAny>) -> PyResult<Self> {
        let date = py_to_date(date)?;
        Ok(Self::from_inner(
            self.inner
                .with_principal(delta.inner, date)
                .map_err(core_to_py)?,
        ))
    }
    /// Return a copy carrying the supplied contractual accrual metadata.
    ///
    /// Parameters
    /// ----------
    /// accrual : CashFlowAccrual
    ///     Coupon boundaries, day count, calendar and projected index rate.
    ///
    /// Returns
    /// -------
    /// CashFlow
    ///     The updated row; this row is unchanged.
    ///
    /// Raises
    /// ------
    /// ValueError
    ///     If the updated row is invalid.
    fn with_accrual(&self, accrual: PyRef<'_, PyCashFlowAccrual>) -> PyResult<Self> {
        Ok(Self::from_inner(
            self.inner
                .with_accrual(accrual.inner.clone())
                .map_err(core_to_py)?,
        ))
    }

    /// Validate amount, accrual factor, rate, and reset-date ordering.
    ///
    /// Raises
    /// ------
    /// ValueError
    ///     If a value is non-finite, the accrual factor is negative, or the
    ///     reset date is after the payment date.
    #[pyo3(text_signature = "(self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    /// Python-style representation.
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

wire_methods!(PyCashFlow, CashFlow, "CashFlow", validate);

/// Register the `finstack_quant.core.cashflow` submodule.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "cashflow")?;
    module.setattr(
        "__doc__",
        "Cashflow primitives: CashFlow, CFKind, settlement classification.",
    )?;
    module.add_class::<PyCFKind>()?;
    module.add_class::<PyCashFlow>()?;
    module.add_class::<PyCashFlowAccrual>()?;

    let all = PyList::new(py, ["CFKind", "CashFlow", "CashFlowAccrual"])?;
    module.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(
        parent,
        &module,
        crate::bindings::module_utils::Exposure::Compiled,
    )?;
    Ok(())
}
