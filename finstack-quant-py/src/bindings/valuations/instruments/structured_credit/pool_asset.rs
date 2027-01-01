//! Typed loan-level collateral row (`PoolAsset`).

use crate::bindings::extract::label;
use pyo3::prelude::*;

use super::specs::{PyBalloonSpec, PyLiquidationSpec, PyPrepaymentPenalty, PySpecialServicingSpec};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, opt_date_to_py, py_to_date};
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, wire_methods};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::PoolAsset;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_asset", "PoolAsset")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "PoolAsset",
    frozen
)]
#[derive(Clone)]
pub struct PyPoolAsset {
    /// Inner canonical Rust asset row.
    pub(crate) inner: PoolAsset,
}

wire_methods!(
    PyPoolAsset,
    PoolAsset,
    "PoolAsset",
    module = "finstack_quant.valuations.instruments._structured_credit.pool_asset"
);

#[pymethods]
impl PyPoolAsset {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_asset", "PoolAsset.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, id, asset_type, balance, rate, maturity, day_count, spread_bp=None, forward_curve_id=None, index_floor_bp=None, reset_lag_days=None, rating=None, industry=None, obligor_id=None, defaulted=False, recovery_amount=None, default_date=None, purchase_price=None, acquisition_date=None, origination_date=None, smm_override=None, mdr_override=None, recovery_rate=None, commitment=None, contractual_payment=None, amortization_term_months=None, io_months=None, market_price_pct=None, delinquency_buckets=None, arrears_interest=None, arrears_principal=None, advances=None, balloon=None, prepayment_penalty=None, special_servicing=None, noi=None, liquidation=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: PoolAsset =
            crate::bindings::json_bridge::fields_from_py(py, fields, "PoolAsset")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_asset", "PoolAsset.fixed_rate_bond")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, balance, rate, maturity, day_count)")]
    fn fixed_rate_bond(
        id: &str,
        balance: PyRef<'_, PyMoney>,
        rate: f64,
        maturity: &Bound<'_, PyAny>,
        day_count: PyRef<'_, PyDayCount>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: PoolAsset::fixed_rate_bond(
                id,
                balance.inner,
                rate,
                py_to_date(maturity)?,
                day_count.inner,
            ),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.pool_asset", "PoolAsset.floating_rate_loan")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, balance, forward_curve_id, spread_bp, maturity, day_count, reset_lag_days)"
    )]
    fn floating_rate_loan(
        id: &str,
        balance: PyRef<'_, PyMoney>,
        forward_curve_id: &str,
        spread_bp: f64,
        maturity: &Bound<'_, PyAny>,
        day_count: PyRef<'_, PyDayCount>,
        reset_lag_days: i32,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: PoolAsset::floating_rate_loan(
                id,
                balance.inner,
                forward_curve_id,
                spread_bp,
                py_to_date(maturity)?,
                day_count.inner,
                reset_lag_days,
            ),
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "PoolAsset(id={:?}, balance={}, rate={}, maturity={})",
            self.inner.id.as_str(),
            self.inner.balance.amount(),
            self.inner.rate,
            self.inner.maturity
        )
    }
}

py_getters!(PyPoolAsset("PoolAsset", module = "finstack_quant.valuations.instruments._structured_credit.pool_asset") |s| {
    id -> String = s.inner.id.to_string();

    balance -> PyMoney = PyMoney::from_inner(s.inner.balance);

    rate -> f64 = s.inner.rate;

    spread_bp -> Option<f64> = s.inner.spread_bp;

    forward_curve_id -> Option<String> = s.inner.forward_curve_id.clone();

    index_floor_bp -> Option<f64> = s.inner.index_floor_bp;

    reset_lag_days -> Option<i32> = s.inner.reset_lag_days;

    rating -> PyResult<Option<String>> = s.inner.rating.as_ref().map(label).transpose();

    industry -> Option<String> = s.inner.industry.clone();

    obligor_id -> Option<String> = s.inner.obligor_id.clone();

    defaulted -> bool = s.inner.defaulted;

    recovery_amount -> Option<PyMoney> = s.inner.recovery_amount.map(PyMoney::from_inner);

    purchase_price -> Option<PyMoney> = s.inner.purchase_price.map(PyMoney::from_inner);

    day_count -> PyDayCount = PyDayCount { inner: s.inner.day_count };

    smm_override -> Option<f64> = s.inner.smm_override;

    mdr_override -> Option<f64> = s.inner.mdr_override;

    recovery_rate -> Option<f64> = s.inner.recovery_rate;

    commitment -> Option<PyMoney> = s.inner.commitment.map(PyMoney::from_inner);

    contractual_payment -> Option<PyMoney> = s.inner.contractual_payment.map(PyMoney::from_inner);

    amortization_term_months -> Option<u32> = s.inner.amortization_term_months;

    io_months -> Option<u32> = s.inner.io_months;

    market_price_pct -> Option<f64> = s.inner.market_price_pct;

    delinquency_buckets -> Option<Vec<PyMoney>> = s.inner
        .delinquency_buckets
        .as_ref()
        .map(|buckets| buckets.iter().copied().map(PyMoney::from_inner).collect());

    arrears_interest -> Option<PyMoney> = s.inner.arrears_interest.map(PyMoney::from_inner);

    arrears_principal -> Option<PyMoney> = s.inner.arrears_principal.map(PyMoney::from_inner);

    advances -> Option<PyMoney> = s.inner.advances.map(PyMoney::from_inner);

    noi -> Option<PyMoney> = s.inner.noi.map(PyMoney::from_inner);

    balloon -> Option<PyBalloonSpec> = s.inner.balloon.map(|inner| PyBalloonSpec { inner });

    prepayment_penalty -> Option<PyPrepaymentPenalty> = s
        .inner
        .prepayment_penalty
        .clone()
        .map(|inner| PyPrepaymentPenalty { inner });

    special_servicing -> Option<PySpecialServicingSpec> = s
        .inner
        .special_servicing
        .map(|inner| PySpecialServicingSpec { inner });

    liquidation -> Option<PyLiquidationSpec> = s
        .inner
        .liquidation
        .map(|inner| PyLiquidationSpec { inner });
});

py_py_getters!(PyPoolAsset("PoolAsset", module = "finstack_quant.valuations.instruments._structured_credit.pool_asset") |s, py, 'py| {
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    default_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.default_date);
    acquisition_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.acquisition_date);
    origination_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.origination_date);
});

serde_getters!(
    PyPoolAsset(
        "PoolAsset",
        module = "finstack_quant.valuations.instruments._structured_credit.pool_asset"
    ) | s
        | {
            asset_type = &s.inner.asset_type;
        }
);
