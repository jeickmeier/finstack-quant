use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::{opt_py_to_serde, py_to_serde};
use crate::bindings::valuations::convert::{money_from_py, typed_list_from_py};
use crate::bindings::valuations::instruments::revolving_credit::PyRevolvingCredit;
use crate::bindings::valuations::instruments::{PyBond, PyTermLoan};
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, DealType, InstrumentCollateral, PoolAccounts, ReinvestmentPeriod,
};

use super::{PyPoolAsset, PyRepLine};

/// Read a pool policy from its native shorthand or canonical structured value.
fn extract_pool_option<T>(value: &Bound<'_, PyAny>, field: &str) -> PyResult<T>
where
    T: std::str::FromStr<Err = finstack_quant_core::Error> + serde::de::DeserializeOwned + Send,
{
    match value.extract::<&str>() {
        Ok(label) => label.parse().map_err(core_to_py),
        Err(_) => py_to_serde(value.py(), value, field),
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "AssetPool",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyAssetPool {
    /// Inner canonical Rust asset pool.
    pub(crate) inner: AssetPool,
}

#[pymethods]
impl PyAssetPool {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.__init__")]
    #[new]
    #[pyo3(text_signature = "(id, deal_type, currency)")]
    fn new(id: &str, deal_type: &str, currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        let deal_type: DealType = parse_label(deal_type, "deal_type")?;
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        let inner = AssetPool::new(id, deal_type, currency);
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.with_rep_lines")]
    #[pyo3(text_signature = "($self, rep_lines)")]
    fn with_rep_lines(&self, rep_lines: Vec<PyRef<'_, PyRepLine>>) -> Self {
        let rep_lines = rep_lines.iter().map(|line| line.inner.clone()).collect();
        Self {
            inner: self.inner.clone().with_rep_lines(rep_lines),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.with_assets")]
    #[pyo3(text_signature = "($self, value)")]
    fn with_assets(&self, py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let assets = typed_list_from_py(py, value, "assets", |asset: &PyPoolAsset| {
            asset.inner.clone()
        })?;
        Ok(Self {
            inner: self.inner.clone().with_assets(assets),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.with_instruments")]
    #[pyo3(signature = (bonds=None, term_loans=None, revolvers=None, call_exercise=None, put_exercise=None, overrides=None))]
    #[pyo3(
        text_signature = "($self, bonds=None, term_loans=None, revolvers=None, call_exercise=None, put_exercise=None, overrides=None)"
    )]
    fn with_instruments(
        slf: PyRef<'_, Self>,
        bonds: Option<Vec<PyRef<'_, PyBond>>>,
        term_loans: Option<Vec<PyRef<'_, PyTermLoan>>>,
        revolvers: Option<Vec<PyRef<'_, PyRevolvingCredit>>>,
        call_exercise: Option<&Bound<'_, PyAny>>,
        put_exercise: Option<&Bound<'_, PyAny>>,
        overrides: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let call_exercise = call_exercise
            .map(|value| extract_pool_option(value, "call_exercise"))
            .transpose()?;
        let put_exercise = put_exercise
            .map(|value| extract_pool_option(value, "put_exercise"))
            .transpose()?;
        let overrides = opt_py_to_serde(slf.py(), overrides, "overrides")?.unwrap_or_default();
        let collateral = InstrumentCollateral::new(
            bonds
                .unwrap_or_default()
                .iter()
                .map(|bond| bond.inner.clone())
                .collect(),
            term_loans
                .unwrap_or_default()
                .iter()
                .map(|loan| loan.inner.clone())
                .collect(),
            revolvers
                .unwrap_or_default()
                .iter()
                .map(|facility| facility.inner.clone())
                .collect(),
            call_exercise,
            put_exercise,
            overrides,
        );
        Ok(Self {
            inner: slf.inner.clone().with_instruments(collateral),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.with_reserve")]
    #[pyo3(signature = (reserve_account, reserve_account_rate=0.0, reserve_target=None, reserve_interest_destination=None))]
    #[pyo3(
        text_signature = "($self, reserve_account, reserve_account_rate=0.0, reserve_target=None, reserve_interest_destination=None)"
    )]
    fn with_reserve(
        &self,
        reserve_account: &Bound<'_, PyAny>,
        reserve_account_rate: f64,
        reserve_target: Option<&Bound<'_, PyAny>>,
        reserve_interest_destination: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let inner = self.inner.clone().with_reserve(
            money_from_py(reserve_account, "reserve_account")?,
            reserve_account_rate,
            reserve_target
                .map(|value| money_from_py(value, "reserve_target"))
                .transpose()?,
            reserve_interest_destination
                .map(|value| extract_pool_option(value, "reserve_interest_destination"))
                .transpose()?,
        );
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.with_reinvestment_period")]
    #[pyo3(text_signature = "($self, value)")]
    fn with_reinvestment_period(&self, py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let period: ReinvestmentPeriod =
            crate::bindings::module_utils::py_to_serde(py, value, "reinvestment_period")?;
        Ok(Self {
            inner: self.inner.clone().with_reinvestment_period(period),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.with_accounts")]
    #[pyo3(
        signature = (**accounts),
        text_signature = "($self, *, cumulative_defaults=None, cumulative_recoveries=None, cumulative_prepayments=None, cumulative_scheduled_amortization=None, collection_account=None, excess_spread_account=None, original_balance=None)"
    )]
    fn with_accounts(
        &self,
        py: Python<'_>,
        accounts: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        let accounts: PoolAccounts =
            crate::bindings::module_utils::fields_from_py(py, accounts, "PoolAccounts")?;
        Ok(Self {
            inner: self.inner.clone().with_accounts(accounts),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.asset_records")]
    #[getter]
    fn asset_records<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.assets)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.assets")]
    #[getter]
    fn assets(&self) -> Vec<PyPoolAsset> {
        self.inner
            .assets
            .iter()
            .map(|asset| PyPoolAsset {
                inner: asset.clone(),
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.rep_lines")]
    #[getter]
    fn rep_lines(&self) -> Option<Vec<PyRepLine>> {
        self.inner.rep_lines.as_ref().map(|lines| {
            lines
                .iter()
                .map(|line| PyRepLine {
                    inner: line.clone(),
                })
                .collect()
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.reserve_interest_destination")]
    #[getter]
    fn reserve_interest_destination<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.reserve_interest_destination)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.instruments")]
    #[getter]
    fn instruments<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .instruments
            .as_ref()
            .map(|collateral| crate::bindings::json_bridge::serde_to_py(py, collateral))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.reinvestment_period")]
    #[getter]
    fn reinvestment_period<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .reinvestment_period
            .as_ref()
            .map(|period| crate::bindings::json_bridge::serde_to_py(py, period))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.total_balance")]
    #[pyo3(text_signature = "($self)")]
    fn total_balance(&self) -> PyResult<PyMoney> {
        self.inner
            .total_balance()
            .map(PyMoney::from_inner)
            .map_err(crate::errors::core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.performing_balance")]
    #[pyo3(text_signature = "($self)")]
    fn performing_balance(&self) -> PyResult<PyMoney> {
        self.inner
            .performing_balance()
            .map(PyMoney::from_inner)
            .map_err(crate::errors::core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.wac")]
    #[pyo3(text_signature = "($self)")]
    fn wac(&self) -> Option<f64> {
        self.inner.wac()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.weighted_avg_spread_bp")]
    #[pyo3(text_signature = "($self)")]
    fn weighted_avg_spread_bp(&self) -> Option<f64> {
        self.inner.weighted_avg_spread_bp()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.weighted_avg_maturity")]
    #[pyo3(text_signature = "($self, as_of)")]
    fn weighted_avg_maturity(&self, as_of: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        self.inner
            .weighted_avg_maturity(as_of)
            .map_err(crate::errors::core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.diversity_score")]
    #[pyo3(text_signature = "($self)")]
    fn diversity_score(&self) -> PyResult<Option<f64>> {
        self.inner
            .diversity_score()
            .map_err(crate::errors::core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.assets_by_obligor")]
    #[pyo3(text_signature = "($self, obligor_id)")]
    fn assets_by_obligor(&self, obligor_id: &str) -> Vec<PyPoolAsset> {
        self.inner
            .assets_by_obligor(obligor_id)
            .into_iter()
            .map(|asset| PyPoolAsset {
                inner: asset.clone(),
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.assets_by_industry")]
    #[pyo3(text_signature = "($self, industry)")]
    fn assets_by_industry(&self, industry: &str) -> Vec<PyPoolAsset> {
        self.inner
            .assets_by_industry(industry)
            .into_iter()
            .map(|asset| PyPoolAsset {
                inner: asset.clone(),
            })
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "AssetPool(id='{}', deal_type='{}', currency='{}', assets={}, rep_lines={}, instruments={})",
            self.inner.id.as_str(),
            label(&self.inner.deal_type).unwrap_or_default(),
            self.inner.currency,
            self.inner.assets.len(),
            self.inner
                .rep_lines
                .as_ref()
                .map(|lines| lines.len().to_string())
                .unwrap_or_else(|| "None".to_string()),
            self.inner
                .instruments
                .as_ref()
                .map(|collateral| collateral.len().to_string())
                .unwrap_or_else(|| "None".to_string()),
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyAssetPool,
    AssetPool,
    "AssetPool",
    module = "finstack_quant.valuations.instruments._structured_credit.asset_pool",
    to_dict
);

crate::bindings::macros::py_getters!(PyAssetPool |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.id")]
    id -> String = s.inner.id.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.deal_type")]
    deal_type -> PyResult<String> = label(&s.inner.deal_type);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.currency")]
    currency -> String = s.inner.currency.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.cumulative_defaults")]
    cumulative_defaults -> PyMoney = PyMoney::from_inner(s.inner.cumulative_defaults);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.cumulative_recoveries")]
    cumulative_recoveries -> PyMoney = PyMoney::from_inner(s.inner.cumulative_recoveries);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.cumulative_prepayments")]
    cumulative_prepayments -> PyMoney = PyMoney::from_inner(s.inner.cumulative_prepayments);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.cumulative_scheduled_amortization")]
    cumulative_scheduled_amortization -> PyMoney =
        PyMoney::from_inner(s.inner.cumulative_scheduled_amortization);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.original_balance")]
    original_balance -> Option<PyMoney> = s.inner.original_balance.map(PyMoney::from_inner);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.collection_account")]
    collection_account -> PyMoney = PyMoney::from_inner(s.inner.collection_account);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.reserve_account")]
    reserve_account -> PyMoney = PyMoney::from_inner(s.inner.reserve_account);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.reserve_account_rate")]
    reserve_account_rate -> f64 = s.inner.reserve_account_rate;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.reserve_target")]
    reserve_target -> Option<PyMoney> = s.inner.reserve_target.map(PyMoney::from_inner);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.asset_pool", "AssetPool.excess_spread_account")]
    excess_spread_account -> PyMoney = PyMoney::from_inner(s.inner.excess_spread_account);
});
