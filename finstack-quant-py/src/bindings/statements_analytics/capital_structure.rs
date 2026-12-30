//! Debt stack by seniority (`capital_structure_summary`) over an evaluated
//! capital structure. The request is the Rust serde form, a dict,
//! the same document WASM takes.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::extract::label;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{
    self, CapitalStructureSummary, CapitalStructureSummaryConfig, CapitalStructureTranche,
    MaturityWallBucket,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements_analytics._capital_structure", "CapitalStructureTranche")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "CapitalStructureTranche",
    frozen
)]
#[derive(Clone)]
pub struct PyCapitalStructureTranche {
    /// Inner canonical Rust value.
    pub(crate) inner: CapitalStructureTranche,
}

wire_methods!(
    PyCapitalStructureTranche,
    CapitalStructureTranche,
    "CapitalStructureTranche",
    module = "finstack_quant.statements_analytics._capital_structure"
);

py_getters!(PyCapitalStructureTranche("CapitalStructureTranche", module = "finstack_quant.statements_analytics._capital_structure") |s| {
    kind -> PyResult<String> = label(&s.inner.kind);
    id -> String = s.inner.id.clone();
    rank -> u32 = s.inner.rank;
    payment_class -> Option<String> = s.inner.payment_class.clone();
    native_balance -> PyMoney = PyMoney::from_inner(s.inner.native_balance);
    balance -> PyMoney = PyMoney::from_inner(s.inner.balance);
    share_of_debt -> Option<f64> = s.inner.share_of_debt;
    cumulative_debt -> PyMoney = PyMoney::from_inner(s.inner.cumulative_debt);
    leverage -> Option<f64> = s.inner.leverage;
    net_leverage -> Option<f64> = s.inner.net_leverage;
    interest_coverage -> Option<f64> = s.inner.interest_coverage;
    cash_interest_coverage -> Option<f64> = s.inner.cash_interest_coverage;
    ltm_interest -> Option<PyMoney> = s.inner.ltm_interest.map(PyMoney::from_inner);
    ltm_cash_interest -> Option<PyMoney> = s.inner.ltm_cash_interest.map(PyMoney::from_inner);
    ltm_pik_interest -> Option<PyMoney> = s.inner.ltm_pik_interest.map(PyMoney::from_inner);
    commitment -> Option<PyMoney> = s.inner.commitment.map(PyMoney::from_inner);
    lc_outstanding -> Option<PyMoney> = s.inner.lc_outstanding.map(PyMoney::from_inner);
    undrawn_capacity -> Option<PyMoney> = s.inner.undrawn_capacity.map(PyMoney::from_inner);
    utilization -> Option<f64> = s.inner.utilization;
    rate_kind -> PyResult<Option<String>> = s.inner.rate_kind.as_ref().map(label).transpose();
    effective_rate -> Option<f64> = s.inner.effective_rate;
});

py_py_getters!(PyCapitalStructureTranche("CapitalStructureTranche", module = "finstack_quant.statements_analytics._capital_structure") |s, py, 'py| {
    maturity -> PyResult<Option<Bound<'py, PyAny>>> = s.inner.maturity.map(|d| date_to_py(py, d)).transpose();
});

serde_repr!(PyCapitalStructureTranche, "CapitalStructureTranche");

#[doc = pydoc!("finstack_quant.statements_analytics._capital_structure", "MaturityWallBucket")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "MaturityWallBucket",
    frozen
)]
#[derive(Clone)]
pub struct PyMaturityWallBucket {
    /// Inner canonical Rust value.
    pub(crate) inner: MaturityWallBucket,
}

wire_methods!(
    PyMaturityWallBucket,
    MaturityWallBucket,
    "MaturityWallBucket",
    module = "finstack_quant.statements_analytics._capital_structure"
);

py_getters!(PyMaturityWallBucket("MaturityWallBucket", module = "finstack_quant.statements_analytics._capital_structure") |s| {
    year -> i32 = s.inner.year;
    amount -> PyMoney = PyMoney::from_inner(s.inner.amount);
    share_of_debt -> Option<f64> = s.inner.share_of_debt;
});

serde_repr!(PyMaturityWallBucket, "MaturityWallBucket");

#[doc = pydoc!("finstack_quant.statements_analytics._capital_structure", "CapitalStructureSummary")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "CapitalStructureSummary",
    frozen
)]
#[derive(Clone)]
pub struct PyCapitalStructureSummary {
    /// Inner canonical Rust value.
    pub(crate) inner: CapitalStructureSummary,
}

plot_accessor!(
    PyCapitalStructureSummary,
    "CapitalStructureSummary",
    module = "finstack_quant.statements_analytics._capital_structure"
);

wire_methods!(
    PyCapitalStructureSummary,
    CapitalStructureSummary,
    "CapitalStructureSummary",
    module = "finstack_quant.statements_analytics._capital_structure"
);

serde_repr!(PyCapitalStructureSummary, "CapitalStructureSummary");

impl PyCapitalStructureSummary {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

tabular_methods!(
    PyCapitalStructureSummary,
    "CapitalStructureSummary",
    module = "finstack_quant.statements_analytics._capital_structure"
);

py_getters!(PyCapitalStructureSummary("CapitalStructureSummary", module = "finstack_quant.statements_analytics._capital_structure") |s| {
    as_of -> String = s.inner.as_of.to_string();
    currency -> String = s.inner.currency.to_string();
    total_debt -> PyMoney = PyMoney::from_inner(s.inner.total_debt);
    cash -> Option<PyMoney> = s.inner.cash.map(PyMoney::from_inner);
    net_debt -> Option<PyMoney> = s.inner.net_debt.map(PyMoney::from_inner);
    total_commitment -> PyMoney = PyMoney::from_inner(s.inner.total_commitment);
    total_undrawn_capacity -> PyMoney = PyMoney::from_inner(s.inner.total_undrawn_capacity);
    total_liquidity -> Option<PyMoney> = s.inner.total_liquidity.map(PyMoney::from_inner);
    ltm_ebitda -> Option<PyMoney> = s.inner.ltm_ebitda.map(PyMoney::from_inner);
    ltm_periods_required -> u32 = s.inner.ltm_periods_required;
    ltm_periods_found -> u32 = s.inner.ltm_periods_found;
    total_leverage -> Option<f64> = s.inner.total_leverage;
    net_leverage -> Option<f64> = s.inner.net_leverage;
    total_coverage -> Option<f64> = s.inner.total_coverage;
    total_cash_coverage -> Option<f64> = s.inner.total_cash_coverage;
    ebitda_less_capex_coverage -> Option<f64> = s.inner.ebitda_less_capex_coverage;
    weighted_average_maturity_years -> Option<f64> = s.inner.weighted_average_maturity_years;
    weighted_average_cost_of_debt -> Option<f64> = s.inner.weighted_average_cost_of_debt;
    near_term_maturities_12m -> PyMoney = PyMoney::from_inner(s.inner.near_term_maturities_12m);
    near_term_maturities_24m -> PyMoney = PyMoney::from_inner(s.inner.near_term_maturities_24m);
    tranches -> Vec<PyCapitalStructureTranche> = s
        .inner
        .tranches
        .iter()
        .map(|inner| PyCapitalStructureTranche { inner: inner.clone() })
        .collect();
    maturity_wall -> Vec<PyMaturityWallBucket> = s
        .inner
        .maturity_wall
        .iter()
        .map(|inner| PyMaturityWallBucket { inner: inner.clone() })
        .collect();
    scheduled_maturity_wall -> Vec<PyMaturityWallBucket> = s
        .inner
        .scheduled_maturity_wall
        .iter()
        .map(|inner| PyMaturityWallBucket { inner: inner.clone() })
        .collect();
});

serde_getters!(
    PyCapitalStructureSummary(
        "CapitalStructureSummary",
        module = "finstack_quant.statements_analytics._capital_structure"
    ) | s
        | {
            rate_mix = &s.inner.rate_mix;
            fx_conversions = &s.inner.fx_conversions;
        }
);

#[doc = pydoc!("finstack_quant.statements_analytics._capital_structure", "capital_structure_summary")]
#[pyfunction]
#[pyo3(text_signature = "(results, model, config)")]
fn capital_structure_summary<'py>(
    py: Python<'py>,
    results: PyRef<'py, PyStatementResult>,
    model: PyRef<'py, PyFinancialModelSpec>,
    config: &Bound<'py, PyAny>,
) -> PyResult<PyCapitalStructureSummary> {
    let results = &results.inner;
    let model = &model.inner;
    let config: CapitalStructureSummaryConfig =
        crate::bindings::json_bridge::py_to_serde(py, config, "config")?;
    let inner =
        analysis::capital_structure_summary(results, model, &config).map_err(statements_to_py)?;
    Ok(PyCapitalStructureSummary { inner })
}

/// Register the summary on the `statements_analytics` submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCapitalStructureTranche>()?;
    m.add_class::<PyMaturityWallBucket>()?;
    m.add_class::<PyCapitalStructureSummary>()?;
    m.add_function(pyo3::wrap_pyfunction!(capital_structure_summary, m)?)?;
    Ok(())
}
